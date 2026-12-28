import type { Group } from '../api/hosts';

/** Ids of every group nested (at any depth) below `id`. */
export function descendantIds(groups: Pick<Group, 'id' | 'parent_id'>[], id: string): Set<string> {
  const out = new Set<string>();
  const stack = [id];
  while (stack.length) {
    const p = stack.pop()!;
    for (const g of groups) {
      if (g.parent_id === p && !out.has(g.id)) {
        out.add(g.id);
        stack.push(g.id);
      }
    }
  }
  return out;
}

/** Can group `id` be dropped into `target` (null = top level)? Not into itself, its subtree, or where it already is. */
export function canMoveGroup(groups: Pick<Group, 'id' | 'parent_id'>[], id: string, target: string | null): boolean {
  const g = groups.find((x) => x.id === id);
  if (!g) return false;
  if ((g.parent_id ?? null) === target) return false;
  if (target === null) return true;
  return target !== id && !descendantIds(groups, id).has(target);
}

/** Root-to-leaf chain of groups ending at `id` (empty for the top level). */
export function groupPath<T extends Pick<Group, 'id' | 'parent_id'>>(groups: T[], id: string | null): T[] {
  const path: T[] = [];
  let cur = id;
  const seen = new Set<string>();
  while (cur && !seen.has(cur)) {
    seen.add(cur);
    const g = groups.find((x) => x.id === cur);
    if (!g) break;
    path.unshift(g);
    cur = g.parent_id;
  }
  return path;
}
