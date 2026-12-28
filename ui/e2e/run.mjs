// End-to-end smoke test: real app (tauri-driver + WebKitWebDriver) against a local sshd.
// Prereqs: cargo build --release -p skiff --features tauri/custom-protocol; scripts/test-sshd.sh start; tauri-driver on :4444.
import { spawn, execFileSync } from 'node:child_process';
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
const driver = spawn('tauri-driver', [], {
  stdio: 'inherit',
  env: { ...process.env, XDG_DATA_HOME: data, HOME: home },
});
await new Promise((r) => setTimeout(r, 1500));
let s;
let savedClipboard = null; // the user's clipboard text, restored at the end when the clipboard step ran
let step = 'start';
const shot = async (n) => {
  await new Promise((r) => setTimeout(r, 350));
  await s.screenshot(join(out, `${n}.png`));
}; // let animations settle
const log = (m) => {
  step = m;
  console.log('•', m);
};

try {
  s = await Session.create(join(root, 'target/release/skiff'));

  log('welcome screen');
  await s.waitText('h1', 'Welcome to Skiff');
  await shot('01-welcome');

  log('add host dialog');
  await s.click(await s.waitText('button', 'Add host'));
  const inputs = await s.waitFor(async () => {
    const a = await s.findAll('css selector', 'form input.input');
    return a.length >= 4 && a;
  }, 'form inputs');
  await s.type(inputs[0], 'Test box');
  await s.type(inputs[1], '127.0.0.1');
  await s.clear(inputs[2]);
  await s.type(inputs[2], port);
  await s.type(inputs[3], 'skiff');
  await s.type(await s.css('form input[placeholder="prod, web"]'), 'lab, e2e');
  await shot('02-host-dialog');
  await s.click(await s.xpath('//form//button[normalize-space(.)="Add host"]'));
  await s.waitText('div', 'Test box');
  await shot('03-host-listed');

  log('connect (double-click) + host key prompt');
  const row = await s.waitFor(() => s.xpath('//div[@role="button"][contains(., "Test box")]'), 'host row');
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

  log('clipboard: copy a selection (triple-click + Ctrl+Shift+C) and paste (Ctrl+Shift+V)');
  let haveWl = true;
  try {
    execFileSync('wl-paste', ['--version']);
  } catch {
    haveWl = false;
  }
  // Wayland only lets the focused window write the clipboard; a background test window may not have focus.
  let clipboardTested = false;
  if (haveWl && (await s.exec('return document.hasFocus()'))) {
    clipboardTested = true;
    try {
      savedClipboard = execFileSync('wl-paste', ['--no-newline'], { encoding: 'utf8' }); // restored at the end
    } catch {
      /* clipboard was empty */
    }
    await shot('05b-before-clipboard');
    // Selecting + copying depends on window focus under Wayland, so retry a few times.
    let copied = '';
    for (let attempt = 0; attempt < 4 && !copied.includes('touch e2e-'); attempt++) {
      execFileSync('wl-copy', ['--clear'], { stdio: 'ignore' });
      await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
      await s.call('POST', '/actions', {
        actions: [
          {
            type: 'pointer',
            id: 'm4',
            parameters: { pointerType: 'mouse' },
            actions: [
              { type: 'pointerMove', duration: 0, origin: 'viewport', x: 450, y: 83 },
              ...[0, 1, 2].flatMap(() => [
                { type: 'pointerDown', button: 0 },
                { type: 'pointerUp', button: 0 },
              ]),
            ],
          },
        ],
      });
      await new Promise((r) => setTimeout(r, 400));
      await s.chord(['Control', 'Shift', 'C']);
      await new Promise((r) => setTimeout(r, 500));
      try {
        copied = execFileSync('wl-paste', ['--no-newline'], { encoding: 'utf8' });
      } catch {
        copied = '';
      }
    }
    if (!copied.includes('touch e2e-'))
      throw new Error('clipboard did not receive the selection: ' + JSON.stringify(copied));
    execFileSync('wl-copy', ['touch pasted-ok.marker'], { stdio: 'ignore' });
    await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
    await s.chord(['Control', 'Shift', 'V']);
    await new Promise((r) => setTimeout(r, 400));
    await s.keys('\n');
    await new Promise((r) => setTimeout(r, 600));
  } else console.log('  (clipboard step skipped: needs wl-paste and a focused window)');

  log('open SFTP panel and see the marker file');
  await s.click(await s.css('button[aria-label="Toggle file browser"]'));
  await s.waitCss('section[aria-label="SFTP file browser"]');
  await s.waitFor(() => s.xpath('//div[@role="row"][contains(., "e2e-42.marker")]'), 'marker in listing', 20000);
  if (clipboardTested)
    await s.waitFor(
      () => s.xpath('//div[@role="row"][contains(., "pasted-ok.marker")]'),
      'pasted command ran (Ctrl+Shift+V works)',
      20000,
    );
  await shot('06-sftp-listing');

  log('mkdir via dialog');
  await s.click(await s.css('button[aria-label="New folder"]'));
  const nameInput = await s.waitCss('div[role=dialog] input');
  await s.type(nameInput, 'uploads');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Create"]'));
  await s.waitFor(() => s.xpath('//div[@role="row"][contains(., "uploads")]'), 'uploads dir');

  log('drop-upload a folder into the cwd (simulated OS drop)');
  const dropName = `drop-${Date.now()}`;
  const src = join(data, dropName);
  mkdirSync(join(src, 'sub/empty'), { recursive: true });
  writeFileSync(join(src, 'hello.txt'), 'hello from e2e\n');
  writeFileSync(join(src, 'sub/big.bin'), Buffer.alloc(3_000_000, 7));
  await s.exec(
    `return window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'tauri://drag-drop', payload: { paths: [${JSON.stringify(src)}], position: { x: 10, y: 10 } } })`,
  );
  await s.waitFor(() => s.xpath(`//aside[@aria-label="Transfers"]//div[contains(., "${dropName}")]`), 'transfer item');
  await s.waitFor(
    () =>
      s.xpath(
        '//aside[@aria-label="Transfers"]//div[contains(@class,"tmeta")][starts-with(normalize-space(.), "Done")]',
      ),
    'transfer done',
  );
  await shot('07-uploaded');
  await s.waitFor(() => s.xpath(`//div[@role="row"][contains(., "${dropName}")]`), 'dropped dir in listing');

  log('upload the same folder again -> conflict dialog -> Skip (apply to all)');
  await s.exec(
    `return window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'tauri://drag-drop', payload: { paths: [${JSON.stringify(src)}], position: { x: 10, y: 10 } } })`,
  );
  await s.waitText('h2', 'File already exists');
  await shot('07b-conflict');
  await s.click(await s.xpath('//div[@role="dialog"]//label[contains(., "Apply to the rest")]//input'));
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Skip"]'));
  await s.waitFor(
    () => s.xpath('//aside[@aria-label="Transfers"]//div[contains(@class,"tmeta")][contains(., "skipped")]'),
    'skipped summary',
  );

  log('context menu, chmod dialog');
  const dm = await s.xpath('//div[@role="row"][contains(., "e2e-42.marker")]');
  await s.exec('arguments[0].scrollIntoView({ block: "center" })', [{ 'element-6066-11e4-a52e-4f735466cecf': dm }]);
  await s.call('POST', '/actions', {
    actions: [
      {
        type: 'pointer',
        id: 'm2',
        parameters: { pointerType: 'mouse' },
        actions: [
          { type: 'pointerMove', duration: 0, origin: { 'element-6066-11e4-a52e-4f735466cecf': dm }, x: 0, y: 0 },
          { type: 'pointerDown', button: 2 },
          { type: 'pointerUp', button: 2 },
        ],
      },
    ],
  });
  await s.waitCss('div[role=menu]');
  await shot('08-context-menu');
  await s.click(await s.xpath('//div[@role="menu"]//button[contains(., "Permissions")]'));
  await s.waitText('h2', 'Permissions');
  await shot('09-chmod');
  const oct = await s.css('div[role=dialog] input[inputmode=numeric]');
  await s.clear(oct);
  await s.type(oct, '600');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Apply"]'));
  await s.waitFor(async () => {
    const t = await s.text(await s.xpath('//div[@role="row"][contains(., "e2e-42.marker")]'));
    return t.includes('rw-------');
  }, 'mode 600 shown');

  log('theme toggle -> light');
  for (let i = 0; i < 3; i++) {
    const t = await s.exec('return document.documentElement.dataset.theme');
    if (t === 'light') break;
    await s.click(await s.css('button[aria-label^="Change theme"]'));
  }
  await shot('10-light');

  log('terminal zoom: Ctrl+= / Ctrl+- / Ctrl+0');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  const hud = () => s.exec('return document.querySelector("[aria-live=polite][role=status]")?.textContent ?? ""');
  await s.chord(['Control', '=']);
  await s.waitFor(async () => (await hud()).includes('16px'), 'zoom in to 16px');
  await shot('10b-zoomed-in');
  await s.chord(['Control', '-']);
  await s.waitFor(async () => (await hud()).includes('15px'), 'zoom out to 15px');
  await s.chord(['Control', '-']);
  await s.waitFor(async () => (await hud()).includes('14px'), 'zoom out to 14px');
  await s.chord(['Control', '0']);
  await s.waitFor(async () => (await hud()).includes('15px'), 'reset to 15px');

  log('keyword highlighting: plain server output gets coloured, and can be switched off');
  const colored = async (name) => {
    await shot(name);
    // Count red-ish pixels (the default scheme's red in light or dark) inside the terminal area.
    const py = `from PIL import Image; im=Image.open(${JSON.stringify(join(out, name + '.png'))}).convert('RGB'); w,h=im.size
n=0
for y in range(60,int(h*0.5)):
    for x in range(310,w-20):
        r,g,b=im.getpixel((x,y))
        if r>170 and g<130 and b<130 and r-g>70: n+=1
print(n)`;
    return Number(execFileSync('python3', ['-c', py], { encoding: 'utf8' }));
  };
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.keys("clear; printf 'ERROR: build failed on 10.0.0.5\\nwarning: deprecated api\\nall tests passed OK\\n'\n");
  await new Promise((r) => setTimeout(r, 1200));
  const withHl = await colored('10c-highlight-on');
  if (withHl < 150) throw new Error('highlighting did not colour the plain text (red pixels: ' + withHl + ')');
  await s.chord(['Control', ',']);
  await s.waitText('h2', 'Settings');
  await s.exec(
    "[...document.querySelectorAll('div[role=dialog] label')].find((l) => l.textContent.includes('Colour prompts and keywords')).querySelector('input').click()",
  );
  await s.exec(
    "[...document.querySelectorAll('div[role=dialog] button')].find((b) => b.textContent.trim() === 'Done').click()",
  );
  await new Promise((r) => setTimeout(r, 900));
  const withoutHl = await colored('10d-highlight-off');
  if (withoutHl > withHl / 5)
    throw new Error('turning highlighting off did not remove the colours (' + withoutHl + ' vs ' + withHl + ')');
  await s.chord(['Control', ',']);
  await s.waitText('h2', 'Settings');
  await s.exec(
    "[...document.querySelectorAll('div[role=dialog] label')].find((l) => l.textContent.includes('Colour prompts and keywords')).querySelector('input').click()",
  );
  await s.exec(
    "[...document.querySelectorAll('div[role=dialog] button')].find((b) => b.textContent.trim() === 'Done').click()",
  );
  console.log(`   red pixels: on=${withHl} off=${withoutHl}`);

  log('create a group (regression: dialog handler read stale state)');
  await s.exec('document.activeElement && document.activeElement.blur()');
  await s.chord(['Alt', '0']);
  await s.click(await s.waitText('button', 'New group'));
  await s.type(await s.css('div[role=dialog] input'), 'lab servers');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Save"]'));
  await s.waitFor(() => s.xpath('//div[@role="button"][contains(., "lab servers")]'), 'new group card');
  if (await s.exec("return !!document.querySelector('[role=alert]')"))
    throw new Error('an error was shown after creating a group');

  log('OS detection: the connected host gets its distribution icon');
  await s.waitFor(
    () => s.exec(`return !!document.querySelector('[role=button] use[href="#os-alpine"]')`),
    'alpine icon on the host card (detected from /etc/os-release)',
  );
  await shot('10g-hosts-with-os-icon');
  // Hover tools must not change the card's size (they used to re-wrap the text and flicker).
  const cardRect = async () =>
    s.exec(
      `const r = [...document.querySelectorAll('[role=button]')].find((e) => e.textContent.includes('Test box')).getBoundingClientRect(); return [r.width, r.height]`,
    );
  const before = await cardRect();
  await s.call('POST', '/actions', {
    actions: [
      {
        type: 'pointer',
        id: 'hv',
        parameters: { pointerType: 'mouse' },
        actions: [
          {
            type: 'pointerMove',
            duration: 50,
            origin: {
              'element-6066-11e4-a52e-4f735466cecf': await s.xpath('//div[@role="button"][contains(., "Test box")]'),
            },
            x: 0,
            y: 0,
          },
        ],
      },
    ],
  });
  await new Promise((r) => setTimeout(r, 300));
  const hovered = await s.exec(
    `return [...document.querySelectorAll('[role=button]')].some((e) => e.matches(':hover') && e.textContent.includes('Test box'))`,
  );
  const after = await cardRect();
  if (hovered && JSON.stringify(before) !== JSON.stringify(after))
    throw new Error(`card size changed on hover: ${before} -> ${after}`);
  await shot('10h-card-hovered');

  log('drag a host onto a group card, then back out through the breadcrumb');
  // WebKitWebDriver's synthesized mouse presses are unreliable (they are sometimes dropped), so the drag is
  // driven with the same pointer events the browser would send; hit-testing still uses the real layout.
  const drag = async (from, to) =>
    s.exec(
      `const [a, b] = arguments;
       const mid = (el) => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
       const [x0, y0] = mid(a), [x1, y1] = mid(b);
       const o = (x, y) => ({ bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, pointerId: 7 });
       a.dispatchEvent(new PointerEvent('pointerdown', o(x0, y0)));
       window.dispatchEvent(new PointerEvent('pointermove', o(x0 + 20, y0 + 10)));
       window.dispatchEvent(new PointerEvent('pointermove', o(x1, y1)));
       window.dispatchEvent(new PointerEvent('pointerup', o(x1, y1)));`,
      [{ 'element-6066-11e4-a52e-4f735466cecf': from }, { 'element-6066-11e4-a52e-4f735466cecf': to }],
    );
  const card = (name) => s.xpath(`//div[@role="button"][contains(., "${name}")]`);
  // WebKitWebDriver occasionally drops a synthesized press, so a drag gets up to three attempts.
  const dragUntil = async (from, to, done, what, prepare = async () => {}) => {
    for (let attempt = 1; attempt <= 3; attempt++) {
      await prepare();
      await drag(await from(), await to());
      try {
        await s.waitFor(done, what, attempt < 3 ? 2500 : 15000);
        return;
      } catch (e) {
        if (attempt === 3) throw e;
      }
    }
  };
  await dragUntil(
    () => card('Test box'),
    () => card('lab servers'),
    async () => (await s.text(await card('lab servers'))).includes('1 host'),
    'group card shows 1 host after the drop',
    async () => s.click(await s.xpath('//nav//button[contains(., "All hosts")]')),
  );
  if ((await s.findAll('xpath', '//div[@role="button"][contains(., "Test box")]')).length)
    throw new Error('the host is still listed at the top level after being dropped into the group');
  await s.click(await card('lab servers'));
  await s.waitFor(() => card('Test box'), 'host is inside the group');
  await dragUntil(
    () => card('Test box'),
    () => s.xpath('//nav//button[contains(., "All hosts")]'),
    async () => !(await s.findAll('xpath', '//div[@role="button"][contains(., "Test box")]')).length,
    'host left the group view',
    async () => {
      if (!(await s.findAll('xpath', '//nav//button[contains(., "lab servers")]')).length)
        await s.click(await card('lab servers'));
    },
  );
  await s.click(await s.xpath('//nav//button[contains(., "All hosts")]'));
  await s.waitFor(() => card('Test box'), 'host is back at the top level');

  log('tab switching: Alt+1..9 (focus in the terminal, so the shell must not receive the keys)');
  const openViaPalette = async () => {
    await s.exec('document.activeElement && document.activeElement.blur()');
    await s.chord(['Control', 'Shift', 'P']);
    await s.waitCss('div[aria-label="Command palette"]');
    await s.waitFor(
      () => s.exec('return document.activeElement?.getAttribute("aria-label") === "Command"'),
      'palette input focused',
    );
    await s.type(await s.css('div[aria-label="Command palette"] input'), 'Connect Test box');
    // Pick the filtered result directly: a synthesized Enter is occasionally lost by WebKitWebDriver.
    await s.waitFor(
      () =>
        s.exec(
          `const o = document.querySelector('[role=option]'); if (o?.textContent.includes('Test box')) { o.click(); return true; } return false`,
        ),
      'palette result',
    );
    await s.waitText('h2', 'Password required');
    await s.type(await s.css('div[role=dialog] input[type=password]'), 'skiff');
    await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Connect"]'));
    await s.waitFor(() => s.css('.xterm-helper-textarea'), 'xterm');
  };
  const tabCount = () => s.exec("return document.querySelectorAll('[role=tab]:not([data-home])').length");
  const activeTab = () =>
    s.exec(
      "return [...document.querySelectorAll('[role=tab]:not([data-home])')].findIndex((t) => t.getAttribute('aria-selected') === 'true')",
    );
  await openViaPalette();
  await openViaPalette();
  await s.waitFor(async () => (await tabCount()) === 3, 'three tabs');
  await new Promise((r) => setTimeout(r, 2500)); // shell prompt
  const expectActive = async (want, what) => {
    await s.waitFor(async () => (await activeTab()) === want, `${what} -> tab ${want + 1}`);
  };
  await expectActive(2, 'new tab is active');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '1']);
  await expectActive(0, 'Alt+1');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '2']);
  await expectActive(1, 'Alt+2');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '3']);
  await expectActive(2, 'Alt+3');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '1']);
  await expectActive(0, 'Alt+1 again');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '7']);
  await expectActive(2, 'Alt+7 (past the last tab) goes to the last tab');
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '1']);
  await s.exec('document.querySelector(".xterm-helper-textarea").focus()');
  await s.chord(['Alt', '9']);
  await expectActive(2, 'Alt+9 goes to the last tab');
  // Nothing may have reached any shell: ESC+digit would show up as a stray "1"/"2"/"3" on the prompt line.
  const stray = await s.exec(
    "return [...document.querySelectorAll('.xterm-rows')].map((r) => r.textContent).join('|').match(/[$#] ?[0-9]/) !== null",
  );
  if (stray) throw new Error('Alt+digit reached the shell');
  await shot('10e-tab-switching');
  for (let i = 0; i < 2; i++) {
    await s.chord(['Control', 'Shift', 'W']);
    await s.waitFor(async () => (await tabCount()) === 2 - i, 'tab closed');
  }
  await s.waitFor(async () => (await activeTab()) === 0, 'back on the first tab');

  log('command palette -> settings');
  await s.exec('document.activeElement && document.activeElement.blur()');
  await s.chord(['Control', 'Shift', 'P']);
  await s.waitCss('div[aria-label="Command palette"]');
  await s.type(await s.css('div[aria-label="Command palette"] input'), 'open sett');
  await shot('11-palette');
  await s.chord(['Enter']);
  await s.waitText('h2', 'Settings');

  log('pick Dracula, font size 18 (live, persisted)');
  const dracula = await s.xpath('//div[@role="dialog"]//button[@role="radio"][contains(., "Dracula")]');
  await s.exec('arguments[0].scrollIntoView({ block: "center" })', [
    { 'element-6066-11e4-a52e-4f735466cecf': dracula },
  ]);
  await s.click(dracula);
  const size = await s.css('div[role=dialog] input[type=number][min="8"]');
  await s.exec('arguments[0].scrollIntoView({ block: "center" })', [{ 'element-6066-11e4-a52e-4f735466cecf': size }]);
  await s.clear(size);
  await s.type(size, '18'); // typing "1" then "8" must not be rewritten mid-way
  if ((await s.exec('return document.querySelector("div[role=dialog] input[type=number][min=\'8\']").value')) !== '18')
    throw new Error('font size field rewrote the typed value');
  await shot('12-settings-dracula');
  await s.click(await s.xpath('//div[@role="dialog"]//button[normalize-space(.)="Done"]'));
  await new Promise((r) => setTimeout(r, 700)); // debounce save

  log('interface size: larger via settings (webview zoom)');
  await s.chord(['Control', ',']);
  await s.waitText('h2', 'Settings');
  const w0 = await s.exec('return window.innerWidth');
  for (let i = 0; i < 2; i++) {
    // JS click: WebKitWebDriver's pointer coordinates are unreliable once page zoom changes.
    await s.exec('document.querySelector(\'button[aria-label="Larger interface"]\').click()');
    await new Promise((r) => setTimeout(r, 400)); // let the zoom apply before the next click
  }
  await s.waitFor(
    async () => (await s.exec('return window.innerWidth')) < w0 * 0.9,
    'viewport shrinks with zoom',
    3000,
  );
  await shot('12b-interface-120');
  await s.exec(
    "[...document.querySelectorAll('div[role=dialog] button')].find((b) => b.textContent.trim() === 'Reset').click()",
  );
  await s.waitFor(async () => (await s.exec('return window.innerWidth')) === w0, 'zoom reset');
  await s.exec(
    "[...document.querySelectorAll('div[role=dialog] button')].find((b) => b.textContent.trim() === 'Done').click()",
  );

  log('error state: connection refused');
  await s.chord(['Control', 'Shift', 'T']);
  const f2 = await s.waitFor(async () => {
    const a = await s.findAll('css selector', 'form input.input');
    return a.length >= 4 && a;
  }, 'form inputs');
  await s.type(f2[0], 'refused');
  await s.type(f2[1], '127.0.0.1');
  await s.clear(f2[2]);
  await s.type(f2[2], '1');
  await s.type(f2[3], 'nobody');
  await s.exec(
    "const sel=[...document.querySelectorAll('form select')][0]; sel.value='agent'; sel.dispatchEvent(new Event('change',{bubbles:true}));",
  );
  await s.click(await s.xpath('//form//button[normalize-space(.)="Add host"]'));
  await s.exec('document.activeElement && document.activeElement.blur()');
  await s.chord(['Alt', '0']);
  await s.click(await s.xpath('//nav//button[contains(., "All hosts")]'));
  const refused = await s.waitFor(() => s.xpath('//div[@role="button"][contains(., "refused")]'), 'refused host');
  await s.call('POST', '/actions', {
    actions: [
      {
        type: 'pointer',
        id: 'm3',
        parameters: { pointerType: 'mouse' },
        actions: [
          { type: 'pointerMove', duration: 0, origin: { 'element-6066-11e4-a52e-4f735466cecf': refused }, x: 0, y: 0 },
          { type: 'pointerDown', button: 0 },
          { type: 'pointerUp', button: 0 },
          { type: 'pointerDown', button: 0 },
          { type: 'pointerUp', button: 0 },
        ],
      },
    ],
  });
  await s.waitText('h2', 'Connection refused');
  await shot('13-error-refused');

  log('restart the app: settings persist');
  await s.quit();
  s = await Session.create(join(root, 'target/release/skiff'));
  await s.waitCss('input[aria-label="Search hosts or quick connect"]');
  if ((await s.exec('return document.documentElement.dataset.theme')) !== 'light')
    throw new Error('theme did not persist');
  await s.click(await s.css('button[aria-label="Settings"]'));
  await s.waitText('h2', 'Settings');
  await s.waitFor(
    () => s.xpath('//div[@role="dialog"]//button[@role="radio"][contains(., "Dracula")][@aria-checked="true"]'),
    'Dracula still selected',
  );
  const v = await s.exec('return document.querySelector("div[role=dialog] input[type=number][min=\'8\']").value');
  if (v !== '18') throw new Error('font size did not persist: ' + v);
  await shot('14-settings-after-restart');

  console.log('\nE2E PASSED');
} catch (e) {
  console.error(`\nE2E FAILED at "${step}":`, e.message);
  try {
    await shot('failure');
  } catch {
    /* best effort */
  }
  process.exitCode = 1;
} finally {
  if (savedClipboard !== null) execFileSync('wl-copy', [savedClipboard], { stdio: 'ignore' });
  await s?.quit();
  driver.kill();
}
