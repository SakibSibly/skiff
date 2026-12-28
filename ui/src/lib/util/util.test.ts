import { describe, expect, it } from 'vitest';
import { parseQuickConnect } from './quick';
import { fuzzyBest, fuzzyScore } from './fuzzy';

describe('parseQuickConnect', () => {
  it('parses user@host', () => {
    expect(parseQuickConnect('root@example.com')).toEqual({ username: 'root', host: 'example.com', port: 22 });
  });
  it('parses a port', () => {
    expect(parseQuickConnect(' deploy@10.0.0.5:2222 ')).toEqual({ username: 'deploy', host: '10.0.0.5', port: 2222 });
  });
  it('parses bracketed IPv6', () => {
    expect(parseQuickConnect('me@[::1]:2200')).toEqual({ username: 'me', host: '::1', port: 2200 });
  });
  it('rejects invalid input', () => {
    for (const bad of ['example.com', 'a@', '@b', 'a@b:0', 'a@b:70000', 'a b@c', 'a@b:x', '']) {
      expect(parseQuickConnect(bad), bad).toBeNull();
    }
  });
});

describe('fuzzy', () => {
  it('matches subsequences case-insensitively', () => {
    expect(fuzzyScore('wb1', 'Web Server 1')).not.toBeNull();
    expect(fuzzyScore('zzz', 'Web Server 1')).toBeNull();
    expect(fuzzyScore('', 'anything')).toBe(0);
  });
  it('ranks tighter matches higher', () => {
    expect(fuzzyScore('web', 'web-prod')!).toBeGreaterThan(fuzzyScore('web', 'w-e-b-x')!);
    expect(fuzzyScore('db', 'db.internal')!).toBeGreaterThan(fuzzyScore('db', 'redbase')!);
  });
  it('fuzzyBest uses the best field', () => {
    expect(fuzzyBest('prod', ['staging', 'prod-db'])).not.toBeNull();
    expect(fuzzyBest('prod', ['staging', 'dev'])).toBeNull();
  });
});

import { formatBytes, formatEta, formatMode, breadcrumbs, parentOf, joinPath, parseOctal, formatRate } from './format';

describe('format', () => {
  it('formats bytes', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(1023)).toBe('1023 B');
    expect(formatBytes(1536)).toBe('1.50 KiB');
    expect(formatBytes(5 * 1024 ** 3)).toBe('5.00 GiB');
    expect(formatRate(2048)).toBe('2.00 KiB/s');
  });
  it('formats ETA', () => {
    expect(formatEta(100, 10)).toBe('10s');
    expect(formatEta(65 * 10, 10)).toBe('1m 05s');
    expect(formatEta(3700 * 10, 10)).toBe('1h 01m');
    expect(formatEta(0, 10)).toBe('');
    expect(formatEta(100, 0)).toBe('');
  });
  it('formats modes', () => {
    expect(formatMode(0o755, 'file')).toBe('-rwxr-xr-x');
    expect(formatMode(0o644, 'dir')).toBe('drw-r--r--');
    expect(formatMode(0o4755, 'file')).toBe('-rwsr-xr-x');
    expect(formatMode(0o1777, 'dir')).toBe('drwxrwxrwt');
    expect(formatMode(null, 'file')).toBe('');
  });
  it('handles paths', () => {
    expect(breadcrumbs('/home/me')).toEqual([
      { name: '/', path: '/' },
      { name: 'home', path: '/home' },
      { name: 'me', path: '/home/me' },
    ]);
    expect(parentOf('/home/me')).toBe('/home');
    expect(parentOf('/home')).toBe('/');
    expect(parentOf('/')).toBe('/');
    expect(joinPath('/', 'a')).toBe('/a');
    expect(joinPath('/x', 'a')).toBe('/x/a');
  });
  it('parses octal modes', () => {
    expect(parseOctal('755')).toBe(0o755);
    expect(parseOctal('0644')).toBe(0o644);
    expect(parseOctal('889')).toBeNull();
    expect(parseOctal('7')).toBeNull();
  });
});

import { friendlyError } from './errors';
import { toFontStack, DEFAULT_FONT_STACK } from '../theme/fonts';
import { SCHEMES, schemeTheme, DEFAULT_DARK, DEFAULT_LIGHT } from '../theme/schemes';

describe('friendlyError', () => {
  it('has a specific title for each common failure', () => {
    for (const [code, title] of [
      ['dns', 'Host not found'],
      ['connection_refused', 'Connection refused'],
      ['timeout', 'Connection timed out'],
      ['auth_failed', 'Authentication failed'],
      ['hostkey_rejected', 'Host key rejected'],
    ] as const) {
      expect(friendlyError(code, 'm').title).toBe(title);
    }
    expect(friendlyError('weird', 'boom').detail).toBe('boom');
  });
});

