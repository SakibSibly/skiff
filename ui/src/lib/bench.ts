// Spike-only (M0) terminal throughput benchmark. Removed after M0.
import { invoke } from '@tauri-apps/api/core';
import type { Terminal } from '@xterm/xterm';
import { writeSession } from './api/session';

const enc = new TextEncoder();

export async function runBench(
  term: Terminal,
  id: string,
  cfg: { cmds: { name: string; cmd: string; bytes: number }[] },
  show: (s: string) => void,
) {
  await new Promise((r) => setTimeout(r, 2000)); // let the shell prompt settle
  const lines: string[] = [];
  for (const c of cfg.cmds) {
    let tail = '';
    const done = new Promise<void>((res) => {
      const d = term.onWriteParsed(() => {
        const buf = term.buffer.active;
        for (let y = Math.max(0, buf.length - 3); y < buf.length; y++) {
          const l = buf.getLine(y)?.translateToString(true) ?? '';
          if (l.includes('__END__')) { d.dispose(); res(); return; }
        }
      });
    });
    // Frame timing: longest gap between rAF ticks while output streams.
    let maxGap = 0, lastT = performance.now(), running = true;
    const tick = () => {
      const n = performance.now();
      maxGap = Math.max(maxGap, n - lastT);
      lastT = n;
      if (running) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    const t0 = performance.now();
    await writeSession(id, enc.encode(`${c.cmd}; echo __EN""D__\n`));
    await done;
    running = false;
    const sec = (performance.now() - t0) / 1000;
    const mb = c.bytes / 1048576;
    lines.push(`${c.name}: ${mb.toFixed(1)} MiB in ${sec.toFixed(2)}s = ${(mb / sec).toFixed(1)} MiB/s, max frame gap ${maxGap.toFixed(0)} ms`);
    show(lines.join(' | '));
    void tail;
    await new Promise((r) => setTimeout(r, 500));
    await writeSession(id, enc.encode('clear\n'));
    await new Promise((r) => setTimeout(r, 500));
  }
  await invoke('bench_report', { text: lines.join('\n') });
}
