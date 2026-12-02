/** Automatic, theme-driven highlighting of terminal text (pure, unit-testable). */

export type ColorName = 'red' | 'green' | 'yellow' | 'blue' | 'magenta' | 'cyan';

type GroupId = 'errors' | 'warnings' | 'success' | 'info' | 'ip' | 'time';

export interface HighlightPrefs {
  /** Colour shell prompts and common keywords using the terminal colour scheme. */
  enabled: boolean;
}

export const DEFAULT_HIGHLIGHT: HighlightPrefs = { enabled: true };

interface Rule {
  re: RegExp;
  color: ColorName;
}

const BUILTIN: Record<GroupId, { re: string; flags: string; color: ColorName }> = {
  errors: {
    re: String.raw`\b(?:errors?|err|fail(?:ed|ure|ures|s)?|fatal|critical|crit|panic|exceptions?|denied|refused|unreachable|timed out|timeout|segfault|abort(?:ed)?|invalid|unable|cannot)\b`,
    flags: 'gi',
    color: 'red',
  },
  warnings: { re: String.raw`\b(?:warn(?:ing|ings)?|deprecated|caution)\b`, flags: 'gi', color: 'yellow' },
  success: {
    re: String.raw`\b(?:success(?:ful(?:ly)?)?|ok|passed|done|complete(?:d)?|started|ready)\b`,
    flags: 'gi',
    color: 'green',
  },
  info: { re: String.raw`\b(?:info|notice|debug|trace)\b`, flags: 'gi', color: 'cyan' },
  // Before `ip` so a full timestamp wins over a time-like IPv6 candidate.
  time: {
    re: String.raw`\b\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2})?)?\b|\b\d{2}:\d{2}:\d{2}\b`,
    flags: 'g',
    color: 'blue',
  },
  ip: {
    // IPv4 (optional :port), full IPv6 (5+ groups, so 10:15:00 is not one) and compressed IPv6 (with ::).
    re: String.raw`\b\d{1,3}(?:\.\d{1,3}){3}(?::\d{1,5})?\b|\b(?:[0-9a-f]{1,4}:){4,7}[0-9a-f]{1,4}\b|(?<![\w:])(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,6})?::(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,6})?(?![\w:])`,
    flags: 'gi',
    color: 'magenta',
  },
};

/** Compile the built-in keyword rules when highlighting is enabled. */
export function compileRules(p: HighlightPrefs): Rule[] {
  if (!p.enabled) return [];
  return (Object.values(BUILTIN) as { re: string; flags: string; color: ColorName }[]).map((g) => ({
    re: new RegExp(g.re, g.flags),
    color: g.color,
  }));
}

// `user@host:~/path$ ` or `root@race:/# `: user@host green, path blue (as in the settings preview).
const PROMPT = /^([\w.-]+@[\w.-]+)(:)([^\s$#%>]*)([$#%])(?=\s|$)/d;

export interface Match {
  start: number;
  end: number;
  color: ColorName;
}

/** Non-overlapping matches in `text`; the prompt wins, then earlier rules over later ones. */
export function findMatches(text: string, rules: Rule[]): Match[] {
  if (!text.trim() || !rules.length) return [];
  const taken: Match[] = [];
  const pm = PROMPT.exec(text);
  if (pm?.indices) {
    const user = pm.indices[1];
    const path = pm.indices[3];
    if (user) taken.push({ start: user[0], end: user[1], color: 'green' });
    if (path && path[1] > path[0]) taken.push({ start: path[0], end: path[1], color: 'blue' });
  }
  const overlaps = (s: number, e: number) => taken.some((m) => s < m.end && e > m.start);
  for (const r of rules) {
    r.re.lastIndex = 0;
    let m: RegExpExecArray | null;
    let guard = 0;
    while ((m = r.re.exec(text)) && guard++ < 200) {
      if (m[0].length === 0) {
        r.re.lastIndex++;
        continue;
      }
      const start = m.index;
      const end = start + m[0].length;
      if (!overlaps(start, end)) taken.push({ start, end, color: r.color });
    }
  }
  return taken.sort((a, b) => a.start - b.start);
}

/** Validate untrusted stored prefs (older versions stored groups and custom rules; those are ignored now). */
export function sanitizeHighlight(raw: unknown): HighlightPrefs {
  const r = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  return { enabled: typeof r.enabled === 'boolean' ? r.enabled : DEFAULT_HIGHLIGHT.enabled };
}
