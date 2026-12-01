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
