import { invoke } from '@tauri-apps/api/core';
import type { Host } from './generated/Host';
import type { HostInput } from './generated/HostInput';
import type { Group } from './generated/Group';
import type { ImportReport } from './generated/ImportReport';

export type { Host, HostInput, Group, ImportReport };
export type { AuthKind } from './generated/AuthKind';

export const listHosts = (query?: string) => invoke<Host[]>('hosts_list', { query });
export const createHost = (input: HostInput) => invoke<Host>('host_create', { input });
export const updateHost = (id: string, input: HostInput) => invoke<Host>('host_update', { id, input });
export const deleteHost = (id: string) => invoke<void>('host_delete', { id });
export const duplicateHost = (id: string) => invoke<Host>('host_duplicate', { id });

export const listGroups = () => invoke<Group[]>('groups_list');
export const createGroup = (name: string, parentId?: string) => invoke<Group>('group_create', { name, parentId });
export const renameGroup = (id: string, name: string) => invoke<void>('group_rename', { id, name });
export const deleteGroup = (id: string) => invoke<void>('group_delete', { id });

export const importSshConfig = (path?: string) => invoke<ImportReport>('ssh_config_import', { path });

export const getSettings = () => invoke<Record<string, unknown>>('settings_get');
export const setSettings = (patch: Record<string, unknown>) =>
  invoke<Record<string, unknown>>('settings_set', { patch });
