/** Is this a terminal-zoom key chord? (Ctrl+=, Ctrl++, Ctrl+-, Ctrl+0, plus the numpad variants) */
export function isZoomKey(e: Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'metaKey' | 'key' | 'code'>): boolean {
  return zoomStep(e) !== null;
}

/** +1 / -1 for zoom in / out, 0 for reset, null when the event is not a zoom chord. */
export function zoomStep(e: Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'metaKey' | 'key' | 'code'>): 1 | -1 | 0 | null {
  if (!e.ctrlKey || e.altKey || e.metaKey) return null;
  if (e.key === '+' || e.key === '=' || e.code === 'NumpadAdd') return 1;
  if (e.key === '-' || e.code === 'NumpadSubtract') return -1;
  if (e.key === '0' || e.code === 'Numpad0') return 0;
  return null;
}
