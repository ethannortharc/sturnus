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
    micBtn: () => '', I: { arrow: '' }, replyBox: s => 'reply box of ' + s.id, drawSay() {},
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

// (the clicks of a session's page that start another agent beside it or in it, put the session on a project, and
// fold a project's sessions in the list: the page's own handlers, the deck a stand-in that writes down what it is asked)
function clicks(v) {
  const calls = [], toasts = [], timers = [], rows = [];
  v.FULL = { claude: 'Claude Code', codex: 'Codex' };
  v.S.launch = { claude: 'claude', codex: 'codex' };
  v.S.kept = rows;
  v.location = { hash: '' };
  v.setTimeout = f => { timers.push(f); return 0; };
  v.nodes['#toasts'] = { appendChild: el => toasts.push(el) };
  v.document.createElement = () => {
    const el = { style: {}, remove() { el.gone = true; } };
    el.querySelector = () => ({ addEventListener: (_what, fn) => { el.undo = fn; } });
    return el;
  };
  v.api = async (what, body) => {
    calls.push([what, JSON.parse(JSON.stringify(body))]);
    return what === 'new' ? { ok: true, kept: 'N' } : what === 'handover' ? { ok: true, note: 'note of ' + body.id, file: 'f' } : { ok: true };
  };
  vm.runInContext([
    line(kept, 'const kOf ='), line(kept, 'const kHref ='), line(kept, 'const kDo ='),
    fn(kept, 'function kProjects('), fn(kept, 'function kUndo('), fn(kept, 'async function kPlace('),
    'async function click(hit) {',
    'const q = sel => hit[sel] || null;',
    'let el; const cur = () => kOf((el && el.dataset.kid) || route.kept);',
    between(kept, "if (KV.place && !q('.kplace-menu, [data-kplace]'))", "if (KV.acct && !q('.acct-card, [data-kacct]'))"),
    between(kept, "if (q('[data-khand]'))", "if ((el = q('[data-krecover]')))"),
    '}',
  ].join('\n'), v);
  return { calls, toasts, timers, kept: rows };
}
const settle = () => new Promise(resolve => setImmediate(resolve));

test('another agent beside a session that is alive: a new session goes on from it, never this one resumed', async () => {
  const v = page(), { calls, kept } = clicks(v);
  kept.push({ id: 'A', kind: 'claude', live: 'sa' });
  v.S.sessions = [{ id: 'sa', state: 'idle' }];
  v.kBuildKept();
  await v.click({ '[data-khand]': {} });
  assert.equal(v.kPage('A').hand.beside, true);
  v.kDrawFoot(kept[0], v.S.sessions[0], 'chat');
  const foot = v.nodes['#kpFoot'].innerHTML;
  assert.match(foot, /data-khandkind="claude"/);  // (the same kind too: a conversation begun again with its state)
  assert.doesNotMatch(foot, /data-khandway/);  // (one that runs is left as it is: only beside it)
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'claude' } } });
  assert.deepEqual(calls, [['handover', { id: 'A', kind: 'claude', beside: true }]]);
  assert.equal(v.kPage('A').hand.note, 'note of A');
  v.nodes['#kNote'] = { dataset: { owner: 'A' }, value: '  go on with the list  ' };
  await v.click({ '[data-khandgo]': {} });
  assert.deepEqual(calls.slice(1), [['new', { kind: 'claude', after: 'A', prompt: 'go on with the list' }]]);
  assert.equal(v.location.hash, '#/k/N');
  assert.equal(v.kPage('A').hand, null);
});

test('a stopped session: another agent takes it on in it, or, chosen, in a new session beside it', async () => {
  const v = page(), { calls, kept } = clicks(v);
  kept.push({ id: 'B', kind: 'claude' });
  v.route.kept = 'B';
  v.kBuildKept();
  await v.click({ '[data-khand]': {} });
  assert.equal(v.kPage('B').hand.beside, false);
  v.kDrawFoot(kept[0], null, 'chat');
  assert.match(v.nodes['#kpFoot'].innerHTML, /data-khandway="same" aria-pressed="true"/);
  assert.doesNotMatch(v.nodes['#kpFoot'].innerHTML, /data-khandkind="claude"/);
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  v.nodes['#kNote'] = { dataset: { owner: 'B' }, value: 'the note' };
  await v.click({ '[data-khandgo]': {} });
  assert.deepEqual(calls, [['handover', { id: 'B', kind: 'codex', beside: false }], ['resume', { id: 'B', kind: 'codex', text: 'the note' }]]);
  assert.equal(v.location.hash, '');
  // (the other way: the agent and its note are cleared, the note is written again for a session beside it)
  calls.length = 0;
  await v.click({ '[data-khand]': {} });
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  assert.equal(v.kPage('B').hand.kind, 'codex');
  await v.click({ '[data-khandway]': { dataset: { khandway: 'beside' } } });
  assert.deepEqual([v.kPage('B').hand.kind, v.kPage('B').hand.note, v.kPage('B').hand.beside], ['', '', true]);
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  v.nodes['#kNote'] = { dataset: { owner: 'B' }, value: 'the note, beside' };
  await v.click({ '[data-khandgo]': {} });
  assert.deepEqual(calls, [['handover', { id: 'B', kind: 'codex', beside: false }], ['handover', { id: 'B', kind: 'codex', beside: true }],
    ['new', { kind: 'codex', after: 'B', prompt: 'the note, beside' }]]);
  assert.equal(v.location.hash, '#/k/N');
});

