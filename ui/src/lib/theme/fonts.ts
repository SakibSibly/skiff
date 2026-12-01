export const FONT_CANDIDATES = [
  'JetBrains Mono',
  'Fira Code',
  'Source Code Pro',
  'Hack',
  'DejaVu Sans Mono',
  'Liberation Mono',
  'Cascadia Code',
  'Ubuntu Mono',
  'Noto Sans Mono',
  'Iosevka',
  'Inconsolata',
  'Roboto Mono',
  'IBM Plex Mono',
];

/** True if `name` renders differently from generic fallbacks, i.e. it is installed. */
export function isFontInstalled(name: string): boolean {
  const ctx = document.createElement('canvas').getContext('2d');
  if (!ctx) return false;
  const sample = 'mmmmmmmmmmlli1WwOo0@#';
  const width = (family: string) => {
    ctx.font = `72px ${family}`;
    return ctx.measureText(sample).width;
  };
  return ['monospace', 'serif', 'sans-serif'].some((base) => width(`"${name}", ${base}`) !== width(base));
}

export function installedMonoFonts(): string[] {
  return FONT_CANDIDATES.filter(isFontInstalled);
}

export const DEFAULT_FONT_STACK = '"JetBrains Mono", "Fira Code", "DejaVu Sans Mono", ui-monospace, monospace';

/** Turns a user-entered family ("Fira Code" or a full CSS list) into a safe CSS font-family value. */
export function toFontStack(input: string): string {
  const v = input.trim();
  if (!v) return DEFAULT_FONT_STACK;
  const names = v.includes(',')
    ? v.split(',').map((s) => s.trim().replace(/^["']|["']$/g, ''))
    : [v.replace(/^["']|["']$/g, '')];
  const clean = names.filter((n) => /^[\w .+-]+$/.test(n)); // drop anything that isn't a plain family name
  if (!clean.length) return DEFAULT_FONT_STACK;
  return [
    ...clean.map((n) => (/^(monospace|ui-monospace|serif|sans-serif)$/.test(n) ? n : `"${n}"`)),
    'monospace',
  ].join(', ');
}
