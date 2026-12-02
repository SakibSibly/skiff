import { getSettings, setSettings } from '../api/hosts';
import { DEFAULT_HIGHLIGHT, sanitizeHighlight, type HighlightPrefs } from '../terminal/highlight-rules';

export type ThemePref = 'system' | 'light' | 'dark';
export type CursorStyle = 'block' | 'bar' | 'underline';

export interface TerminalPrefs {
  scheme: string;
  fontFamily: string;
  fontSize: number;
  lineHeight: number;
  cursorStyle: CursorStyle;
  cursorBlink: boolean;
  scrollback: number;
  copyOnSelect: boolean;
  /** Client-side keyword highlighting (works even when the server sends no colours). */
  highlight: HighlightPrefs;
}

export const DEFAULT_TERMINAL: TerminalPrefs = {
  scheme: 'default',
  fontFamily: '',
  fontSize: 15,
  lineHeight: 1.15,
  cursorStyle: 'block',
  cursorBlink: true,
  scrollback: 10000,
  copyOnSelect: false,
  highlight: DEFAULT_HIGHLIGHT,
};

const clamp = (v: unknown, lo: number, hi: number, d: number) =>
  typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : d;

export const UI_SCALES = { min: 0.8, max: 2, step: 0.1 };
export const clampScale = (v: number) =>
  Math.round(Math.min(UI_SCALES.max, Math.max(UI_SCALES.min, Number.isFinite(v) ? v : 1)) * 10) / 10;

/** Validate untrusted stored values; anything invalid falls back to the default. */
export function sanitizeTerminal(raw: unknown): TerminalPrefs {
  const r = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  const d = DEFAULT_TERMINAL;
  return {
    scheme: typeof r.scheme === 'string' ? r.scheme : d.scheme,
    fontFamily: typeof r.fontFamily === 'string' ? r.fontFamily.slice(0, 200) : d.fontFamily,
    fontSize: Math.round(clamp(r.fontSize, 8, 48, d.fontSize)),
    lineHeight: clamp(r.lineHeight, 1, 2, d.lineHeight),
    cursorStyle: r.cursorStyle === 'bar' || r.cursorStyle === 'underline' ? r.cursorStyle : 'block',
    cursorBlink: typeof r.cursorBlink === 'boolean' ? r.cursorBlink : d.cursorBlink,
    scrollback: Math.round(clamp(r.scrollback, 1000, 100000, d.scrollback)),
    copyOnSelect: typeof r.copyOnSelect === 'boolean' ? r.copyOnSelect : d.copyOnSelect,
    highlight: sanitizeHighlight(r.highlight),
  };
}

class SettingsStore {
  theme = $state<ThemePref>('system');
  sidebarOpen = $state(true);
  systemDark = $state(true);
  sftpHeight = $state(320);
  terminal = $state<TerminalPrefs>({ ...DEFAULT_TERMINAL });
  settingsOpen = $state(false);
  /** Whole-interface zoom (webview zoom factor). */
  uiScale = $state(1);

  resolved = $derived<'light' | 'dark'>(this.theme === 'system' ? (this.systemDark ? 'dark' : 'light') : this.theme);

  private saveTimer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    if (typeof window !== 'undefined' && window.matchMedia) {
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      this.systemDark = mq.matches;
      mq.addEventListener('change', (e) => (this.systemDark = e.matches));
    }
  }

  async load() {
    try {
      const s = await getSettings();
      if (s.theme === 'light' || s.theme === 'dark' || s.theme === 'system') this.theme = s.theme;
      if (typeof s.sidebar_open === 'boolean') this.sidebarOpen = s.sidebar_open;
      if (typeof s.sftp_height === 'number') this.sftpHeight = s.sftp_height;
      this.terminal = sanitizeTerminal(s.terminal);
      if (typeof s.ui_scale === 'number') this.uiScale = clampScale(s.ui_scale);
    } catch {
      /* defaults */
    }
  }

  setTheme(t: ThemePref) {
    this.theme = t;
    setSettings({ theme: t }).catch(() => {});
  }
  cycleTheme() {
    this.setTheme(this.theme === 'system' ? 'light' : this.theme === 'light' ? 'dark' : 'system');
  }

  /** Applies immediately (live) and persists after a short pause so sliders don't spam the database. */
  updateTerminal(patch: Partial<TerminalPrefs>) {
    this.terminal = sanitizeTerminal({ ...this.terminal, ...patch });
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => setSettings({ terminal: $state.snapshot(this.terminal) }).catch(() => {}), 300);
  }
  /** Terminal font zoom (Ctrl+= / Ctrl+- / Ctrl+0). Returns the new size. */
  zoomTerminal(delta: number | 'reset'): number {
    const size = delta === 'reset' ? DEFAULT_TERMINAL.fontSize : this.terminal.fontSize + delta;
    this.updateTerminal({ fontSize: size });
    return this.terminal.fontSize;
  }

  setUiScale(scale: number) {
    this.uiScale = clampScale(scale);
    setSettings({ ui_scale: this.uiScale }).catch(() => {});
  }

  resetTerminal() {
    this.updateTerminal({ ...DEFAULT_TERMINAL });
  }

  setSftpHeight(h: number, persist: boolean) {
    this.sftpHeight = Math.round(h);
    if (persist) setSettings({ sftp_height: this.sftpHeight }).catch(() => {});
  }
  toggleSidebar() {
    this.sidebarOpen = !this.sidebarOpen;
    setSettings({ sidebar_open: this.sidebarOpen }).catch(() => {});
  }
}

export const settings = new SettingsStore();
