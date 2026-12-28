import { invoke, Channel } from '@tauri-apps/api/core';

export type Auth =
  | { kind: 'password'; password?: string }
  | { kind: 'key'; identity_file: string; passphrase?: string }
  | { kind: 'agent' };

export interface OpenParams {
  host: string;
  port: number;
  username: string;
  auth: Auth;
  host_id?: string;
  save_secret: boolean;
  cols: number;
  rows: number;
}

export interface AppError {
  code: string;
  message: string;
}

export type UiEvent =
  | { type: 'status'; state: 'connecting' | 'authenticating' | 'connected' | 'disconnected'; reason: string | null }
  | {
      type: 'hostkey_prompt';
      prompt_id: number;
      host: string;
      port: number;
      key_type: string;
      fingerprint_sha256: string;
      is_changed: boolean;
      old_fingerprint: string | null;
    }
  | {
      type: 'kbd_prompt';
      prompt_id: number;
      name: string;
      instructions: string;
      prompts: { text: string; echo: boolean }[];
    };

/** Opens a session; `onData` receives raw PTY bytes (no JSON/base64 on the hot path). */
export async function openSession(
  params: OpenParams,
  onData: (b: Uint8Array) => void,
  onEvent: (e: UiEvent) => void,
): Promise<string> {
  const output = new Channel<ArrayBuffer>();
  output.onmessage = (buf) => onData(new Uint8Array(buf));
  const events = new Channel<UiEvent>();
  events.onmessage = onEvent;
  return invoke<string>('session_open', { params, output, events });
}

export const writeSession = (id: string, data: Uint8Array) => invoke('session_write', { id, data: Array.from(data) });
export const resizeSession = (id: string, cols: number, rows: number) => invoke('session_resize', { id, cols, rows });
export const closeSession = (id: string) => invoke('session_close', { id });
export const ackSession = (id: string, bytes: number) => invoke('session_ack', { id, bytes });
export const hostkeyRespond = (promptId: number, accept: boolean, persist: boolean) =>
  invoke('hostkey_respond', { promptId, accept, persist });
export const kbdRespond = (promptId: number, answers: string[] | null) => invoke('kbd_respond', { promptId, answers });

export const secretSet = (hostId: string, secretKind: 'password' | 'passphrase', value: string) =>
  invoke('secret_set', { hostId, secretKind, value });
export const secretDelete = (hostId: string, secretKind: 'password' | 'passphrase') =>
  invoke('secret_delete', { hostId, secretKind });
export const secretGet = (hostId: string, secretKind: 'password' | 'passphrase') =>
  invoke<string | null>('secret_get', { hostId, secretKind });
/** Detect (and remember) the remote OS of a live session; resolves to its id, or null if unknown. */
export const sessionDetectOs = (id: string, hostId: string) =>
  invoke<string | null>('session_detect_os', { id, hostId });
export const secretExists = (hostId: string, secretKind: 'password' | 'passphrase') =>
  invoke<boolean>('secret_exists', { hostId, secretKind });
