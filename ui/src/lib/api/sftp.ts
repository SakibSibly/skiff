import { invoke, Channel } from '@tauri-apps/api/core';
import type { Listing } from './generated/Listing';
import type { Entry } from './generated/Entry';
import type { TransferInfo } from './generated/TransferInfo';
import type { TransferEvent } from './generated/TransferEvent';
import type { Resolution } from './generated/Resolution';

export type { Listing, Entry, TransferInfo, TransferEvent, Resolution };

export async function sftpOpen(sessionId: string, onEvent: (e: TransferEvent) => void): Promise<string> {
  const events = new Channel<TransferEvent>();
  events.onmessage = onEvent;
  return invoke<string>('sftp_open', { sessionId, events });
}
export const sftpClose = (sftpId: string) => invoke<void>('sftp_close', { sftpId });
export const sftpList = (sftpId: string, path: string) => invoke<Listing>('sftp_list', { sftpId, path });
export const sftpMkdir = (sftpId: string, path: string) => invoke<void>('sftp_mkdir', { sftpId, path });
export const sftpRename = (sftpId: string, from: string, to: string) =>
  invoke<void>('sftp_rename', { sftpId, from, to });
export const sftpDelete = (sftpId: string, path: string, recursive: boolean) =>
  invoke<void>('sftp_delete', { sftpId, path, recursive });
export const sftpChmod = (sftpId: string, path: string, mode: number) =>
  invoke<void>('sftp_chmod', { sftpId, path, mode });
export const sftpUpload = (sftpId: string, localPaths: string[], remoteDir: string) =>
  invoke<TransferInfo[]>('sftp_upload', { sftpId, localPaths, remoteDir });
export const sftpDownload = (sftpId: string, remotePaths: string[], localDir: string) =>
  invoke<TransferInfo[]>('sftp_download', { sftpId, remotePaths, localDir });
export const transferCancel = (sftpId: string, id: number) => invoke<void>('transfer_cancel', { sftpId, id });
export const transferResolve = (sftpId: string, conflictId: number, resolution: Resolution, applyToAll: boolean) =>
  invoke<void>('transfer_resolve', { sftpId, conflictId, resolution, applyToAll });