describe('fonts', () => {
  it('builds safe font stacks', () => {
    expect(toFontStack('Fira Code')).toBe('"Fira Code", monospace');
    expect(toFontStack('"Fira Code", Hack')).toBe('"Fira Code", "Hack", monospace');
    expect(toFontStack('')).toBe(DEFAULT_FONT_STACK);
    expect(toFontStack('x; } body { display:none')).toBe(DEFAULT_FONT_STACK);
  });
});

describe('schemes', () => {
  it('ships at least six schemes with full ANSI palettes', () => {
    expect(SCHEMES.length).toBeGreaterThanOrEqual(7);
    for (const s of SCHEMES) {
      expect(s.theme.background, s.id).toMatch(/^#/);
      expect(s.theme.brightWhite, s.id).toMatch(/^#/);
    }
  });
  it('default follows the app theme', () => {
    expect(schemeTheme('default', true)).toBe(DEFAULT_DARK);
    expect(schemeTheme('default', false)).toBe(DEFAULT_LIGHT);
    expect(schemeTheme('dracula', false).background).toBe('#282a36');
    expect(schemeTheme('unknown', true)).toBe(DEFAULT_DARK);
  });
});

import { sanitizeTerminal, DEFAULT_TERMINAL } from '../stores/settings.svelte';

describe('sanitizeTerminal', () => {
  it('returns defaults for junk', () => {
    expect(sanitizeTerminal(null)).toEqual(DEFAULT_TERMINAL);
    expect(sanitizeTerminal('x')).toEqual(DEFAULT_TERMINAL);
    expect(sanitizeTerminal({ fontSize: 'big', cursorStyle: 'wild', scrollback: NaN })).toEqual(DEFAULT_TERMINAL);
  });
  it('clamps ranges', () => {
    const s = sanitizeTerminal({ fontSize: 500, lineHeight: 0.2, scrollback: 5 });
    expect(s.fontSize).toBe(48);
    expect(s.lineHeight).toBe(1);
    expect(s.scrollback).toBe(1000);
  });
  it('keeps valid values', () => {
    const s = sanitizeTerminal({
      scheme: 'nord',
      fontSize: 16,
      cursorStyle: 'bar',
      cursorBlink: false,
      copyOnSelect: true,
    });
    expect(s).toMatchObject({
      scheme: 'nord',
      fontSize: 16,
      cursorStyle: 'bar',
      cursorBlink: false,
      copyOnSelect: true,
    });
  });
});

import { zoomStep } from './zoom';
import { clampScale } from '../stores/settings.svelte';

describe('zoomStep', () => {
  const ev = (o: object) => ({ ctrlKey: true, altKey: false, metaKey: false, key: '', code: '', ...o });
  it('recognises zoom chords', () => {
    expect(zoomStep(ev({ key: '=' }))).toBe(1);
    expect(zoomStep(ev({ key: '+' }))).toBe(1);
    expect(zoomStep(ev({ code: 'NumpadAdd', key: '+' }))).toBe(1);
    expect(zoomStep(ev({ key: '-' }))).toBe(-1);
    expect(zoomStep(ev({ code: 'NumpadSubtract', key: '-' }))).toBe(-1);
    expect(zoomStep(ev({ key: '0' }))).toBe(0);
  });
  it('ignores everything else', () => {
    expect(zoomStep(ev({ key: 'a' }))).toBeNull();
    expect(zoomStep(ev({ key: '=', ctrlKey: false }))).toBeNull();
    expect(zoomStep(ev({ key: '=', altKey: true }))).toBeNull();
  });
});

import { altDigit, tabIndexForDigit } from './tabkey';
import { canMoveGroup, descendantIds, groupPath } from './groups';

describe('Alt+digit tab switching', () => {
  const ev = (o: object) => ({ ctrlKey: false, altKey: true, metaKey: false, shiftKey: false, code: 'Digit1', ...o });
  it('reads the digit from the physical key', () => {
    expect(altDigit(ev({ code: 'Digit1' }))).toBe(1);
    expect(altDigit(ev({ code: 'Digit9' }))).toBe(9);
  });
  it('ignores other chords', () => {
    expect(altDigit(ev({ altKey: false }))).toBeNull();
    expect(altDigit(ev({ ctrlKey: true }))).toBeNull();
    expect(altDigit(ev({ shiftKey: true }))).toBeNull();
    expect(altDigit(ev({ code: 'Digit0' }))).toBe(0);
    expect(altDigit(ev({ code: 'KeyA' }))).toBeNull();
  });
  it('maps digits to tabs, with 9 and out-of-range going to the last tab', () => {
    expect(tabIndexForDigit(1, 3)).toBe(0);
    expect(tabIndexForDigit(2, 3)).toBe(1);
    expect(tabIndexForDigit(3, 3)).toBe(2);
    expect(tabIndexForDigit(5, 3)).toBe(2);
    expect(tabIndexForDigit(9, 12)).toBe(11);
    expect(tabIndexForDigit(1, 1)).toBe(0);
    expect(tabIndexForDigit(4, 0)).toBeNull();
  });
});

describe('group tree helpers', () => {
  const g = (id: string, parent_id: string | null) => ({ id, parent_id });
  const tree = [g('a', null), g('b', 'a'), g('c', 'b'), g('d', null)];
  it('finds all descendants', () => {
    expect([...descendantIds(tree, 'a')].sort()).toEqual(['b', 'c']);
    expect(descendantIds(tree, 'd').size).toBe(0);
  });
  it('refuses moves that create a cycle or change nothing', () => {
    expect(canMoveGroup(tree, 'a', 'c')).toBe(false);
    expect(canMoveGroup(tree, 'a', 'a')).toBe(false);
    expect(canMoveGroup(tree, 'b', 'a')).toBe(false);
    expect(canMoveGroup(tree, 'a', null)).toBe(false);
  });
  it('allows valid moves', () => {
    expect(canMoveGroup(tree, 'c', null)).toBe(true);
    expect(canMoveGroup(tree, 'c', 'd')).toBe(true);
    expect(canMoveGroup(tree, 'd', 'c')).toBe(true);
    expect(canMoveGroup(tree, 'nope', null)).toBe(false);
  });
  it('builds the breadcrumb path', () => {
    expect(groupPath(tree, 'c').map((x) => x.id)).toEqual(['a', 'b', 'c']);
    expect(groupPath(tree, null)).toEqual([]);
  });
});

describe('clampScale', () => {
  it('keeps the interface scale in a usable range', () => {
    expect(clampScale(0.1)).toBe(0.8);
    expect(clampScale(9)).toBe(2);
    expect(clampScale(1.25)).toBe(1.3);
    expect(clampScale(NaN)).toBe(1);
  });
});

import { compileRules, findMatches, sanitizeHighlight, DEFAULT_HIGHLIGHT } from '../terminal/highlight-rules';

describe('automatic terminal highlighting', () => {
  const find = (text: string, p = DEFAULT_HIGHLIGHT) =>
    findMatches(text, compileRules(p)).map((m) => [text.slice(m.start, m.end), m.color]);

  it('colours shell prompts like the settings preview', () => {
    expect(find('user@host:~/projects$ ls')).toEqual([
      ['user@host', 'green'],
      ['~/projects', 'blue'],
    ]);
    expect(find('root@race:/# ')).toEqual([
      ['root@race', 'green'],
      ['/', 'blue'],
    ]);
    expect(find('dev@box:~$ ')).toEqual([
      ['dev@box', 'green'],
      ['~', 'blue'],
    ]);
  });
  it('does not treat mid-line text as a prompt', () => {
    expect(find('echo a@b:c$ x')).toEqual([]);
  });
  it('colours errors, warnings, success, info, IPs and times', () => {
    expect(find('ERROR: connection refused')).toEqual([
      ['ERROR', 'red'],
      ['refused', 'red'],
    ]);
    expect(find('warning: deprecated')).toEqual([
      ['warning', 'yellow'],
      ['deprecated', 'yellow'],
    ]);
    expect(find('Tests passed, build OK')).toEqual([
      ['passed', 'green'],
      ['OK', 'green'],
    ]);
    expect(find('[debug] listening on 10.0.0.5:8080')).toEqual([
      ['debug', 'cyan'],
      ['10.0.0.5:8080', 'magenta'],
    ]);
    expect(find('2026-12-01 10:15:00 boot')).toEqual([['2026-12-01 10:15:00', 'blue']]);
    expect(find('up 10:15:00')).toEqual([['10:15:00', 'blue']]);
    expect(find('link fe80::1 and 2001:db8:0:0:0:0:0:1')).toEqual([
      ['fe80::1', 'magenta'],
      ['2001:db8:0:0:0:0:0:1', 'magenta'],
    ]);
  });
  it('matches whole words only', () => {
    expect(find('terrorist okapi errand')).toEqual([]);
  });
  it('can be switched off', () => {
    expect(find('error', { enabled: false })).toEqual([]);
  });
  it('sanitises stored prefs, ignoring the old groups/custom shape', () => {
    expect(sanitizeHighlight(null)).toEqual(DEFAULT_HIGHLIGHT);
    expect(sanitizeHighlight({ enabled: false, groups: {}, custom: [{ pattern: 'x' }] })).toEqual({ enabled: false });
  });
});
