type AltKey = Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'metaKey' | 'shiftKey' | 'code'>;

/** Which digit (1-9) does this Alt+digit chord press? null when it is not one. Uses the physical key so layouts agree. */
export function altDigit(e: AltKey): number | null {
  if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return null;
  const m = /^Digit([1-9])$/.exec(e.code);
  return m ? Number(m[1]) : null;
}

/**
 * Tab index for Alt+<digit>: that tab, but Alt+9 and any number past the last tab go to the last tab
 * (browser convention). null when there are no tabs.
 */
export function tabIndexForDigit(digit: number, count: number): number | null {
  if (count < 1) return null;
  return digit === 9 || digit > count ? count - 1 : digit - 1;
}
