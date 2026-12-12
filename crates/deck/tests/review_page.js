// Run with node --test crates/deck/tests/review_page.js. Use the page's event
// handlers with simulated delays. No browser, service, model or terminal is started.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const source = name => fs.readFileSync(path.join(__dirname, '../../../web', name), 'utf8');
const app = source('app.js'), kept = source('kept.js');
function between(src, start, end) {
  const i = src.indexOf(start), j = src.indexOf(end, i + start.length);
  assert.ok(i >= 0 && j > i, 'missing page source for ' + start);
  return src.slice(i, j);
}
const fn = (src, start) => between(src, start, '\n}') + '\n}';
const line = (src, start) => between(src, start, '\n');

function page() {
  const nodes = {
    '#view': {}, '#kpFoot': {}, '#sess': { scrollHeight: 100, scrollTop: 40, clientHeight: 60 },
    '#rText': { value: 'message for A', focus() {} }, '#convo': {},
  };
  const view = vm.createContext({
    nodes, $: sel => nodes[sel], sig: {}, LANG: 'en', tt: (cn, en) => en, esc: s => s,
    KV: { sentN: 0, sent: {}, full: {} }, S: { sessions: [], launch: { codex: 'codex' } },
    route: { name: 'session', kept: 'A', tab: 'chat' }, document: { querySelectorAll: () => [] },
    kChatHtml: k => 'history ' + k.id, picsCount: () => 0, sayHow: () => 'type', mark: () => '',
    KSENT: { sending: ['', 'sending'], type: ['', 'typed'] }, FULL: { codex: 'Codex' }, KI: {},
    md: s => s, toast() {}, load() {}, render() {}, kGoLabel() {}, kInfoW() {},
    micBtn: () => '', I: { arrow: '' },
  });
  vm.runInContext([
    line(app, 'function draw('), 'KV.pages = new Map()', fn(kept, 'function kPage('),
    line(kept, 'const kLive ='), between(kept, 'const kNorm =', 'async function kDrawChat('),
    fn(kept, 'async function kSay('), fn(kept, 'function kBuildKept('), fn(kept, 'function kDrawFoot('),
  ].join('\n'), view);
  return view;
}

test('a late send failure in A cannot replace B’s conversation or draft', async () => {
  const v = page();
  let finish;
  v.api = () => new Promise(resolve => { finish = resolve; });
  v.kPage('A').items = [{ text: 'old', who: 'assistant' }];
  const request = v.kSay({ id: 'A' }, { id: 'sa', state: 'idle' }, 'message for A', false);
  v.route.kept = 'B';
  v.nodes['#rText'] = { value: '' };
  v.nodes['#convo'] = { innerHTML: 'history B' };
  finish({ ok: false, msg: 'offline' });
  await request;
  assert.deepEqual([v.nodes['#rText'].value, v.nodes['#convo'].innerHTML], ['', 'history B']);
  assert.equal(v.kPage('A').draft, 'message for A');
});

test('the handover of a stopped session stays with it', async () => {
  const v = page();
  v.api = async (_op, { id }) => ({ ok: true, note: 'handover of ' + id, file: 'record of ' + id });
  vm.runInContext([
    'async function click(target) {',
    'const q = sel => sel === target ? { dataset: { khandkind: "codex" } } : null;',
    'let el; const cur = () => ({id: route.kept, kind: "claude"});',
    between(kept, "if (q('[data-khand]'))", "if (q('[data-khandgo]'))"),
    '}',
  ].join('\n'), v);
  v.kBuildKept();
  await v.click('[data-khand]');
  await v.click('[data-khandkind]');
  v.kDrawFoot({ id: 'A', kind: 'claude' }, null, 'chat');
  assert.match(v.nodes['#kpFoot'].innerHTML, /handover of A/);
  v.route.kept = 'B';
  v.kBuildKept();
  v.kDrawFoot({ id: 'B', kind: 'claude' }, null, 'chat');
  assert.equal(v.nodes['#kpFoot'].innerHTML.includes('handover of A'), false);
});

