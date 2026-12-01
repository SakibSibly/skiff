import * as api from '../api/hosts';
import type { Host, Group } from '../api/hosts';
import { fuzzyBest } from '../util/fuzzy';

class HostsStore {
  hosts = $state<Host[]>([]);
  groups = $state<Group[]>([]);
  query = $state('');
  loaded = $state(false);
  error = $state<string | null>(null);

  async load() {
    try {
      [this.hosts, this.groups] = await Promise.all([api.listHosts(), api.listGroups()]);
      this.error = null;
    } catch (e) {
      this.error = (e as { message?: string })?.message ?? String(e);
    } finally {
      this.loaded = true;
    }
  }

  /** Hosts matching the search box (fuzzy over label, hostname, user, tags), best first. */
  filtered = $derived.by(() => {
    const q = this.query.trim();
    if (!q) return this.hosts;
    return this.hosts
      .map((h) => ({ h, s: fuzzyBest(q, [h.label, h.hostname, h.username, ...h.tags]) }))
      .filter((x): x is { h: Host; s: number } => x.s !== null)
      .sort((a, b) => b.s - a.s)
      .map((x) => x.h);
  });

  byId(id: string) {
    return this.hosts.find((h) => h.id === id);
  }
  childrenOf(parent: string | null) {
    return this.groups.filter((g) => (g.parent_id ?? null) === parent);
  }
}

export const hostsStore = new HostsStore();