test('a stopped session that comes alive under the panel: the agent and the note are asked anew, not while its own asking is under way', async () => {
  const v = page(), { calls, kept } = clicks(v);
  kept.push({ id: 'C', kind: 'claude' });
  v.route.kept = 'C';
  v.kBuildKept();
  await v.click({ '[data-khand]': {} });
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  const hand = () => [v.kPage('C').hand.kind, v.kPage('C').hand.note, v.kPage('C').hand.beside];
  assert.deepEqual(hand(), ['codex', 'note of C', false]);
  // (taken on by this very panel: the session comes alive while that is under way, and the panel is left as it is)
  const live = { id: 'sc', state: 'idle' };
  v.kPage('C').hand.busy = true;
  v.kDrawFoot(kept[0], live, 'chat');
  assert.deepEqual(hand(), ['codex', 'note of C', false]);
  // (opened from elsewhere meanwhile: it can only go on beside it now. What the person has in the panel stays, and
  // the panel says so; the agent picked again, the note is written for a session beside)
  v.kPage('C').hand.busy = false;
  v.kPage('C').hand.note = 'note of C, changed by the person';
  v.kDrawFoot(kept[0], live, 'chat');
  assert.deepEqual(hand(), ['codex', 'note of C, changed by the person', true]);
  const foot = v.nodes['#kpFoot'].innerHTML;
  assert.match(foot, /class="khand-late"/);
  assert.match(foot, /note of C, changed by the person/);
  assert.doesNotMatch(foot, /data-khandway/);
  v.S.sessions = [live]; kept[0].live = 'sc';
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  assert.deepEqual(calls.at(-1), ['handover', { id: 'C', kind: 'codex', beside: true }]);
  v.kDrawFoot(kept[0], live, 'chat');
  assert.doesNotMatch(v.nodes['#kpFoot'].innerHTML, /class="khand-late"/);
  // (one in which nothing was picked yet: the panel goes, as it always did when its session came alive)
  kept.push({ id: 'D', kind: 'claude' });
  v.route.kept = 'D';
  await v.click({ '[data-khand]': {} });
  v.kDrawFoot(kept[1], { id: 'sd', state: 'idle' }, 'chat');
  assert.equal(v.kPage('D').hand, null);
  assert.match(v.nodes['#kpFoot'].innerHTML, /reply box of sd/);  // (the words go to the session again)
  // (started through the deck, from another tab or the phone: it is first seen starting. The same: what the person
  // has in the panel stays, and the panel is shown in place of the starting session's line)
  kept.push({ id: 'E', kind: 'claude' });
  v.route.kept = 'E';
  await v.click({ '[data-khand]': {} });
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  v.kPage('E').hand.note = 'note of E, changed by the person';
  const coming = { id: 'se', state: 'idle', starting: true };
  v.kDrawFoot(kept[2], coming, 'chat');
  assert.deepEqual([v.kPage('E').hand.kind, v.kPage('E').hand.note, v.kPage('E').hand.beside, v.kPage('E').hand.late], ['codex', 'note of E, changed by the person', true, true]);
  assert.match(v.nodes['#kpFoot'].innerHTML, /class="khand-late"/);
  v.kDrawFoot(kept[2], { id: 'se', state: 'idle' }, 'chat');
  assert.match(v.nodes['#kpFoot'].innerHTML, /note of E, changed by the person/);
  // (started by this very panel: seen starting while that is under way, the panel goes with it)
  kept.push({ id: 'F', kind: 'claude' });
  v.route.kept = 'F';
  await v.click({ '[data-khand]': {} });
  await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
  v.kPage('F').hand.busy = true;
  v.kDrawFoot(kept[3], { id: 'sf', state: 'idle', starting: true }, 'chat');
  assert.equal(v.kPage('F').hand, null);
});