test('the queue form sends the entire tmux group name', async () => {
  let submit, sent;
  const fields = {
    '#qNew': { addEventListener: (_event, fn) => { submit = fn; } },
    '#qText': { value: 'task' }, '#qTo': { value: 'g:tmux:work' },
  };
  vm.runInNewContext(between(app, "$('#qNew').addEventListener", "\n    });") + '\n    });', {
    $: sel => fields[sel], qMode: 'auto',
    post: (_op, body) => { sent = body; return { ok: true }; },
  });
  await submit({ preventDefault() {} });
  assert.equal(sent.group, 'tmux:work');
});

test('an older state response cannot roll the page back', async () => {
  const pending = [];
  const v = vm.createContext({
    AbortController, setTimeout, clearTimeout, S: { version: '0.50.0' }, loaded: '', lastOk: 0, conn() {}, render() {},
    fetch: () => new Promise(resolve => pending.push(resolve)),
  });
  vm.runInContext(between(app, 'let stateMark =', 'function conn()'), v);
  const response = turn => ({
    status: 200, headers: { get: () => String(turn) }, json: async () => ({ version: '0.50.0', turn }),
  });
  const old = v.load(), current = v.load();
  if (pending.length === 1) {
    pending[0](response(1));
    await old;
    assert.equal(pending.length, 2);
    pending[1](response(2));
    await current;
    assert.equal(v.S.turn, 2);
    assert.equal(vm.runInContext('stateMark', v), '2');
    return;
  }
  pending[1](response(2));
  await current;
  assert.equal(v.S.turn, 2);
  pending[0](response(1));
  await old;
  assert.equal(v.S.turn, 2);
});

test('earlier pages survive a tail update, but not a cursor reset', () => {
  const v = vm.createContext({});
  vm.runInContext(fn(kept, 'function kMergeHistory('), v);
  const row = n => ({ seg: 2, n, text: 'line ' + n, who: 'user' });
  const page = start => Array.from({length: 200}, (_, i) => row(start + i));
  const pg = { n: 200 };
  v.kMergeHistory(pg, { items: page(201), more: true, sig: '1' }, false);
  v.kMergeHistory(pg, { items: page(1), more: false }, true);
  v.kMergeHistory(pg, { items: page(202), more: true, sig: '2' }, false);
  assert.deepEqual(pg.items.map(x => x.n), Array.from({length: 401}, (_, i) => i + 1));
  assert.equal(pg.more, false);
  v.kMergeHistory(pg, { items: page(500), more: true, reset: true }, true);
  assert.equal(pg.items[0].n, 500);
  assert.equal(pg.items.length, 200);
  assert.equal(pg.more, true);
});

test('an empty tail clears an earlier request queued while the refresh was running', async () => {
  const v = page();
  v.sig.kcFor = 'A';
  v.KV.chatAt = 0;
  vm.runInContext(fn(kept, 'async function kDrawChat('), v);
  const pg = v.kPage('A');
  pg.items = [{ seg: 1, n: 40, text: 'old', who: 'assistant' }];
  pg.more = true;
  let finish, calls = 0;
  v.fetch = () => {
    assert.equal(++calls, 1);
    return new Promise(resolve => { finish = resolve; });
  };
  const refresh = v.kDrawChat({ id: 'A' }, null);
  pg.moreBusy = true;
  finish({ json: async () => ({ items: [], more: false, sig: 'new' }) });
  await refresh;
  assert.equal(pg.moreBusy, false);
  assert.equal(calls, 1);
});

test('a stalled poll times out and releases a queued refresh', async () => {
  let expire, calls = 0;
  const v = vm.createContext({
    AbortController, setTimeout(fn) { expire = fn; }, clearTimeout() {},
    S: { version: '0.50.1' }, loaded: '', lastOk: 0, conn() {}, render() {},
    fetch: (_url, opts) => ++calls === 1
      ? new Promise((_ok, reject) => opts.signal.addEventListener('abort', () => reject(new Error('expired'))))
      : Promise.resolve({ status: 200, headers: { get: () => 'ok' }, json: async () => ({version: '0.50.1', turn: 2}) }),
  });
  vm.runInContext(between(app, 'let stateMark =', 'function conn()'), v);
  const a = v.load(), b = v.load();
  assert.equal(calls, 1);
  expire();
  await Promise.all([a, b]);
  assert.equal(v.S.turn, 2);
  assert.equal(calls, 2);
});
