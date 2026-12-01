import type { OpenParams } from '../api/session';
import type { Host } from '../api/hosts';

export type Status = 'connecting' | 'authenticating' | 'connected' | 'disconnected';
export type SessionParams = Omit<OpenParams, 'cols' | 'rows'>;

export interface Tab {
  id: string;
  title: string;
  params: SessionParams;
  status: Status;
  /** Live SSH session id (null while disconnected). */
  sessionId: string | null;
  sftpOpen: boolean;
}

export function paramsForHost(h: Host): SessionParams {
  return {
    host: h.hostname,
    port: h.port,
    username: h.username,
    auth:
      h.auth_method === 'key'
        ? { kind: 'key', identity_file: h.identity_file ?? '' }
        : h.auth_method === 'agent'
          ? { kind: 'agent' }
          : { kind: 'password' },
    host_id: h.id,
    save_secret: false,
  };
}

class TabsStore {
  tabs = $state<Tab[]>([]);
  activeId = $state<string | null>(null);

  active = $derived(this.tabs.find((t) => t.id === this.activeId) ?? null);

  open(title: string, params: SessionParams) {
    const tab: Tab = { id: crypto.randomUUID(), title, params, status: 'connecting', sessionId: null, sftpOpen: false };
    this.tabs.push(tab);
    this.activeId = tab.id;
  }

  close(id: string) {
    const i = this.tabs.findIndex((t) => t.id === id);
    if (i < 0) return;
    this.tabs.splice(i, 1);
    if (this.activeId === id) this.activeId = (this.tabs[i] ?? this.tabs[i - 1])?.id ?? null;
  }

  setSession(id: string, sessionId: string | null) {
    const t = this.tabs.find((t) => t.id === id);
    if (t) t.sessionId = sessionId;
  }

  toggleSftp(id: string | null = this.activeId) {
    const t = this.tabs.find((t) => t.id === id);
    if (t) t.sftpOpen = !t.sftpOpen;
  }

  setStatus(id: string, status: Status) {
    const t = this.tabs.find((t) => t.id === id);
    if (t) t.status = status;
  }

  move(from: number, to: number) {
    if (from === to || from < 0 || to < 0 || from >= this.tabs.length || to >= this.tabs.length) return;
    const [t] = this.tabs.splice(from, 1);
    this.tabs.splice(to, 0, t);
  }

  cycle(delta: 1 | -1) {
    if (this.tabs.length < 2) return;
    const i = this.tabs.findIndex((t) => t.id === this.activeId);
    this.activeId = this.tabs[(i + delta + this.tabs.length) % this.tabs.length].id;
  }
}

export const tabsStore = new TabsStore();
