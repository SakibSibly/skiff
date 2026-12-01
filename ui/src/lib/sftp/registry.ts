/** Lets window-level handlers (OS drag-and-drop) reach the SFTP panel of a tab. */
export interface UploadTarget {
  upload(paths: string[]): Promise<void>;
  cwd(): string;
  ready(): boolean;
}

const targets = new Map<string, UploadTarget>();

export function registerUploadTarget(tabId: string, t: UploadTarget): () => void {
  targets.set(tabId, t);
  return () => {
    if (targets.get(tabId) === t) targets.delete(tabId);
  };
}

export const getUploadTarget = (tabId: string) => targets.get(tabId);
