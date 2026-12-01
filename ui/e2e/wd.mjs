// Minimal W3C WebDriver client (talks to tauri-driver) — no dependencies.
const BASE = 'http://127.0.0.1:4444';

export class Session {
  constructor(id) {
    this.id = id;
  }

  static async create(application, env = {}) {
    const r = await fetch(`${BASE}/session`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ capabilities: { alwaysMatch: { 'tauri:options': { application, env } } } }),
    });
    const j = await r.json();
    if (!j.value?.sessionId) throw new Error('session create failed: ' + JSON.stringify(j));
    return new Session(j.value.sessionId);
  }

  async call(method, path, body) {
    const r = await fetch(`${BASE}/session/${this.id}${path}`, {
      method,
      headers: { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const j = await r.json();
    if (j.value?.error) throw new Error(`${j.value.error}: ${j.value.message}`);
    return j.value;
  }

  async find(using, value) {
    const el = await this.call('POST', '/element', { using, value });
    return Object.values(el)[0];
  }
  async findAll(using, value) {
    return (await this.call('POST', '/elements', { using, value })).map((e) => Object.values(e)[0]);
  }
  css = (s) => this.find('css selector', s);
  xpath = (s) => this.find('xpath', s);

  /** Poll until `fn` returns a truthy value. */
  async waitFor(fn, what, ms = 15000) {
    const end = Date.now() + ms;
    let last;
    while (Date.now() < end) {
      try {
        const v = await fn();
        if (v) return v;
      } catch (e) {
        last = e;
      }
      await new Promise((r) => setTimeout(r, 150));
    }
    throw new Error(`timeout waiting for ${what}${last ? ' (' + last.message + ')' : ''}`);
  }
  waitCss = (s, ms) => this.waitFor(() => this.css(s), s, ms);
  waitText = (tag, text, ms) =>
    this.waitFor(
      () => this.xpath(`//${tag}[contains(normalize-space(.), ${JSON.stringify(text)})]`),
      `${tag} "${text}"`,
      ms,
    );

  click = (el) => this.call('POST', `/element/${el}/click`, {});
  async type(el, text) {
    await this.call('POST', `/element/${el}/value`, { text });
  }
  async clear(el) {
    await this.call('POST', `/element/${el}/clear`, {});
  }
  exec = (script, args = []) => this.call('POST', '/execute/sync', { script, args });
  async execAsync(script, args = []) {
    return this.call('POST', '/execute/async', { script, args });
  }
  async screenshot(file) {
    const { writeFileSync } = await import('node:fs');
    writeFileSync(file, Buffer.from(await this.call('GET', '/screenshot'), 'base64'));
  }
  async text(el) {
    return this.call('GET', `/element/${el}/text`);
  }
  async quit() {
    await fetch(`${BASE}/session/${this.id}`, { method: 'DELETE' }).catch(() => {});
  }
  /** Press a chord such as ['Control','Shift','p'] on the focused element/page. */
  async chord(names) {
    const map = { Control: '\uE009', Shift: '\uE008', Alt: '\uE00A', Enter: '\uE007', Escape: '\uE00C' };
    const keys = names.map((n) => map[n] ?? n);
    const actions = [
      ...keys.map((k) => ({ type: 'keyDown', value: k })),
      ...[...keys].reverse().map((k) => ({ type: 'keyUp', value: k })),
    ];
    await this.call('POST', '/actions', { actions: [{ type: 'key', id: 'chord', actions }] });
  }
  async keys(text) {
    // Send keys to the focused element via the actions API.
    const actions = [...text].flatMap((c) => [
      { type: 'keyDown', value: c },
      { type: 'keyUp', value: c },
    ]);
    await this.call('POST', '/actions', { actions: [{ type: 'key', id: 'kbd', actions }] });
  }
}
