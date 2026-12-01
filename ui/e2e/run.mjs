// End-to-end smoke test: real app (tauri-driver + WebKitWebDriver) against a local sshd.
// Prereqs: cargo build --release -p skiff --features tauri/custom-protocol; scripts/test-sshd.sh start; tauri-driver on :4444.
import { spawn } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Session } from './wd.mjs';

const root = resolve(import.meta.dirname, '../..');
const out = process.env.E2E_OUT ?? '/tmp/skiff-e2e';
mkdirSync(out, { recursive: true });
const port = process.env.SKIFF_TEST_SSH_PORT ?? '2222';
const data = mkdtempSync(join(tmpdir(), 'skiff-e2e-data-'));
const home = mkdtempSync(join(tmpdir(), 'skiff-e2e-home-')); // isolated ~/.ssh/known_hosts
mkdirSync(join(home, '.ssh'));

// The app inherits the driver's environment: isolate its database and ~/.ssh from the real ones.
// (No secrets are written to the keyring: the password is typed into the prompt, not saved.)
const driver = spawn('tauri-driver', [], { stdio: 'inherit', env: { ...process.env, XDG_DATA_HOME: data, HOME: home } });
await new Promise((r) => setTimeout(r, 1500));
let s;
let step = 'start';
const shot = async (n) => { await new Promise((r) => setTimeout(r, 350)); await s.screenshot(join(out, `${n}.png`)); }; // let animations settle
const log = (m) => { step = m; console.log('•', m); };

