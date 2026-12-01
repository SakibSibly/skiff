// Measures cold start and idle memory of the real release app (1 connected tab).
// Prereqs: release build, scripts/test-sshd.sh start, tauri-driver installed. Isolates HOME/XDG like run.mjs.
import { spawn, execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Session } from './wd.mjs';

const root = resolve(import.meta.dirname, '../..');
const port = process.env.SKIFF_TEST_SSH_PORT ?? '2222';
const data = mkdtempSync(join(tmpdir(), 'skiff-perf-data-'));
const home = mkdtempSync(join(tmpdir(), 'skiff-perf-home-'));
mkdirSync(join(home, '.ssh'));

const pssMiB = (pid) => {
  try {
    const m = readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8').match(/^Pss:\s+(\d+) kB/m);
    return m ? Number(m[1]) / 1024 : 0;
  } catch {
    return 0;
  }
};
const tree = (pid) => {
  const kids = execFileSync('pgrep', ['-P', String(pid)], { encoding: 'utf8' })
    .split('\n')
    .filter(Boolean)
    .map(Number);
  return [
    pid,
    ...kids.flatMap((k) => {
      try {
        return tree(k);
      } catch {
        return [k];
      }
    }),
  ];
};
const safeTree = (pid) => {
  try {
    return tree(pid);
  } catch {
    return [pid];
  }
};

const driver = spawn('tauri-driver', [], { stdio: 'ignore', env: { ...process.env, XDG_DATA_HOME: data, HOME: home } });
await new Promise((r) => setTimeout(r, 1500));
let s;
try {
  const t0 = performance.now();
  s = await Session.create(join(root, 'target/release/skiff'));
  await s.waitText('h1', 'Welcome to Skiff');
  const startMs = performance.now() - t0;
  // Time since the webview started navigating, when the first screen is visible (excludes process launch + driver setup).
  const pageMs = await s.exec("return Math.round(document.querySelector('h1') ? performance.now() : -1)");

  const pid = Number(execFileSync('pgrep', ['-x', 'skiff'], { encoding: 'utf8' }).split('\n')[0]);
  await new Promise((r) => setTimeout(r, 2000));
  const welcome = safeTree(pid).reduce((a, p) => a + pssMiB(p), 0);

  await s.click(await s.waitText('button', 'Add host'));
  const f = await s.waitFor(async () => {
    const a = await s.findAll('css selector', 'form input.input');
    return a.length >= 4 && a;
  }, 'form');
  await s.type(f[0], 'perf');
  await s.type(f[1], '127.0.0.1');
  await s.clear(f[2]);
  await s.type(f[2], port);
  await s.type(f[3], 'skiff');
  await s.click(await s.xpath('//form//button[normalize-space(.)="Add host"]'));
  const row = await s.waitFor(() => s.xpath('//div[@role="button"][contains(., "perf")]'), 'row');
  await s.call('POST', '/actions', {
    actions: [
      {
        type: 'pointer',
        id: 'm',
        parameters: { pointerType: 'mouse' },
        actions: [
          { type: 'pointerMove', duration: 0, origin: { 'element-6066-11e4-a52e-4f735466cecf': row }, x: 0, y: 0 },
          { type: 'pointerDown', button: 0 },
          { type: 'pointerUp', button: 0 },
          { type: 'pointerDown', button: 0 },
          { type: 'pointerUp', button: 0 },
        ],
      },
    ],
  });
  await s.waitText('h2', 'Password required');
  await s.type(await s.css('div[role=dialog] input[type=password]'), 'skiff');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Connect"]'));
  await s.waitText('h2', 'Unknown host');
  await s.click(await s.xpath('//button[normalize-space(.)="Accept and continue"]'));
  await s.waitFor(() => s.css('.xterm-helper-textarea'), 'terminal');
  await new Promise((r) => setTimeout(r, 4000));
  const pids = safeTree(pid);
  const parts = pids.map((p) => [readFileSync(`/proc/${p}/comm`, 'utf8').trim(), pssMiB(p)]);
  const total = parts.reduce((a, [, m]) => a + m, 0);
  // Render throughput: the remote `cat` only finishes as fast as the UI consumes output (flow control), so the
  // remote-side timestamps measure end-to-end terminal throughput.
  const ssh = (cmd) =>
    execFileSync(
      'sshpass',
      [
        '-p',
        'skiff',
        'ssh',
        '-o',
        'StrictHostKeyChecking=no',
        '-o',
        'UserKnownHostsFile=/dev/null',
        '-o',
        'LogLevel=ERROR',
        '-p',
        port,
        'skiff@127.0.0.1',
        cmd,
      ],
      { encoding: 'utf8' },
    );
  ssh('[ -s /tmp/big.txt ] || (head -c 38000000 /dev/urandom | base64 > /tmp/big.txt)');
  const bytes = Number(ssh('stat -c %s /tmp/big.txt'));
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.keys('date +%s.%N > /tmp/t0; cat /tmp/big.txt; date +%s.%N > /tmp/t1\n');
  await s.waitFor(
    () => {
      try {
        return ssh('cat /tmp/t1').trim() && Number(ssh('cat /tmp/t1')) > Number(ssh('cat /tmp/t0'));
      } catch {
        return false;
      }
    },
    'cat finished',
    120000,
  );
  const secs = Number(ssh('cat /tmp/t1')) - Number(ssh('cat /tmp/t0'));
  const peak = safeTree(pid).reduce((a, p) => a + pssMiB(p), 0);
  console.log(
    `cat ${(bytes / 1048576).toFixed(0)} MiB: ${secs.toFixed(2)} s = ${(bytes / 1048576 / secs).toFixed(1)} MiB/s; PSS after: ${peak.toFixed(0)} MiB`,
  );
  console.log(
    `first screen visible ${pageMs} ms after the page started loading (window itself maps in ~0.1 s); whole driver round trip ${(startMs / 1000).toFixed(2)} s`,
  );
  console.log(`idle PSS, no tabs:  ${welcome.toFixed(0)} MiB`);
  console.log(
    `idle PSS, 1 tab:    ${total.toFixed(0)} MiB  ${parts.map(([n, m]) => `${n} ${m.toFixed(0)}`).join(', ')}`,
  );
} catch (e) {
  console.error('perf failed:', e.message);
  process.exitCode = 1;
} finally {
  await s?.quit();
  driver.kill();
}
