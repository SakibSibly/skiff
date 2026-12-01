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