test('a session put on a project by the person, and taken back with the undo', async () => {
  const v = page(), { calls, toasts, kept } = clicks(v);
  kept.push({ id: 'A', kind: 'claude', space: 'w', matter: { id: 'm-app', title: 'app', kind: 'repo' } },
    { id: 'B', kind: 'claude', space: 'w', matter: { id: 'm-lib', title: 'lib', kind: 'repo', put: true } });
  v.kBuildKept();
  const menu = {}, to = id => ({ '[data-kplaceto]': { dataset: { kplaceto: id } }, '.kplace-menu, [data-kplace]': menu });
  // (the one it is on by what its work says: made the person's word, the whole session kept there; the undo takes that back)
  await v.click(to('m-app'));
  assert.deepEqual(calls, [['kept', { id: 'A', do: 'place', to: 'm-app' }]]);
  toasts.at(-1).undo();
  await settle();
  assert.deepEqual(calls.at(-1), ['kept', { id: 'A', do: 'place', to: '' }]);
  calls.length = 0;
  // (another: placed; the undo gives it back to what its work says, as no one had put it where it was)
  await v.click(to('m-lib'));
  assert.deepEqual(calls, [['kept', { id: 'A', do: 'place', to: 'm-lib' }]]);
  assert.match(toasts.at(-1).innerHTML, /Now under lib/);
  toasts.at(-1).undo();
  await settle();
  assert.deepEqual(calls.at(-1), ['kept', { id: 'A', do: 'place', to: '' }]);
  // (an undo undone: back to where the undo took it from, as the rows stand by then)
  calls.length = 0;
  await v.click(to('m-lib'));
  // (the deck's next state has new rows, as a reading of it always does: the row the first click held is not it)
  kept[0] = { ...kept[0], matter: { id: 'm-lib', title: 'lib', kind: 'repo', put: true } };
  toasts.at(-1).undo();
  await settle();
  kept[0] = { ...kept[0], matter: { id: 'm-app', title: 'app', kind: 'repo' } };
  toasts.at(-1).undo();
  await settle();
  assert.deepEqual(calls, [['kept', { id: 'A', do: 'place', to: 'm-lib' }], ['kept', { id: 'A', do: 'place', to: '' }], ['kept', { id: 'A', do: 'place', to: 'm-lib' }]]);
  kept[0] = { ...kept[0], matter: { id: 'm-app', title: 'app', kind: 'repo' } };
  // (one the person had put: where it is already, nothing is asked of the deck; elsewhere, and the undo puts it back there)
  calls.length = 0;
  v.route.kept = 'B';
  await v.click(to('m-lib'));
  assert.deepEqual(calls, []);
  const back = () => { kept[1] = { ...kept[1], matter: { id: 'm-app', title: 'app', kind: 'repo', put: true } }; };  // (the deck's next state: no session listed is on lib any more)
  await v.click(to('m-app'));
  back();
  toasts.at(-1).undo();
  await settle();
  assert.match(toasts.at(-1).innerHTML, /Now under lib/);  // (named, though no row listed says its name)
  assert.deepEqual(calls, [['kept', { id: 'B', do: 'place', to: 'm-app' }], ['kept', { id: 'B', do: 'place', to: 'm-lib' }]]);
  // (back to what its work says)
  calls.length = 0;
  await v.click(to(''));
  assert.deepEqual(calls, [['kept', { id: 'B', do: 'place', to: '' }]]);
});

test('a project’s line folds its sessions and the browser keeps it; its + opens the panel instead', async () => {
  const v = page(), { timers } = clicks(v), written = [];
  v.KV.mshut = new Set();
  v.store = { set: (key, x) => written.push([key, JSON.parse(JSON.stringify(x))]) };
  v.kBuildKept();
  const line = { dataset: { kmshut: 'w|m-app' } };
  await v.click({ '[data-kmshut]': line });
  assert.deepEqual([[...v.KV.mshut], written], [['w|m-app'], [['deck.kMShut', ['w|m-app']]]]);
  await v.click({ '[data-kmshut]': line });
  assert.deepEqual([[...v.KV.mshut], written.at(-1)], [[], ['deck.kMShut', []]]);
  await v.click({ '[data-kbeside]': { dataset: { kbeside: 'A' } }, '[data-kmshut]': line, '.ks-ph a': {} });
  assert.deepEqual([[...v.KV.mshut], written.length], [[], 2]);
  assert.deepEqual([v.kPage('A').hand.kind, v.kPage('A').hand.beside], ['', true]);
  assert.equal(timers.length, 1);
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

// (the deck's first answer may be here before the last script is read: what was drawn then goes with the frame that a
// later script builds again, and is drawn anew only if what `draw` remembers of it is let go of first)
test('a page a later script builds again is drawn anew', () => {
  for (const name of ['app.js', 'kept.js', 'desk.js', 'pack.js', 'over.js', 'files.js']) {
    const at = source(name).split('\n').filter(l => /route = parseRoute\(\);.*build\(\); render\(\);/.test(l));
    assert.ok(at.length, name);
    for (const l of at) assert.match(l, /delete sig\[k\];/, name + ': ' + l.trim().slice(0, 160));
  }
});
