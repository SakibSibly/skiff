import { invoke, Channel } from '@tauri-apps/api/core';

export interface OpenParams {
  host: string;
  port: number;
  username: string;
  password: string;
  cols: number;
  rows: number;
}

/** Opens a session; `onData` receives raw PTY bytes (no JSON/base64 on the hot path). */
export async function openSession(p: OpenParams, onData: (b: Uint8Array) => void): Promise<string> {
  const output = new Channel<ArrayBuffer>();
  output.onmessage = (buf) => onData(new Uint8Array(buf));
  return invoke<string>('session_open', { params: p, output });
}

export const writeSession = (id: string, data: Uint8Array) =>
  invoke('session_write', { id, data: Array.from(data) });
export const resizeSession = (id: string, cols: number, rows: number) =>
  invoke('session_resize', { id, cols, rows });
export const closeSession = (id: string) => invoke('session_close', { id });
export const ackSession = (id: string, bytes: number) => invoke('session_ack', { id, bytes });
