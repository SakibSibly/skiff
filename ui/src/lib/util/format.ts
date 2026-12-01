export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ['KiB', 'MiB', 'GiB', 'TiB'];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v.toFixed(2)} ${units[i]}`;
}

export const formatRate = (bps: number) => `${formatBytes(Math.max(0, bps))}/s`;

/** Remaining time as `1h 02m`, `3m 05s`, `12s`; empty when unknown. */
export function formatEta(remainingBytes: number, rate: number): string {
  if (!(rate > 1) || remainingBytes <= 0) return '';
  const s = Math.ceil(remainingBytes / rate);
  if (s >= 3600) return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}m`;
  if (s >= 60) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
  return `${s}s`;
}

/** `rwxr-xr-x` for a mode, with a leading file-type char. */
export function formatMode(mode: number | null, kind: string): string {
  if (mode === null) return '';
  const t = kind === 'dir' ? 'd' : kind === 'symlink' ? 'l' : '-';
  const bit = (m: number, r: number, w: number, x: number, sp: number, spc: [string, string]) =>
    (m & r ? 'r' : '-') + (m & w ? 'w' : '-') + (m & sp ? (m & x ? spc[0] : spc[1]) : m & x ? 'x' : '-');
  return (
    t +
    bit(mode, 0o400, 0o200, 0o100, 0o4000, ['s', 'S']) +
    bit(mode, 0o040, 0o020, 0o010, 0o2000, ['s', 'S']) +
    bit(mode, 0o004, 0o002, 0o001, 0o1000, ['t', 'T'])
  );
}

export function formatDate(unix: number | null): string {
  if (unix === null) return '';
  const d = new Date(unix * 1000);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** Breadcrumb segments for an absolute remote path. */
export function breadcrumbs(path: string): { name: string; path: string }[] {
  const out = [{ name: '/', path: '/' }];
  let acc = '';
  for (const part of path.split('/').filter(Boolean)) {
    acc += '/' + part;
    out.push({ name: part, path: acc });
  }
  return out;
}

export function parentOf(path: string): string {
  const i = path.replace(/\/+$/, '').lastIndexOf('/');
  return i <= 0 ? '/' : path.slice(0, i);
}

export const joinPath = (dir: string, name: string) => (dir.endsWith('/') ? dir + name : `${dir}/${name}`);

/** Parse an octal mode string (3-4 digits). Returns null if invalid. */
export function parseOctal(s: string): number | null {
  return /^[0-7]{3,4}$/.test(s.trim()) ? parseInt(s.trim(), 8) : null;
}
