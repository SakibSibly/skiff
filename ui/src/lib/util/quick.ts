export interface QuickTarget {
  username: string;
  host: string;
  port: number;
}

/** Parses `user@host[:port]` (IPv6 as `user@[::1]:2222`). Returns null if not a valid target. */
export function parseQuickConnect(input: string): QuickTarget | null {
  const m = input.trim().match(/^([^@\s:/]+)@(\[[0-9a-fA-F:.]+\]|[^@\s:/\[\]]+)(?::(\d{1,5}))?$/);
  if (!m) return null;
  const port = m[3] ? Number(m[3]) : 22;
  if (port < 1 || port > 65535) return null;
  const host = m[2].startsWith('[') ? m[2].slice(1, -1) : m[2];
  return { username: m[1], host, port };
}
