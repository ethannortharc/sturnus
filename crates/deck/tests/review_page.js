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
// (the words begun and not sent, as app.js keeps them for every field that says whose words are in it; and a document
// whose fields are those of NODES. WRITE: what is written in one by the person)
const words = `${line(app, 'let anew = ')}\n${between(app, 'const WORDS = new Map();', '// ---------- and kept as they are typed ----------')}\nObject.assign(globalThis, { WORDS, wordsOf });`;
const fields = nodes => sel => (sel === '[data-words]' ? Object.values(nodes).filter(n => n && n.dataset && n.dataset.words !== undefined) : []);
const write = (v, el, text) => { el.value = text; v.wordsKeep(el.dataset.words, text); };

function page() {
  const nodes = {
    '#view': {}, '#kpFoot': {}, '#sess': { scrollHeight: 100, scrollTop: 40, clientHeight: 60 },
    '#rText': { id: 'rText', dataset: { words: 's:A' }, value: 'message for A', focus() {} }, '#convo': { of: 'kept A' },
  };
  nodes['#kpFoot'].querySelectorAll = () => [];
  const view = vm.createContext({
    nodes, $: sel => nodes[sel], sig: {}, LANG: 'en', tt: (cn, en) => en, esc: s => s,
    KV: { sentN: 0, sent: {}, full: {} }, S: { sessions: [], launch: { codex: 'codex' } },
    route: { name: 'session', kept: 'A', tab: 'chat' }, document: { querySelectorAll: fields(nodes) },
    kChatRows: k => [{ k: 'h', h: 'history ' + k.id }], keyed: (box, list) => { box.innerHTML = list.map(x => x.h).join(''); }, shNow() {}, shAgain() {}, picsCount: () => 0, sayHow: () => 'type', mark: () => '',
    KSENT: { sending: ['', 'sending'], type: ['', 'typed'] }, FULL: { codex: 'Codex' }, KI: {},
    md: s => s, toast() {}, load() {}, render() {}, kGoLabel() {}, kInfoW() {},
    micBtn: () => '', I: { arrow: '' }, replyBox: s => 'reply box of ' + s.id, drawSay() {},
    matchMedia: () => ({ matches: false }), phone: () => false, kidsOf: () => [], standing: s => [s.state], subOn: () => false,
    // (the line of where one is, place.js: here a session's own name alone)
    PL: { way: '', q: '' }, plBusy: () => false, plOfKept: () => null, plLine: (w, own) => own, plStrip: (el, write) => write(), kHere: () => false,
  });
  vm.runInContext([
    line(app, 'let downAt = '), line(app, 'function underPress('), line(app, 'function draw('), 'KV.pages = new Map()', fn(kept, 'function kPage('),
    line(kept, 'const kLive ='), line(kept, 'const kAt ='), line(kept, 'const kNewest ='), between(kept, 'const kNorm =', 'async function kDrawChat('),
    line(kept, 'const kNarrow ='), line(kept, 'const kInfoOn ='), fn(app, 'function backOf('), line(app, 'const backN ='), line(app, 'const jobName ='),
    line(kept, 'const kLone ='), fn(kept, 'async function kSay('), fn(kept, 'function kBuildKept('), fn(kept, 'function kDrawFoot('), words,
  ].join('\n'), view);
  return view;
}

test('a late send failure in A cannot replace B’s conversation or draft', async () => {
  const v = page();
  let finish;
  v.api = () => new Promise(resolve => { finish = resolve; });
  v.kPage('A').items = [{ text: 'old', who: 'assistant' }];
  const request = v.kSay({ id: 'A' }, { id: 'sa', kept: 'A', state: 'idle' }, 'message for A', false);
  v.route.kept = 'B';
  v.nodes['#rText'] = { id: 'rText', dataset: { words: 's:B' }, value: '' };
  v.nodes['#convo'] = { of: 'kept B', innerHTML: 'history B' };
  finish({ ok: false, msg: 'offline' });
  await request;
  assert.deepEqual([v.nodes['#rText'].value, v.nodes['#convo'].innerHTML], ['', 'history B']);
  assert.equal(v.wordsOf('s:A'), 'message for A');
});

test('of the forty sessions’ pages that are remembered none with a handover begun in it is let go', () => {
  const v = page();
  v.kPage('begun').hand = { kind: 'codex', note: 'as I changed it' };
  for (let n = 0; n < 90; n++) v.kPage('s' + n);
  assert.equal(v.KV.pages.size, 40);
  assert.deepEqual([v.kPage('begun').hand.note, v.KV.pages.has('s89'), v.KV.pages.has('s0')], ['as I changed it', true, false]);
});

test('words that could not be sent are back before those written since', async () => {
  const v = page(), box = v.nodes['#rText'];
  let finish;
  v.api = () => new Promise(resolve => { finish = resolve; });
  const say = words => v.kSay({ id: 'A' }, { id: 'sa', kept: 'A', state: 'idle' }, words, false);
  const first = say('first');
  assert.equal(box.value, '');
  write(v, box, 'second');
  finish({ ok: false, msg: 'offline' });
  await first;
  assert.deepEqual([box.value, v.wordsOf('s:A')], ['first\nsecond', 'first\nsecond']);
  // (sent: what was written since is left as it is)
  const both = say(box.value);
  write(v, box, 'third');
  finish({ ok: true });
  await both;
  assert.deepEqual([box.value, v.wordsOf('s:A')], ['third', 'third']);
});

test('several that could not be sent are back in the order they were sent in, whichever was refused first', async () => {
  const v = page(), box = v.nodes['#rText'], ends = [];
  v.api = () => new Promise(resolve => ends.push(resolve));
  const say = words => { write(v, box, words); return v.kSay({ id: 'A' }, { id: 'sa', kept: 'A', state: 'idle' }, words, false); };
  const all = [say('one'), say('two'), say('three')];
  write(v, box, 'being written');
  for (const n of [1, 0, 2]) { ends[n]({ ok: false }); await all[n]; }
  assert.equal(box.value, 'one\ntwo\nthree\nbeing written');
  // (written over by the person: what comes back after that stands before what is there now)
  const last = say('four');
  write(v, box, 'five');
  ends[3]({ ok: false }); await last;
  assert.equal(box.value, 'four\nfive');
});

test('words taken along by the person: those that came back stand first, in the order they were sent, whichever they were for', () => {
  const v = page(), run = code => vm.runInContext(code, v);
  run(`first = wordsOut('k:A', 'one'); second = wordsOut('k:B', 'two'); third = wordsOut('k:A', 'three'); wordsPut('k:A', 'begun for A'); wordsPut('k:B', 'begun for B'); third(); second(); first(); wordsTake('k:A', 'k:B')`);
  assert.deepEqual([v.wordsOf('k:A'), v.wordsOf('k:B')], ['', 'one\ntwo\nthree\nbegun for A\nbegun for B']);
});

test('words that got there leave their field, unless something else is written in it by then', () => {
  const v = page(), done = (is, sent) => { vm.runInContext(`wordsPut('t:c', ${JSON.stringify(is)}); wordsDone('t:c', ${JSON.stringify(sent)})`, v); return v.wordsOf('t:c'); };
  assert.deepEqual([done(' a title ', 'a title'), done('a title, longer', 'a title'), done('another', 'a title')], ['', 'a title, longer', 'another']);
});