try {
  s = await Session.create(join(root, 'target/release/skiff'));

  log('welcome screen');
  await s.waitText('h1', 'Welcome to Skiff');
  await shot('01-welcome');

  log('add host dialog');
  await s.click(await s.waitText('button', 'Add host'));
  const inputs = await s.waitFor(async () => { const a = await s.findAll('css selector', 'form input.input'); return a.length >= 4 && a; }, 'form inputs');
  await s.type(inputs[0], 'Test box');
  await s.type(inputs[1], '127.0.0.1');
  await s.clear(inputs[2]); await s.type(inputs[2], port);
  await s.type(inputs[3], 'skiff');
  await s.type(await s.css('form input[placeholder="prod, web"]'), 'lab, e2e');
  await shot('02-host-dialog');
  await s.click(await s.xpath('//form//button[normalize-space(.)="Add host"]'));
  await s.waitText('div', 'Test box');
  await shot('03-host-listed');

  log('connect (double-click) + host key prompt');
  const row = await s.waitFor(() => s.xpath('//div[@role="button"][contains(., "Test box")]'), 'host row');
  await s.call('POST', '/actions', { actions: [{ type: 'pointer', id: 'm', parameters: { pointerType: 'mouse' }, actions: [
    { type: 'pointerMove', duration: 0, origin: { 'element-6066-11e4-a52e-4f735466cecf': row }, x: 0, y: 0 },
    { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }, { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 } ] }] });
  // No stored password: the prompt comes first, then the host key prompt.
  await s.waitText('h2', 'Password required');
  await s.type(await s.css('div[role=dialog] input[type=password]'), 'skiff');
  await shot('04a-password-prompt');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Connect"]'));
  await s.waitText('h2', 'Unknown host');
  await shot('04b-hostkey-prompt');
  await s.click(await s.xpath('//button[normalize-space(.)="Accept and continue"]'));

  log('terminal I/O (touch marker via shell)');
  await s.waitFor(() => s.css('.xterm-helper-textarea'), 'xterm');
  await new Promise((r) => setTimeout(r, 2500)); // shell prompt
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.keys('touch e2e-$((40+2)).marker\n');
  await new Promise((r) => setTimeout(r, 800));
  await shot('05-terminal');

  log('open SFTP panel and see the marker file');
  await s.click(await s.css('button[aria-label="Toggle file browser"]'));
  await s.waitCss('section[aria-label="SFTP file browser"]');
  await s.waitFor(() => s.xpath('//div[@role="row"][contains(., "e2e-42.marker")]'), 'marker in listing', 20000);
  await shot('06-sftp-listing');

  log('mkdir via dialog');
  await s.click(await s.css('button[aria-label="New folder"]'));
  const nameInput = await s.waitCss('div[role=dialog] input');
  await s.type(nameInput, 'uploads');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Create"]'));
  await s.waitFor(() => s.xpath('//div[@role="row"][contains(., "uploads")]'), 'uploads dir');

  log('drop-upload a folder into the cwd (simulated OS drop)');
  const dropName = `drop-${Date.now()}`;
  const src = join(data, dropName); mkdirSync(join(src, 'sub/empty'), { recursive: true });
  writeFileSync(join(src, 'hello.txt'), 'hello from e2e\n'); writeFileSync(join(src, 'sub/big.bin'), Buffer.alloc(3_000_000, 7));
  await s.exec(`return window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'tauri://drag-drop', payload: { paths: [${JSON.stringify(src)}], position: { x: 10, y: 10 } } })`);
  await s.waitFor(() => s.xpath(`//aside[@aria-label="Transfers"]//div[contains(., "${dropName}")]`), 'transfer item');
  await s.waitFor(() => s.xpath('//aside[@aria-label="Transfers"]//div[contains(@class,"tmeta")][starts-with(normalize-space(.), "Done")]'), 'transfer done');
  await shot('07-uploaded');
  await s.waitFor(() => s.xpath(`//div[@role="row"][contains(., "${dropName}")]`), 'dropped dir in listing');

  log('upload the same folder again -> conflict dialog -> Skip (apply to all)');
  await s.exec(`return window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'tauri://drag-drop', payload: { paths: [${JSON.stringify(src)}], position: { x: 10, y: 10 } } })`);
  await s.waitText('h2', 'File already exists');
  await shot('07b-conflict');
  await s.click(await s.xpath('//div[@role="dialog"]//label[contains(., "Apply to the rest")]//input'));
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Skip"]'));
  await s.waitFor(() => s.xpath('//aside[@aria-label="Transfers"]//div[contains(@class,"tmeta")][contains(., "skipped")]'), 'skipped summary');

  log('context menu, chmod dialog');
  const dm = await s.xpath('//div[@role="row"][contains(., "e2e-42.marker")]');
  await s.exec('arguments[0].scrollIntoView({ block: "center" })', [{ 'element-6066-11e4-a52e-4f735466cecf': dm }]);
  await s.call('POST', '/actions', { actions: [{ type: 'pointer', id: 'm2', parameters: { pointerType: 'mouse' }, actions: [
    { type: 'pointerMove', duration: 0, origin: { 'element-6066-11e4-a52e-4f735466cecf': dm }, x: 0, y: 0 },
    { type: 'pointerDown', button: 2 }, { type: 'pointerUp', button: 2 }] }] });
  await s.waitCss('div[role=menu]');
  await shot('08-context-menu');
  await s.click(await s.xpath('//div[@role="menu"]//button[contains(., "Permissions")]'));
  await s.waitText('h2', 'Permissions');
  await shot('09-chmod');
  const oct = await s.css('div[role=dialog] input[inputmode=numeric]');
  await s.clear(oct); await s.type(oct, '600');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Apply"]'));
  await s.waitFor(async () => { const t = await s.text(await s.xpath('//div[@role="row"][contains(., "e2e-42.marker")]')); return t.includes('rw-------'); }, 'mode 600 shown');

  log('theme toggle -> light');
  for (let i = 0; i < 3; i++) {
    const t = await s.exec('return document.documentElement.dataset.theme');
    if (t === 'light') break;
    await s.click(await s.css('button[aria-label^="Change theme"]'));
  }
  await shot('10-light');

  console.log('\nE2E PASSED');
} catch (e) {
  console.error(`\nE2E FAILED at "${step}":`, e.message);
  try { await shot('failure'); } catch {}
  process.exitCode = 1;
} finally {
  await s?.quit();
  driver.kill();
}
