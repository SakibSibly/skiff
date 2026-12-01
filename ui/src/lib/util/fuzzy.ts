/**
 * Subsequence fuzzy match. Returns a score (higher is better) or null if `query`
 * is not a subsequence of `text`. Rewards consecutive runs and word-start hits.
 */
export function fuzzyScore(query: string, text: string): number | null {
  const q = query.toLowerCase();
  const t = text.toLowerCase();
  if (!q) return 0;
  let ti = 0;
  let score = 0;
  let run = 0;
  for (const ch of q) {
    const found = t.indexOf(ch, ti);
    if (found < 0) return null;
    run = found === ti ? run + 1 : 0;
    const wordStart = found === 0 || /[\s._\-@/]/.test(t[found - 1]);
    score += 1 + run * 2 + (wordStart ? 3 : 0) - Math.min(found - ti, 5) * 0.2;
    ti = found + 1;
  }
  return score - t.length * 0.01;
}

/** Best score across several fields, or null if none match. */
export function fuzzyBest(query: string, fields: string[]): number | null {
  let best: number | null = null;
  for (const f of fields) {
    const s = fuzzyScore(query, f);
    if (s !== null && (best === null || s > best)) best = s;
  }
  return best;
}