test('all that the person sends is counted while it is on its way: an upgrade of the page waits for it', () => {
  // (what a page sends as it is left waits for nothing)
  const root = path.join(__dirname, '../../..'), files = [path.join(root, 'web'), ...fs.readdirSync(path.join(root, 'crates')).map(c => path.join(root, 'crates', c, 'web'))].filter(d => fs.existsSync(d)).flatMap(d => fs.readdirSync(d).filter(f => f.endsWith('.js')).map(f => path.join(d, f)));
  let n = 0;
  for (const f of files) {
    const src = fs.readFileSync(f, 'utf8');
    for (const m of src.matchAll(/fetch\((?:[^()]|\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\))*?method: 'POST'[^;]*/g)) {
      n++;
      // (it stands within the brackets of a `posted(`: those opened since the last one are not all closed)
      const at = src.lastIndexOf('posted(', m.index), since = at < 0 ? '' : src.slice(at, m.index), count = c => since.split(c).length;
      assert.ok(count('(') > count(')') || m[0].includes('keepalive: true'), `${path.basename(f)}: ${m[0].slice(0, 160)}`);
    }
  }
  assert.ok(n >= 6, String(n));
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

// (a session of an agent the page does not know, as Cursor's that an earlier version kept: by its kind's word, with a
// plain mark and another agent to go on with it, and never as a session of an agent it does know)
test('a session of an agent there is no more is shown by its word and handed to another', () => {
  const v = page(), k = { id: 'A', kind: 'cursor', title: 'Fix the list', folder: '/p', show: '/p', at: 1, model: {}, live: null };
  v.FULL = { claude: 'Claude Code', codex: 'Codex' };
  v.S = { sessions: [], spaces: [], launch: { claude: 'claude', codex: 'codex' }, kept: [k] };
  v.t = v.esc = s => s;
  Object.assign(v.KI, { play: '', pin: '', dots: '' });
  v.I.panel = ''; v.KV.info = false;
  v.nodes['#kpHead'] = { querySelectorAll: () => [] };
  Object.assign(v, { AG: { j: null }, chev: () => '', acctChip: () => '', acctSig: () => '', agHeadLine: () => '', kStopLine: () => '', kStand: () => ['stopped', 'Stopped'],
    kTitle: k => k.title, kSpace: () => null, kPast: () => true, kBy: () => '', kAfter: () => '', kHref: k => '#/k/' + k.id, folder: s => s, kModelName: s => s, kFast: () => false,
    OV: { at: 0 }, kProjects: () => [] });
  v.document.activeElement = null;
  vm.runInContext([between(app, 'const FULL = ', '\n').replace('const FULL', 'const KNOWN'), between(app, 'const MARK = {', '\n};') + '\n};', between(app, 'const AT_REST = ', '\n'),
    fn(app, 'function mark('), fn(kept, 'function kDrawHead('), 'const known = () => KNOWN;'].join('\n'), v);
  assert.deepEqual(Object.keys(vm.runInContext('known()', v)), ['claude', 'codex']);  // (what FULL is above)

  const mark = v.mark('cursor', 'idle', 'xs');
  assert.match(mark, /class="mark [^"]*other/);
  assert.match(mark, /title="cursor"/);
  assert.match(mark, /<svg viewBox="0 0 24 24"><\/svg>/);

  v.kBuildKept();
  v.kDrawHead(k, null, 'chat');
  v.kDrawFoot(k, null, 'chat');
  const head = v.nodes['#kpHead'].innerHTML, foot = v.nodes['#kpFoot'].innerHTML;
  assert.match(head, /<span>cursor<\/span>/);
  assert.match(foot, /Sturnus no longer supports cursor/);
  for (const html of [head, foot]) {
    assert.match(html, /<button class="btn primary" data-khand>/);
    assert.doesNotMatch(html, /undefined|data-kresume|Claude Code session|Codex session/);
  }

  v.kPage('A').hand = { kind: 'codex', note: 'n', busy: false, beside: false };
  v.kDrawFoot(k, null, 'chat');
  const kinds = [...v.nodes['#kpFoot'].innerHTML.matchAll(/data-khandkind="([^"]+)"/g)].map(m => m[1]);
  assert.deepEqual(kinds, ['claude', 'codex']);
  assert.doesNotMatch(v.nodes['#kpFoot'].innerHTML, /undefined/);

  // (one of an agent it knows goes on as before)
  v.kPage('A').hand = null;
  v.kDrawFoot({ ...k, kind: 'claude' }, null, 'chat');
  assert.match(v.nodes['#kpFoot'].innerHTML, /data-kresume="say"/);
});

// (a kind the browser remembers from before, for the next new session, is not taken up when there is no such agent)
test('the form for a new session does not begin with an agent there is no more', () => {
  const v = vm.createContext({});
  vm.runInContext(line(app, 'const NS_KINDS = ').replace('const', 'var').replace('nsKind', '__k'), v);
  assert.deepEqual(['cursor', 'codex', 'shell', '', undefined].map(k => v.__k(k)), ['claude', 'codex', 'shell', 'claude', 'claude']);
  const w = vm.createContext({ KN: { kind: 'cursor' }, FULL: { claude: 'Claude Code', codex: 'Codex' }, S: { launch: { claude: 'claude', codex: 'codex' } } });
  vm.runInContext(between(kept, '  const kinds = Object.keys(S.launch || {}).filter(k => FULL[k]);\n  if (kinds', '\n  let {'), w);
  assert.equal(w.KN.kind, 'claude');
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
    line(source('app.js'), 'let posting ='), line(source('app.js'), 'const posted ='), fn(kept, 'function kProjects('), fn(kept, 'function kUndo('), fn(kept, 'async function kPlace('),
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

test('a project’s line folds its sessions and the browser keeps it; its + leads to the form for a new session', async () => {
  const v = page(), { timers } = clicks(v), written = [];
  Object.assign(v.KV, { mshut: new Set(), mopen: new Set() });
  v.store = { set: (key, x) => written.push([key, JSON.parse(JSON.stringify(x))]) };
  v.kBuildKept();
  const line = { dataset: { kmshut: 'w|m-app' } };
  await v.click({ '[data-kmshut]': line });
  assert.deepEqual([[...v.KV.mshut], written[0]], [['w|m-app'], ['deck.kMShut', ['w|m-app']]]);
  line.dataset.shut = '1';
  await v.click({ '[data-kmshut]': line });
  assert.deepEqual([[...v.KV.mshut], [...v.KV.mopen], written.at(-2)], [[], [], ['deck.kMShut', []]]);
  // (its + is a link to that form, and says which session to go on from: the one that did something last when it is
  // clicked, of its project and its workspace)
  const on = (id, at, more) => ({ id, at, space: 'w', matter: { id: 'm-app' }, ...more });
  v.S.kept = [on('A', 10), on('B', 20), on('C', 30, { archived: 1 }), on('D', 30, { space: 'w2' }), on('E', 30, { matter: { id: 'm-lib' } })];
  await v.click({ '[data-kfrom]': { dataset: { kfrom: 'A' } }, '[data-kmshut]': line, '.ks-ph a': {} });
  assert.deepEqual([[...v.KV.mshut], written.length, v.KV.from], [[], 4, 'B']);
  await v.click({ '[data-kfrom]': { dataset: { kfrom: 'gone' } }, '[data-kmshut]': line, '.ks-ph a': {} });
  assert.equal(v.KV.from, '');  // (the form then takes the latest there is)
  assert.equal(v.kPage('A').hand, null);
  assert.equal(timers.length, 0);
});

test('a project with nothing new in it is folded by itself, and opened by a click', async () => {
  const v = page(); clicks(v);
  const written = [];
  Object.assign(v.KV, { mshut: new Set(), mopen: new Set(), mold: new Set() });
  v.store = { set: (key, x) => written.push([key, JSON.parse(JSON.stringify(x))]) };
  const at = (shut, still) => ({ '[data-kmshut]': { dataset: { kmshut: 'w|m', ...(shut ? { shut: '1' } : {}), ...(still ? { still: '1' } : {}) } } });
  const now = () => [[...v.KV.mshut], [...v.KV.mopen]];
  await v.click(at(true, true));
  assert.deepEqual(now(), [[], ['w|m']]);  // (opened by hand)
  await v.click(at(false, true));
  assert.deepEqual(now(), [[], []]);  // (folded again: by itself, as before)
  await v.click(at(false, false));
  assert.deepEqual(now(), [['w|m'], []]);  // (one at work, folded by hand)
  await v.click(at(true, true));
  assert.deepEqual(now(), [[], ['w|m']]);  // (folded by hand and still for days since: open after one click)
  assert.deepEqual(written.at(-1), ['deck.kMOpen', ['w|m']]);
  await v.click({ '[data-kmold]': { dataset: { kmold: 'w|m' } } });
  assert.deepEqual([...v.KV.mold], ['w|m']);
  await v.click({ '[data-kmold]': { dataset: { kmold: 'w|m' } } });
  assert.deepEqual([...v.KV.mold], []);
});

test('those at work stand above those at rest, each in a place of its own; at rest, the latest first', () => {
  let clock = 1_790_000_000;
  const now = clock, state = {}, v = vm.createContext({
    Date: { now: () => clock * 1000 }, KV: { sort: 'at' }, KNEED: ['waiting'], LANG: 'en', kTitle: k => k.id, kLive: k => state[k.id] || null, kStand: k => [(state[k.id] || { state: 'stopped' }).state],
  });
  vm.runInContext(between(kept, 'const kAt = ', 'const kDay = '), v);
  const rows = [['b', 200, 40], ['a', 100, 90], ['c', 300, 3000], ['old', 50, 90000], ['older', 400, 900000], ['ended', 350, 600]].map(([id, made, ago]) => ({ id, made, at: now - ago }));
  const run = (id, st, ago, more) => { state[id] = { state: st, at: clock - ago, ...more }; };
  const order = sort => { v.KV.sort = sort; return rows.slice().sort(vm.runInContext('kSorter()', v)).map(k => k.id).join(' '); };
  const both = () => [order('at'), order('state')];
  // (one at work stands above one that came to rest, whichever was begun first and however short ago that one stopped)
  run('a', 'idle', 5); run('b', 'working', 5000); run('c', 'working', 1);
  assert.deepEqual(both(), ['b c a ended old older', 'b c a ended old older']);
  // (those at work in the order they were begun in, whichever stirred last)
  run('b', 'working', 1); run('c', 'working', 5000);
  assert.equal(order('at'), 'b c a ended old older');
  // (one that stops keeps its place for half a minute from then on, then goes just below those still at work: also one
  // that said nothing for long, whose last words are older than those of others at rest)
  run('b', 'idle', 4000);
  assert.equal(order('at'), 'b c a ended old older');
  clock += 29.9;
  assert.equal(order('at'), 'b c a ended old older');
  clock += 0.1;
  assert.equal(order('at'), 'c b a ended old older');
  // (a note to one at rest does not put it among those at work)
  run('b', 'idle', 0);
  assert.equal(order('at'), 'c b a ended old older');
  // (one whose terminal is closed at work keeps it as long)
  run('a', 'working', 1);
  assert.equal(order('at'), 'a c b ended old older');
  state.a = null; clock += 20;
  assert.equal(order('at'), 'a c b ended old older');
  clock += 10;
  assert.equal(order('at'), 'c a b ended old older');
  // (a window nothing was said in yet is not at work; its time, always now, says nothing: it stands by when it was opened)
  run('older', 'idle', 0, { starting: true, unknown: true });
  assert.equal(order('at'), 'c a b ended old older');
  // (one at a prompt is brought up where those that need the person come first, and only there)
  run('a', 'working', 1); run('c', 'waiting', 10);
  assert.deepEqual(both(), ['a c b ended old older', 'c a b ended old older']);
  assert.deepEqual([order('made'), order('name')], ['older ended c b a old', 'a b c ended old older']);
  // (a workspace is as near for two hours after a session of it last did something, so that a turn moves none)
  const near = id => vm.runInContext('kNear', v)(rows.find(k => k.id === id));
  run('b', 'idle', 0); clock += 7199;
  assert.deepEqual([near('b'), near('old')], [true, false]);
  clock += 2;
  assert.equal(near('b'), false);
});

test('the page of every session is drawn anew when one that stopped gives up its place', () => {
  let clock = 1_790_000_000;
  const dom = {}, a = { state: 'working', at: clock }, b = { state: 'working', at: clock }, v = vm.createContext({
    Date: { now: () => clock * 1000 }, KV: { sort: 'at', allQ: '', allShow: 'open' }, S: { kept: [{ id: 'a', made: 1 }, { id: 'b', made: 2 }] }, KNEED: ['waiting'], LANG: 'en', FULL: {}, I: {}, sig: {}, tt: (cn, en) => en,
    kAll() {}, underPress: () => false, kSpace: () => null, kTitle: k => k.id, kLive: k => ({ a, b })[k.id], kStand: k => [({ a, b })[k.id].state], kLine: k => `<row>${k.id}</row>`, $: id => (dom[id] = dom[id] || {}),
  });
  vm.runInContext([line(app, 'function draw('), between(kept, 'const kAt = ', 'const kDay = '), fn(kept, 'function kDrawAll(')].join('\n'), v);
  const shown = () => { v.kDrawAll(); return [...dom['#allList'].innerHTML.matchAll(/<row>(.)/g)].map(m => m[1]).join(''); };
  assert.equal(shown(), 'ab');
  a.state = 'idle'; a.at = clock; clock += 29;
  assert.equal(shown(), 'ab');
  clock += 2;
  assert.equal(shown(), 'ba');
});

// (a workspace's part of the list, drawn by the page's own functions: each row as its id, each project as its line)
function list(rows, sort = 'at') {
  const v = vm.createContext({
    KV: { sort, shut: new Set(), open: new Set(), mshut: new Set(), mopen: new Set(), mold: new Set() }, LANG: 'en', route: {}, S: { kept: rows }, KNEED: ['waiting'], OV: {},
    kHere: () => false, kTitle: k => k.id, kLive: k => (k.live ? k : null), kStand: k => [k.state || 'stopped'], kRow: k => `<row>${k.id}</row>`, chev: () => '', tt: (cn, en) => en, esc: String, big: String,
    store: { set() {} }, I: { plus: '', folder: '' }, KI: { dots: '' }, kNewHref: id => id,
  });
  vm.runInContext([fn(kept, 'function kLined('), fn(kept, 'function kTogether('), between(kept, 'const kAt = ', 'const kDay = '), between(kept, 'function kGroup(', "// (a workspace's mark where")].join('\n'), v);
  v.draw = () => v.kGroup('w', 'workspace', '', rows, '', false, true);
  v.shown = () => [...v.draw().matchAll(/<row>([^<]*)<|<span class="nm">([^<]*)<|(\d+) (more|older)</g)].map(m => m[1] || (m[2] ? '# ' + m[2] : `${m[3]} ${m[4]}`)).join(' ');
  return v;
}
const NOW = Date.now() / 1000, OLD = NOW - 400000, garden = { id: 'm', title: 'Garden' };
const six = () => Array.from({ length: 6 }, (_, i) => ({ id: 's' + i, made: i + 1, at: NOW - 60 }));

test('no row is out of reach: "more" is there whenever one is neither in sight nor behind a line that is', () => {
  // (an older one looked at, opened from another list, does not stand in for the project's row of today)
  const two = list([...six(), { id: 'recent', at: NOW - 90, made: 7, matter: garden, unseen: true }, { id: 'old', at: OLD, matter: garden }]);
  two.route.kept = 'old';
  assert.equal(two.shown(), 's0 s1 s2 s3 s4 s5 # Garden old 1 more');
  assert.match(two.draw(), /1 more<i class="ks-dot"/);
  let seed = 7;
  const any = n => { seed = (seed * 1103515245 + 12345) % 2147483648; return Math.floor(seed / 65536) % n; };
  for (let at = 0; at < 3000; at++) {
    const rows = Array.from({ length: 5 + any(9) }, (_, i) => {
      const old = any(3) === 0, live = any(4) === 0, m = any(4);
      return { id: 'r' + i, made: any(20), at: old ? OLD - any(9) : NOW - any(900), unseen: any(5) === 0, ...(live ? { live: 's', state: old ? 'idle' : ['working', 'waiting', 'idle'][any(3)] } : {}), ...(m ? { matter: { id: 'm' + m, title: 'M' + m } } : {}) };
    });
    const v = list(rows, ['at', 'state', 'name', 'made'][any(4)]);
    if (any(2)) v.route.kept = 'r' + any(rows.length);
    for (const m of ['m1', 'm2', 'm3']) { if (!any(5)) v.KV.mshut.add('w|' + m); if (!any(3)) v.KV.mopen.add('w|' + m); if (!any(4)) v.KV.mold.add('w|' + m); }
    for (const open of [false, true]) {
      if (open) v.KV.open.add('w');
      const html = v.draw(), seen = new Set([...html.matchAll(/<row>([^<]*)</g)].map(x => x[1])), behind = new Set();
      for (const part of html.split('<div class="ks-ph"').slice(1)) {
        const id = part.match(/data-kmshut="w\|([^"]*)"/)[1], older = / older/.test(part);
        for (const k of rows) if (k.matter && k.matter.id === id && (/data-shut="1"/.test(part) || (older && k.at <= OLD && k.state !== 'working' && k.state !== 'waiting'))) behind.add(k.id);
      }
      const lost = rows.filter(k => !seen.has(k.id) && !behind.has(k.id)), more = /<button class="ks-more" data-kopen/.test(html), say = JSON.stringify({ at, open, sort: v.KV.sort, kept: v.route.kept, rows, lost: lost.map(k => k.id), html: v.shown() });
      if (open) assert.deepEqual(lost, [], say); else assert.equal(more, lost.length > 0, say);
      if (!open && lost.some(k => k.unseen)) assert.match(html.slice(html.indexOf('data-kopen')), /ks-dot/, say);
    }
  }
});

test('what a project keeps behind its line of older sessions takes no place, and is not lost', () => {
  // (seventh: one of today, and one that did nothing for days though its terminal is open)
  let v = list([...six(), { id: 'today', made: 8, at: NOW - 100, matter: garden }, { id: 'open', at: OLD, live: 's', state: 'idle', matter: garden }]);
  assert.equal(v.shown(), 's0 s1 s2 s3 s4 s5 1 more');
  v.KV.open.add('w');
  assert.equal(v.shown(), 's0 s1 s2 s3 s4 s5 # Garden today 1 older');
  // (the seventh with its terminal open: in sight, and its older ones come with a click)
  v = list([...six(), { id: 'here', made: 8, at: NOW - 100, live: 's', state: 'idle', matter: garden }, { id: 'old', at: OLD, matter: garden }]);
  assert.equal(v.shown(), 's0 s1 s2 s3 s4 s5 # Garden here 1 older');
  v.KV.mold.add('w|m');
  assert.equal(v.shown(), 's0 s1 s2 s3 s4 s5 # Garden here old');  // ("Fold the older ones" under them)
  // (by name an old one comes first: six are shown all the same)
  v = list([{ id: 'a', at: OLD, matter: garden }, ...six(), { id: 'z', at: NOW, matter: garden }], 'name');
  assert.equal(v.shown(), 's0 s1 s2 s3 s4 s5 1 more');
  // (one of today beyond the cut, one at work in sight, one old: "more" counts the first, and brings it)
  for (const sort of ['at', 'state', 'name', 'made']) {
    const rows = [...six(), { id: 't1', made: 7, at: NOW - 60, unseen: true, matter: garden }, { id: 't2', made: 8, at: NOW, live: 's', state: 'working', matter: garden }, { id: 't3', made: 6.5, at: OLD, matter: garden }];
    v = list(rows, sort);
    assert.match(v.shown(), / 1 older.* [1-3] more$/, sort);
    v.KV.open.add('w'); v.KV.mold.add('w|m');
    assert.deepEqual([...v.shown().matchAll(/\b[st]\d\b/g)].map(m => m[0]).sort(), rows.map(k => k.id).sort(), sort);
  }
  // (all old: one place, folded; opened, all of it)
  v = list([...six().slice(1), ...['a', 'b', 'c'].map(id => ({ id, at: OLD, matter: garden }))]);
  assert.equal(v.shown(), 's1 s2 s3 s4 s5 # Garden');
  v.KV.mopen.add('w|m');
  assert.equal(v.shown(), 's1 s2 s3 s4 s5 # Garden a b c');
});

test('a folded part of the list says what is in it: at work, at a prompt, replied', () => {
  const rows = [{ id: 'one', live: 's', state: 'working', at: NOW, matter: garden }, { id: 'two', at: NOW, matter: garden }], v = list(rows);
  v.KV.mshut.add('w|m');
  assert.match(v.draw(), /<span class="c work" title="2 sessions, 1 working">2</);
  rows[0].state = 'idle';
  assert.match(v.draw(), /<span class="c">2</);
  Object.assign(rows[0], { state: 'waiting' }); rows[1].unseen = true; v.route.kept = 'one';
  assert.match(v.draw(), /ks-dot.*n hot.*<row>one</s);
  // (behind "N more": a reply not read)
  const far = [...six(), { id: 'far', made: 9, at: NOW - 90, unseen: true }], w = list(far);
  assert.match(w.draw(), /1 more<i class="ks-dot"/);
  far[6].unseen = false;
  assert.match(w.draw(), /1 more<\/button>/);
});

test('the order is one order: a row equals itself, and ties and missing times go by id', () => {
  const rows = [{ id: 'b', at: NOW + 40000 }, { id: 'a', at: NOW + 40000 }, { id: 'c', made: 90, at: NOW + 50000 }, { id: 'old', at: NOW - 900000 }, { id: 'none' }, { id: 'absent' }];
  const v = list(rows), cmp = vm.runInContext('kSorter()', v), order = l => l.sort(cmp).map(k => k.id).join(' ');
  for (const a of rows) assert.equal(cmp(a, a), 0);
  assert.deepEqual([order(rows.slice()), order(rows.slice().reverse())], ['c a b old absent none', 'c a b old absent none']);
});

// ---------- the form for a new session, for a project ----------
// (the page's own form, drawn and sent; the deck a stand-in that writes down what it is asked)
function form(on) {
  const nodes = {}, calls = [], said = [], sent = [], told = [];
  for (const id of ['view', 'knH', 'knRow', 'knOpts', 'knRecover', 'knRv', 'knCwd']) nodes['#' + id] = { innerHTML: '' };
  delete nodes['#knCwd'];
  nodes['#knText'] = { id: 'knText', dataset: {}, value: '', on: {}, addEventListener(what, does) { this.on[what] = does; }, focus() {} };
  nodes['#knForm'] = { addEventListener() {} };
  nodes['#knGo'] = { disabled: false };
  const v = vm.createContext({
    nodes, $: sel => nodes[sel], sig: {}, LANG: 'en', tt: (cn, en) => en, esc: s => String(s).replace(/</g, '&lt;'), home: p => p.replace(/^\/home\/me/, '~'),
    KV: { seed: '', from: '', full: {} }, KN: { kind: 'claude', space: null, dir: '', wt: false, su: {} }, route: { name: 'home', on }, routedAt: '',
    S: { launch: { claude: 1, codex: 1 }, sessions: [], dirs: [], spaces: [
      { id: 'w1', name: 'Work', n: 3, live: 1, places: [{ path: '/home/me/work', show: '~/work', main: true }] },
      { id: 'w2', name: 'Other', n: 1, live: 0, places: [{ path: '/home/me/other', show: '~/other', main: true }] }], kept: [
      { id: 'A', kind: 'codex', title: 'The list', space: 'w1', folder: '/home/me/work', at: 20, matter: { id: 'm-app', title: 'app' } },
      { id: 'B', kind: 'claude', title: 'The lamp', space: 'w1', folder: '/home/me/work/app', at: 90, matter: { id: 'm-app', title: 'app' } },
      { id: 'C', kind: 'claude', title: 'Put away', space: 'w1', folder: '/home/me/work/app', at: 99, archived: 1, matter: { id: 'm-app', title: 'app' } },
      { id: 'D', kind: 'claude', title: 'A lib', space: 'w1', folder: '/home/me/work/lib', at: 95, matter: { id: 'm-lib', title: 'lib' } }] },
    AG: { j: { into: { 'm-old': 'm-app' }, projects: [
      { id: 'm-app', title: 'app', path: '/home/me/work/app', paths: ['/home/me/work/app'] }, { id: 'm-lib', title: 'lib', path: '/home/me/work/lib', paths: ['/home/me/work/lib'] },
      { id: 'm-far', title: 'far', path: '/home/me/other/far', paths: ['/home/me/other/far'] }, { id: 'm-idea', title: 'idea', path: '', paths: [] }] } },
    location: { hash: '' }, history: { replaceState: (_a, _b, h) => { v.location.hash = h; } }, document: { activeElement: null, querySelectorAll: fields(nodes), dispatchEvent: e => told.push([e.type, e.detail.kept, e.detail.text]) }, CustomEvent: class { constructor(type, o) { this.type = type; this.detail = o.detail; } }, store: { get: (_k, d) => d, set() {} },
    FULL: { claude: 'Claude Code', codex: 'Codex' }, KWAY: {}, KI: {}, I: { arrow: '', plus: '' }, RSPAN: {}, ago: () => '1h', mark: () => '', micBtn: () => '', kEnter: () => false,
    load: async () => {}, agAsk() {}, agNewHtml: (kind, cwd) => `<i class="use">${kind} at ${cwd}</i>`, drawAttn() {}, setTimeout: () => 0, render() {}, kSetupLook() {}, kSent: (...a) => sent.push(a),
    toast: (m, ok) => said.push([m, ok]), kDo: async (what, body) => { calls.push([what, JSON.parse(JSON.stringify(body))]); return { ok: true, kept: 'N' }; },
    api: async (what, body) => { calls.push([what, JSON.parse(JSON.stringify(body))]); return { ok: true, note: `note of ${body.id}. ${body.text}` }; },
  });
  // (which project one is now, by the state: place.js. This state names none, so that the deck's word with the agents' models does)
  v.plIs = () => ''; v.plWordsOf = () => {};
  vm.runInContext([words, between(kept, 'const knKey = ', '});\n'), '});', line(app, 'function readdress('), line(app, 'let downAt = '), line(app, 'function underPress('), line(app, 'function draw('), line(kept, 'const kSpace ='), line(kept, 'const kOf ='), line(kept, 'const kLive ='), line(kept, 'const kTitle ='), line(kept, 'const kAt ='), line(kept, 'const kDepth ='),
    between(kept, 'const kNewHref =', '// ---------- what needs the person, on a page of its own')].join('\n'), v);
  const draw = () => { for (const k of Object.keys(v.sig)) delete v.sig[k]; v.kDrawHome(); };
  v.kBuildHome(); draw();
  return { v, nodes, calls, said, sent, told, draw, row: () => nodes['#knRow'].innerHTML, opts: () => nodes['#knOpts'].innerHTML, write: text => write(v, nodes['#knText'], text) };
}
const picked = (html, id) => (between(html, `id="${id}"`, '</select>').match(/value="([^"]*)" selected/) || [])[1];

test('a new session for a project: in its own folder, going on from its latest session', async () => {
  const f = form('m-app');
  assert.equal(f.nodes['#knH'].textContent, 'What needs doing on app?');
  assert.deepEqual([picked(f.row(), 'knSpace'), picked(f.row(), 'knOn'), picked(f.row(), 'knDir'), picked(f.opts(), 'knFrom')], ['w1', 'm-app', '/home/me/work/app', 'B']);
  assert.match(f.opts(), /claude at \/home\/me\/work\/app/);  // (what it will run on is asked for that folder)
  assert.doesNotMatch(f.opts(), /Put away|A lib/);  // (neither one put away nor another project's)
  assert.match(f.row(), /<optgroup label="In this workspace">.*app.*lib.*<optgroup label="Others">.*far/s);
  assert.doesNotMatch(f.row(), /idea/);  // (no folder and no session: nowhere to start one)
  f.write(' mend the switch ');
  await f.v.kStart();
  assert.deepEqual(f.calls, [
    ['handover', { id: 'B', kind: 'claude', beside: true, text: 'mend the switch' }],
    ['new', { kind: 'claude', cwd: '/home/me/work/app', prompt: 'note of B. mend the switch', space: 'w1', worktree: false, matter: 'm-app', after: 'B' }]]);
  assert.equal(f.v.location.hash, '#/k/N');
  assert.deepEqual([f.sent.length, f.v.KN.busy, f.nodes['#knGo'].disabled], [0, false, false]);
  assert.deepEqual(f.told, [['kstarted', 'N', 'mend the switch']]);  // (the person's words, without the note's)
});

test('from another of its sessions, or from none; by its old id; with none of its own', async () => {
  let f = form('m-app');
  f.v.KN.from = 'A'; f.draw();
  await f.v.kStart();
  assert.deepEqual(f.calls.map(c => c[1].after || c[1].id), ['A', 'A']);
  assert.equal(f.calls[1][1].cwd, '/home/me/work/app');  // (A was opened a folder above: the project's own all the same)
  f = form('m-old');
  f.v.KN.from = ''; f.draw();
  assert.match(f.opts(), /<option value="" selected>From the start/);
  f.write('begin');
  await f.v.kStart();
  assert.deepEqual(f.calls, [['new', { kind: 'claude', cwd: '/home/me/work/app', prompt: 'begin', space: 'w1', worktree: false, matter: 'm-app' }]]);
  assert.equal(f.sent.length, 1);
  f = form('m-far');  // (never worked on by a session listed: its folder says its workspace)
  assert.deepEqual([picked(f.row(), 'knSpace'), picked(f.row(), 'knDir'), f.opts().includes('knFrom')], ['w2', '/home/me/other/far', false]);
  await f.v.kStart();
  assert.deepEqual(f.calls, [['new', { kind: 'claude', cwd: '/home/me/other/far', prompt: '', space: 'w2', worktree: false, matter: 'm-far' }]]);
  assert.deepEqual(f.told, []);  // (nothing was written)
});

test('the + of a project’s line says which session; a project picked in the form is in the address', () => {
  const f = form('m-app');
  f.v.KV.from = 'A'; f.v.kBuildHome(); f.draw();
  assert.equal(picked(f.opts(), 'knFrom'), 'A');
  f.v.kOnGo('m-far'); f.draw();
  assert.deepEqual([f.v.location.hash, f.v.routedAt, picked(f.row(), 'knSpace'), picked(f.row(), 'knDir')], ['#/new/m-far', '#/new/m-far', 'w2', '/home/me/other/far']);
  f.v.kOnGo(''); f.draw();
  assert.deepEqual([f.v.location.hash, picked(f.row(), 'knDir'), f.opts().includes('knFrom')], ['#/', '/home/me/other', false]);
  assert.equal(f.nodes['#knH'].textContent, 'What needs doing?');
});

test('no session is started twice, on a note that failed, or before the project’s folder is known', async () => {
  let f = form('m-app'), go;
  const api = f.v.api;
  f.v.api = (...a) => new Promise(r => { go = () => r(api(...a)); });
  const one = f.v.kStart(), two = f.v.kStart();
  await two; go(); await one;
  assert.deepEqual(f.calls.map(c => c[0]), ['handover', 'new']);
  f = form('m-app');
  f.v.api = async () => ({ ok: false, msg: 'no such session' });
  f.write('kept');
  await f.v.kStart();
  assert.deepEqual([f.calls, f.said, f.nodes['#knText'].value, f.v.KN.busy], [[], [['no such session', false]], 'kept', false]);
  f = form('m-app');
  f.v.AG.j = null; f.v.kBuildHome(); f.draw();
  assert.match(f.row(), /id="knGo" disabled/);
  await f.v.kStart();
  assert.deepEqual([f.calls, f.said.length], [[], 1]);
});

test('a project the page has not read of yet is looked for before anything can be started', async () => {
  let f = form('m-app');
  const known = f.v.AG.j, asked = [];
  f.v.agAsk = force => { if (force) { asked.push(1); f.v.AG.busy = true; } };
  f.v.AG.j = { projects: known.projects.slice(1) }; f.v.kBuildHome(); f.draw(); f.draw();
  await f.v.kStart();
  assert.deepEqual([asked.length, f.calls, f.v.KN.on, f.v.location.hash], [1, [], 'm-app', '']);  // (asked once; the link still stands)
  f.v.AG.j = known; f.v.AG.busy = false; f.draw();
  await f.v.kStart();
  assert.deepEqual([f.calls.at(-1)[1].matter, f.calls.at(-1)[1].cwd], ['m-app', '/home/me/work/app']);
  // (the deck did not answer: the link stands, and Start waits)
  f = form('m-none');
  f.v.AG.bad = true; f.draw(); f.draw();
  assert.deepEqual([f.v.KN.on, f.said.length, /id="knGo" disabled/.test(f.row())], ['m-none', 0, true]);
  // (not there at all: said, and the general form with its own address)
  f = form('m-none');
  assert.deepEqual([f.v.KN.on, f.said.length], ['m-none', 0]);
  f.draw();
  assert.deepEqual([f.v.KN.on, f.said.length, f.v.location.hash, picked(f.row(), 'knSpace')], ['', 1, '#/', 'w1']);
});

test('what is started is what the form shows, though the deck’s word on it changed under an open menu', async () => {
  const at = (f, id) => Object.defineProperty(f.nodes, '#' + id, { get: () => (`${f.row()}${f.opts()}`.includes(`id="${id}"`) ? { value: picked(f.row() + f.opts(), id) || '' } : undefined) });
  const open = (f, id, within) => { f.v.document.activeElement = { id, closest: sel => sel.includes(within), blur() { f.v.document.activeElement = null; } }; };
  const held = async (f, change) => {
    for (const id of ['knSpace', 'knOn', 'knDir', 'knFrom']) at(f, id);
    f.v.render = () => f.v.kDrawHome();
    change(); f.v.kDrawHome();
    await f.v.kStart();
    assert.deepEqual([f.calls, f.said.length], [[], 1]);  // (said, and drawn as it is now)
    await f.v.kStart();
    assert.equal(f.said.length, 1, f.said + f.row() + f.opts());
    return f.calls.at(-1)[1];
  };
  // (the session picked to go on from is put away)
  let f = form('m-app'), sent;
  f.v.KN.from = 'A'; f.draw(); open(f, 'knFrom', '.kn-from');
  sent = await held(f, () => { f.v.S.kept = f.v.S.kept.filter(k => k.id !== 'A'); });
  assert.deepEqual([sent.after, picked(f.opts(), 'knFrom')], ['B', 'B']);
  // (the project is made one with another)
  f = form('m-app'); open(f, 'knDir', '#knRow');
  sent = await held(f, () => { f.v.AG.j.into['m-app'] = 'm-lib'; f.v.AG.j.projects = f.v.AG.j.projects.filter(p => p.id !== 'm-app'); });
  assert.deepEqual([sent.matter, sent.cwd, picked(f.row(), 'knOn'), picked(f.row(), 'knDir')], ['m-lib', '/home/me/work/lib', 'm-lib', '/home/me/work/lib']);
  // (another workspace picked: drawn at once, menu open or not)
  f = form('m-app'); open(f, 'knSpace', '#knRow');
  Object.assign(f.v.document.activeElement, { value: 'w2' });
  f.v.render = () => f.v.kDrawHome();
  vm.runInContext(`function picks(e) {${line(kept, "  if (e.target.id === 'knSpace')")}}`, f.v);
  f.v.picks({ target: f.v.document.activeElement });
  assert.deepEqual([picked(f.row(), 'knSpace'), picked(f.row(), 'knOn'), picked(f.row(), 'knDir')], ['w2', undefined, '/home/me/other']);
  // (its first session came while the setup command was being written: the form had shown none to go on from)
  f = form('m-far');
  f.v.S.kept.push({ id: 'F', kind: 'claude', title: 'First', space: 'w2', at: 5, matter: { id: 'm-far' } });
  sent = await held(f, () => { f.v.document.activeElement = { id: 'knSetup', closest: () => null, blur() { f.v.document.activeElement = null; } }; });
  assert.deepEqual([sent.after, picked(f.opts(), 'knFrom')], ['F', 'F']);
  // (a project with no folder of its own, by its link: named in the form, and its folder asked for)
  f = form('m-idea');
  assert.deepEqual([picked(f.row(), 'knOn'), picked(f.row(), 'knDir')], ['m-idea', '+']);
  f.nodes['#knCwd'] = { value: '/home/me/work/new', focus() {} };
  await f.v.kStart();
  assert.deepEqual([f.calls.at(-1)[1].matter, f.calls.at(-1)[1].cwd], ['m-idea', '/home/me/work/new']);
});

test('words being written are those of the project they were begun for, until they are sent', async () => {
  const f = form(''), text = f.nodes['#knText'], go = on => { f.v.route.on = on; f.v.kBuildHome(); f.draw(); return text.value; };
  f.write('a draft');
  // (another project's link followed: a form of its own; and there again on the way back)
  assert.deepEqual([go('m-app'), picked(f.row(), 'knOn'), go(undefined)], ['', 'm-app', 'a draft']);
  // (another picked in the form itself: they go along, before those that were begun for it)
  go('m-app'); f.write('of the app'); go(undefined);
  f.v.kOnGo('m-app'); f.draw();
  assert.deepEqual([text.value, go(undefined), go('m-app')], ['a draft\nof the app', '', 'a draft\nof the app']);
  f.v.KV.seed = 'an idea';  // (handed over from a report: under it)
  assert.equal(go('m-app'), 'a draft\nof the app\nan idea');
  await f.v.kStart();
  assert.match(f.calls[0][1].text, /a draft\nof the app\nan idea/);
  assert.deepEqual([text.value, f.v.KV.words, f.v.WORDS.size], ['', '', 0]);
});

test('a note about another project than the form’s starts nothing', async () => {
  const f = form('m-app');
  f.v.api = async () => ({ ok: true, note: 'about lib', project: 'm-lib' });
  f.write('go on');
  await f.v.kStart();
  assert.deepEqual([f.calls, f.said.length, f.nodes['#knText'].value, f.v.KN.busy], [[], 1, 'go on', false]);
  f.v.api = async () => ({ ok: true, note: 'about nothing', project: '' });  // (taken out of the project)
  await f.v.kStart();
  assert.deepEqual([f.calls, f.said.length], [[], 2]);
  f.v.api = async () => ({ ok: true, note: 'about app', project: 'm-app' });
  await f.v.kStart();
  assert.equal(f.calls[0][1].prompt, 'about app');
});

test('a note shown on a session’s page goes with the project it is about', async () => {
  const v = page(), fixture = clicks(v), starts = [], a = { id: 'A', kind: 'claude', live: 'sa', matter: { id: 'app', title: 'App' } }, s = { id: 'sa', state: 'working' };
  fixture.kept.push(a); v.S.sessions = [s];
  let about = 'app';
  v.api = async (op, body) => { if (op === 'new') starts.push(body); return op === 'handover' ? { ok: true, note: 'Project: App', file: 'f', project: about } : { ok: true, kept: 'N' }; };
  v.kBuildKept();
  const go = async () => {
    await v.click({ '[data-khand]': {} });
    await v.click({ '[data-khandkind]': { dataset: { khandkind: 'codex' } } });
    v.kDrawFoot(a, s, 'chat');
    v.nodes['#kNote'] = { dataset: { owner: 'A' }, value: v.kPage('A').hand.note };
    a.matter = { id: 'lib', title: 'Library' };  // (it goes over to another while the note is read)
    await v.click({ '[data-khandgo]': {} });
  };
  await go();
  about = '';  // (of a session with no project: nothing is said of one)
  await go();
  assert.deepEqual(starts.map(x => [x.after, x.prompt, x.matter]), [['A', 'Project: App', 'app'], ['A', 'Project: App', undefined]]);
});

test('on a phone a second tap waits for the first one’s answer, and no form is opened over another', async () => {
  const f = form('m-app'), known = f.v.AG.j, opened = [];
  let answer, words, asks = 0;
  Object.assign(f.v, { nsAsked: 0, phone: () => true, AbortController, clearTimeout() {}, fetch: () => { asks++; return new Promise(r => { answer = r; }); }, openNew: (_, o) => { opened.push(o.cwd); words = o.prompt; f.nodes['#newSess'].hidden = false; } });
  f.nodes['#newSess'] = { hidden: true };
  vm.runInContext([fn(source('agents.js'), 'async function agAsk('), 'async function tap(href) { let el; const e = { preventDefault() {} }, q = () => ({ getAttribute: () => href });',
    between(kept, '  if (phone()) {  // (a phone: its own form', '  const cur = () =>'), '}'].join('\n'), f.v);
  const none = () => { Object.assign(f.v.AG, { j: { projects: [] }, gen: 0, busy: false, at: 0 }); f.nodes['#newSess'].hidden = true; opened.length = f.said.length = asks = 0; };
  const found = { ok: true, json: async () => ({ ok: true, ...known }) };
  none();
  let taps = [f.v.tap('#/new/m-app'), f.v.tap('#/new/m-app')];
  answer(found); await Promise.all(taps);
  assert.deepEqual([asks, opened], [1, ['/home/me/work/app']]);
  // (another project's + tapped meanwhile: that one opens, and only that one)
  known.projects.push({ id: 'm-lib', title: 'Library', path: '/home/me/work/lib' });
  none();
  taps = [f.v.tap('#/new/m-app'), f.v.tap('#/new/m-lib')];
  answer(found); await Promise.all(taps);
  assert.deepEqual([asks, opened], [1, ['/home/me/work/lib']]);
  // (the plain form opened, or another page gone to, while it was asked)
  none();
  taps = f.v.tap('#/new/m-app'); f.nodes['#newSess'].hidden = false; answer(found); await taps;
  assert.deepEqual(opened, []);
  none();
  taps = f.v.tap('#/new/m-app'); f.v.location.hash = '#/k/x'; answer(found); await taps;
  assert.deepEqual(opened, []);
  // (no answer: said, and no form at another folder)
  none();
  taps = f.v.tap('#/new/m-app'); answer({ ok: false }); await taps;
  assert.deepEqual([opened, f.said.length], [[], 2]);
  // (answered, and none of that name: the form, with no folder, so that it does not start in the one used last)
  none();
  taps = f.v.tap('#/new/m-none'); answer(found); await taps;
  assert.deepEqual([opened, f.said.length], [[''], 2]);
  // (opened with words for it, as the person’s tasks do: they stand in the form, in the project’s folder)
  none();
  taps = f.v.kNewPhone('m-app', { prompt: 'write it' }); answer(found); await taps;
  assert.deepEqual([opened, words], [['/home/me/work/app'], 'write it']);
});

test('the + of the project whose form is in front already takes the latest too', async () => {
  const f = form('m-app');
  Object.assign(f.v, { render: () => f.v.kDrawHome(), kNewest: () => ({ id: 'A' }) });
  f.v.location.hash = '#/new/m-app';
  vm.runInContext(`function plus(e) { let el; const q = () => e.el; ${between(kept, "if ((el = q('[data-kfrom]')))", '// (a project\'s +')} }`, f.v);
  let stopped = 0;
  f.v.plus({ el: { dataset: { kfrom: 'B' }, getAttribute: () => '#/new/m-app' }, preventDefault() { stopped++; } });
  assert.deepEqual([stopped, picked(f.opts(), 'knFrom'), f.v.KV.from], [1, 'A', '']);
});

test('while the note is being written the words stand still: none written meanwhile is lost', async () => {
  // (dictated ones come into the box all the same: they stay in it)
  const d = form('m-app');
  let done;
  d.write('send this');
  d.v.api = () => new Promise(r => { done = r; });
  const start = d.v.kStart();
  assert.match(d.nodes['#knText'].readOnly + '', /true/);
  d.v.kBuildHome();  // (the form made anew meanwhile, by another project's link)
  assert.match(d.nodes['#view'].innerHTML, /<textarea id="knText" rows="3" readonly /);
  d.write('send this after a look');
  done({ ok: true, note: 'note' });
  await start;
  assert.deepEqual([d.nodes['#knText'].value, d.v.KV.words], ['after a look', 'after a look']);  // (what was sent leaves it)

  const f = form('m-app');
  let go;
  f.write('first');
  f.v.api = () => new Promise(r => { go = r; });
  const one = f.v.kStart();
  assert.equal(f.nodes['#knText'].readOnly, true);
  go({ ok: false, msg: 'not now' });
  await one;
  assert.deepEqual([f.nodes['#knText'].readOnly, f.nodes['#knText'].value], [false, 'first']);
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

// (a browser of before AbortSignal.timeout: what waits for an answer waits no longer than it is to there too)
test('a browser that makes no signal of its own by the time is given one', () => {
  const v = vm.createContext({ AbortController, AbortSignal: {}, setTimeout(f, ms) { v.f = f; v.ms = ms; } });
  vm.runInContext(fn(source('brief.js'), 'function within('), v);
  const end = v.within(10);
  assert.deepEqual([end.aborted, v.ms], [false, 10000]);
  v.f();
  assert.equal(end.aborted, true);
  v.AbortSignal.timeout = ms => ms;
  assert.equal(v.within(3), 3000);
  // (and nothing of the page asks for one but by this)
  for (const name of fs.readdirSync(path.join(__dirname, '../../../web')).filter(n => n.endsWith('.js'))) {
    assert.equal(source(name).split('AbortSignal.timeout(').length - 1, name === 'brief.js' ? 1 : 0, name);
  }
});

// (gone over to this time only: what is written late, an answer that comes then or the page being left, gets into no store)
test('once nothing is to be kept in this browser, nothing the page writes later is', () => {
  const own = () => { const m = Object.create({ getItem(k) { return this[k] ?? null; }, setItem(k, v) { this[k] = String(v); }, clear() { for (const k of Object.keys(this)) delete this[k]; } }); m['deck.rail'] = '"talk"'; return m; };
  for (const still of [true, false]) {
    const real = { localStorage: own(), sessionStorage: own() }, v = vm.createContext({});
    v.window = v;
    for (const k of Object.keys(real)) Object.defineProperty(v, k, { get: () => real[k], configurable: true });
    const brief = source('brief.js');
    vm.runInContext(between(brief, 'const briefStore = ', '\n};') + '\n};\n' + fn(brief, 'function forgetHere('), v);
    for (let n = 0; n < 2; n++) {  // (said twice, it is the same)
      v.forgetHere(still);
      assert.equal(v.localStorage.getItem('deck.rail'), still ? '"talk"' : null);
      v.localStorage.setItem('deck.todoOut.zq', 'words'); v.sessionStorage.setItem('deck.words', 'words');
      assert.equal(v.localStorage.getItem('deck.todoOut.zq'), 'words');
      assert.deepEqual([Object.keys(v.localStorage).includes('deck.todoOut.zq'), Object.keys(real.localStorage), Object.keys(real.sessionStorage)], [true, [], []]);
    }
  }
});

// (what did not get there is put back once the state is read: until then it is on its way, for whoever would clear the page)
test('words that did not get there are on their way until they are back in their field', async () => {
  const app = source('app.js'), seen = []; let read;
  const v = vm.createContext({ api: async () => ({ ok: false }), toast() {}, load: () => new Promise(ok => { read = ok; }) });
  vm.runInContext([line(app, 'let posting ='), line(app, 'const posted ='), line(source('kept.js'), 'const kDo ='), 'this.does = kDo; this.now = () => posting;'].join('\n'), v);
  const asked = v.does('resume', {}).then(j => { seen.push(j.ok, v.now()); });
  await settle();
  assert.deepEqual([v.now(), seen], [1, []]);
  read(); await settle(); await asked;
  assert.deepEqual([v.now(), seen], [0, [false, 0]]);
});

test('an older state response cannot roll the page back', async () => {
  const pending = [];
  const v = vm.createContext({
    BRIEF: false, AbortController, setTimeout, clearTimeout, S: { version: '0.50.0' }, loaded: '', lastOk: 0, signedAs: '', conn() {}, render() {},
    fetch: () => new Promise(resolve => pending.push(resolve)),
  });
  vm.runInContext(between(app, 'let stateMark =', 'function conn()'), v);
  const response = turn => ({
    status: 200, headers: { get: k => (k === 'X-In' ? 'me' : String(turn)) }, json: async () => ({ version: '0.50.0', turn }),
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

test('signing out in the settings names the sign-in the page is of; taking out another browser does not', () => {
  const at = app.indexOf("const j = await api('access', { do: 'drop', key"), said = app.slice(at, app.indexOf('.catch(', at)).replace('const j = await ', '');
  const of = key => vm.runInNewContext(said, { key, signedAs: 'as-zq', api: (_, b) => b });
  assert.deepEqual([{ ...of('me') }, { ...of('k-1') }], [{ do: 'drop', key: 'me', as: 'as-zq' }, { do: 'drop', key: 'k-1' }]);
});

test('what is written on a task is what its field stands at once it is kept, and is said where it is not', async () => {
  let heard, said = [], loads = 0, answer = async () => ({ ok: true });
  const v = vm.createContext({ document: { addEventListener: (_, f) => { heard = f; } }, TP: { id: 't-1' }, api: (what, body) => { said.push([what, body.id, body.now]); return answer(); }, load() { loads += 1; }, tt: zh => zh, toast: (m, ok) => said.push([m, !!ok]) });
  vm.runInContext(between(app, "document.addEventListener('change', e => {  // (what is written in a task", "document.addEventListener('input'"), v);
  const el = { id: 'tpNow', value: 'half', defaultValue: '' }, settle = () => new Promise(r => setImmediate(r));
  heard({ target: el }); el.value = 'half and more'; await settle();
  assert.deepEqual([v.TP.now, el.defaultValue, loads, said], ['half', 'half', 1, [['task', 't-1', 'half']]]);
  said = []; answer = async () => ({ ok: false, left: true, msg: 'not done' }); heard({ target: el }); await settle();
  answer = async () => { throw new Error('not known'); }; heard({ target: el }); await settle();
  assert.deepEqual([el.defaultValue, said.filter(x => x[1] === false)], ['half', [['not done', false], ['not known', false]]]);
  // (longer than is kept: the rest is in the field only, which is not taken for kept)
  said = []; answer = async () => ({ ok: true, cut: { now: 4 } }); heard({ target: el }); await settle();
  assert.deepEqual([el.defaultValue, said.filter(x => x[1] === false)], ['half', [['太长了：只存下前 4 个字，后面的还在框里', false]]]);
});

test('a page of another sign-in of the same browser is loaded anew, and shows nothing of the new one', async () => {
  let as = 'one', status = 200, turn = 1, reloads = 0;
  const v = vm.createContext({
    BRIEF: false, AbortController, setTimeout, clearTimeout, S: null, loaded: '', lastOk: 0, signedAs: '', conn() {}, render() {}, heldTry() {}, location: { reload() { reloads += 1; } },
    fetch: async () => ({ status, headers: { get: k => (k === 'X-In' ? as : 'zq') }, json: async () => ({ version: '0.72.0', turn }) }),
  });
  vm.runInContext(between(app, 'let stateMark =', 'function conn()'), v);
  await v.load(); await v.load();
  assert.deepEqual([v.S.turn, reloads], [1, 0]);
  // (a deck that does not say it, as one of before)
  as = null; turn = 2; await v.load();
  assert.deepEqual([v.S.turn, reloads], [2, 0]);
  as = 'two'; turn = 3; await v.load();
  assert.deepEqual([v.S.turn, reloads], [2, 1]);
  status = 304; await v.load();
  assert.equal(reloads, 2);
});

test('at an address that is off the page goes on by itself, but not once something was typed in it', async () => {
  let words = true, reloads = 0;
  const said = [], j = { ok: false, msg: 'off', https: 'https://box.example-net.ts.net:7443' };
  const v = vm.createContext({
    BRIEF: false, AbortController, setTimeout, clearTimeout, Date, S: null, loaded: '0.72.1', lastOk: 0, signedAs: '', typedAt: 0, render() {}, heldTry() {},
    unsent: () => words, toast: (text, ok) => said.push([text, ok]), tt: zh => zh, t: zh => zh, location: { reload() { reloads += 1; } },
    $: () => ({ classList: { toggle() {} } }),
    fetch: async () => ({ status: 421, headers: { get: () => null }, json: async () => j }),
  });
  vm.runInContext(between(app, 'let stateMark =', '// (a line that was cut: whether'), v);
  await v.load(); await v.load();
  // (said once, with where to go; the page and what is typed in it stay)
  assert.deepEqual([reloads, said.length, said[0][1], said[0][0].includes(j.https)], [0, 1, false, true]);
  // (typed, and in none of the places that say they hold something: a name still in its field, a form that is folded)
  words = false; v.typedAt = 1; await v.load();
  assert.deepEqual([reloads, said.length], [0, 1]);
  v.typedAt = 0; await v.load();
  assert.deepEqual([reloads, said.length], [1, 1]);
});

test('a stalled poll times out and releases a queued refresh', async () => {
  let expire, calls = 0;
  const v = vm.createContext({
    BRIEF: false, AbortController, setTimeout(fn) { expire = fn; }, clearTimeout() {},
    S: { version: '0.50.1' }, loaded: '', lastOk: 0, signedAs: '', conn() {}, render() {},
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
  for (const name of ['app.js', 'kept.js', 'desk.js', 'pack.js', 'over.js', 'files.js', 'material.js', 'project.js']) {
    const text = source(name), at = [...text.matchAll(/route = (to \|\| )?parseRoute\(\);/g)].map(m => text.slice(Math.max(0, m.index - 130), m.index + 330)).filter(s => /parseRoute\(\);((?!function |addEventListener)[\s\S])*?\bbuild\(\);\s*render\(\);/.test(s));
    assert.ok(at.length, name);
    for (const s of at) assert.match(s, /delete sig\[k\];/, name + ': ' + s.trim());
  }
});
