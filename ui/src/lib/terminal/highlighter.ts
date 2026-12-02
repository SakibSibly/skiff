import type { IBuffer, IBufferCell, IBufferLine, IDecoration, IMarker, ITheme, Terminal } from '@xterm/xterm';
import { compileRules, findMatches, type ColorName, type HighlightPrefs } from './highlight-rules';

interface Tracked {
  marker: IMarker;
  text: string;
  decos: IDecoration[];
}

const MAX_LINE = 1000;
const DEBOUNCE_MS = 80;
/** Output faster than this (bytes per 100 ms) counts as a flood: scanning waits until it settles. */
const FLOOD_BYTES = 16 * 1024;
const FLOOD_WINDOW_MS = 100;

/**
 * Client-side keyword highlighting for the visible terminal rows. The remote output is untouched: matches are
 * painted with xterm decorations, only over cells that still have the default foreground colour (so colours the
 * server sent are respected). Skipped in the alternate screen (vim, htop, tmux ...) and while output is streaming.
 */
export class Highlighter {
  private tracked: Tracked[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;
  private rules = compileRules({ enabled: false });
  private theme: ITheme = {};
  private cell: IBufferCell | undefined;
  private subs: { dispose(): void }[] = [];
  private disposed = false;
  private recent: { t: number; n: number }[] = [];

  constructor(private term: Terminal) {
    this.subs.push(
      term.onWriteParsed(() => this.schedule()),
      term.onScroll(() => this.schedule()),
      term.onResize(() => this.schedule()),
    );
    this.subs.push(term.buffer.onBufferChange(() => this.schedule()));
  }

  update(prefs: HighlightPrefs, theme: ITheme) {
    this.rules = compileRules(prefs);
    this.theme = theme;
    this.clear();
    this.schedule();
  }

  private color(name: ColorName): string | undefined {
    const t = this.theme;
    return t[name] ?? undefined;
  }

  /** Tell the highlighter that `n` bytes of output arrived (used to detect floods). */
  noteBytes(n: number) {
    const t = performance.now();
    this.recent.push({ t, n });
    while (this.recent.length && t - this.recent[0].t > FLOOD_WINDOW_MS) this.recent.shift();
  }

  private flooding(): boolean {
    const t = performance.now();
    let sum = 0;
    for (const r of this.recent) if (t - r.t <= FLOOD_WINDOW_MS) sum += r.n;
    return sum > FLOOD_BYTES;
  }

  private trigger() {
    if (this.disposed) return;
    if (this.flooding()) return this.schedule();
    clearTimeout(this.timer);
    this.scan();
  }

  private schedule() {
    if (this.disposed) return;
    clearTimeout(this.timer);
    // Trailing debounce: heavy output (cat of a big file) never triggers a scan until it settles.
    this.timer = setTimeout(() => this.scan(), DEBOUNCE_MS);
  }

  private clear() {
    for (const t of this.tracked) this.drop(t);
    this.tracked = [];
  }

  private drop(t: Tracked) {
    for (const d of t.decos) d.dispose();
    t.decos = [];
    t.marker.dispose();
  }

  private scan() {
    if (this.disposed) return;
    const buf: IBuffer = this.term.buffer.active;
    if (buf.type === 'alternate' || !this.rules.length) {
      if (this.tracked.length) this.clear();
      return;
    }
    // Forget lines that scrolled out of the scrollback.
    this.tracked = this.tracked.filter((t) => {
      if (t.marker.isDisposed) {
        for (const d of t.decos) d.dispose();
        return false;
      }
      return true;
    });
    const byLine = new Map<number, Tracked>();
    for (const t of this.tracked) byLine.set(t.marker.line, t);

    const top = buf.viewportY;
    const cursorAbs = buf.baseY + buf.cursorY;
    for (let y = top; y < top + this.term.rows; y++) {
      const line = buf.getLine(y);
      if (!line) continue;
      const { text, cols, fgDefault } = this.read(line);
      const existing = byLine.get(y);
      if (existing && existing.text === text) continue;
      if (existing) {
        for (const d of existing.decos) d.dispose();
        existing.decos = [];
      }
      const entry: Tracked = existing ?? { marker: this.term.registerMarker(y - cursorAbs), text, decos: [] };
      entry.text = text;
      if (!existing) this.tracked.push(entry);
      if (entry.marker.isDisposed) continue;
      for (const m of findMatches(text, this.rules)) {
        const x = cols[m.start];
        const lastCol = cols[m.end - 1];
        if (x === undefined || lastCol === undefined) continue;
        // Respect colours sent by the server: only recolour cells that still use the default foreground.
        let allDefault = true;
        for (let i = m.start; i < m.end; i++) if (!fgDefault[i]) allDefault = false;
        if (!allDefault) continue;
        const fg = this.color(m.color);
        if (!fg) continue;
        const d = this.term.registerDecoration({
          marker: entry.marker,
          x,
          width: lastCol - x + 1,
          foregroundColor: fg,
        });
        if (d) entry.decos.push(d);
      }
    }
  }

  /** Line text plus, for each text index, its terminal column and whether its foreground is default. */
  private read(line: IBufferLine) {
    let text = '';
    const cols: number[] = [];
    const fgDefault: boolean[] = [];
    const n = Math.min(line.length, MAX_LINE);
    for (let x = 0; x < n; x++) {
      const c = line.getCell(x, this.cell);
      if (!c) break;
      this.cell = c;
      if (c.getWidth() === 0) continue;
      const chars = c.getChars() || ' ';
      for (let k = 0; k < chars.length; k++) {
        text += chars[k];
        cols.push(x);
        fgDefault.push(c.isFgDefault());
      }
    }
    return { text, cols, fgDefault };
  }

  dispose() {
    this.disposed = true;
    clearTimeout(this.timer);
    this.subs.forEach((s) => s.dispose());
    this.clear();
  }
}
