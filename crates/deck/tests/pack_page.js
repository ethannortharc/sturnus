// Draws a project's package pages with web/pack.js's own functions and the overview with web/over.js's, from what the
// deck answered, and prints the HTML each of them makes. For tests/package.rs: no text of a package, no name of git's
// and no name of a file may reach a page as markup.
//
// stdin: {"web": the page's folder, "views": [what GET /api/pack answered, …], "list": what GET /api/packs answered,
//         "over": what GET /api/overview answered ("over_held", "over_off": with every project held, with packages
//         off), "files": {matter: the `files` of GET /api/overview?files=…}}
// (a view may come as the deck gives it at several moments: behind or level, updating, failed, parts not sure of)
// stdout: [[what was drawn, its HTML], …]
//
// pack.js and over.js are run whole, one after the other as the browser runs them, with the page's own `esc` and the
// desk's own small helpers (taken out of app.js and desk.js by their first words); the rest of what they name is
// given here, and a name they use that is not given is an error, so that nothing is drawn by a stand-in without this
// file saying so.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const line = (src, begins) => {
  const l = src.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
const app = read('app.js'), desk = read('desk.js');
const real = [line(app, 'const esc = '), line(desk, 'const dkMatter = '), line(desk, 'const dkHref = '), line(desk, 'const dkChip = '), line(desk, 'const dkDot = '), line(desk, 'const DKX = ')].join('\n');

const out = [], drawn = {};
// (an element of the page: what is put into it is kept)
const el = id => ({ dataset: {}, set innerHTML(h) { drawn[id] = h; }, get innerHTML() { return drawn[id] || ''; }, contains: () => false, querySelectorAll: () => [], querySelector: () => null });
const given = {
  window: { parseRoute: () => ({ name: '' }), build() {}, render() {} },
  // (what the page listens for is kept, so that the test can press where a person would)
  document: { addEventListener(on, fn) { (given.__on[on] = given.__on[on] || []).push(fn); }, hidden: true, activeElement: null },
  location: { hash: '' },
  S: {}, KV: { go: '', place: false }, DK: { d: { cards: [] }, m: {} }, DKP: [], DKC: {}, LANG: 'zh',
  DI: { x: '<svg class="i-x"></svg>', again: '<svg class="i-again"></svg>' },   // (the desk's drawn signs: two are used)
  route: { name: 'pack', id: '', tab: 'over', sel: '' },
  tt: (zh, en) => (given.LANG === 'en' ? en : zh),
  $: sel => (sel === '#ov' ? el('ov') : sel === '#pkApiT' ? el('api') : null),
  store: { get: (k, d) => d, set() {} }, phone: () => false, underPress: () => false,
  dkFrame: body => body, dkOwn: () => '', dkOn: () => false, dkLoad() {}, dkGet: async () => null,
  toast(text) { given.__told.push(String(text)); }, api: async () => ({}), parseRoute: () => ({ name: '' }), build() {}, render() {},
  toClipboard: async () => true, dkPutFor(to, text) { given.__said.push([to, text]); }, dkLoadM() {}, __said: [],  // (what the line does with it: place_page.js)
  dkV: id => { const { v } = given.DK.m[id] || {}; return v && v.id === id ? v : null; },
  __in: input, __out: out, __drawn: drawn, __on: {}, __told: [], __pending: [],
};
const world = new Proxy(given, {
  has: (t, k) => typeof k === 'string' && !(k in globalThis),
  get: (t, k) => {
    if (k === Symbol.unscopables) return undefined;
    if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
    return t[k];
  },
});

const driver = `
for (const lang of ['zh', 'en']) {
  LANG = lang;
  for (const v of __in.views) {
    const id = v.matter.id, put = (what, html) => __out.push([lang + ' · ' + what, String(html)]);
    route = { name: 'pack', id, tab: 'over', sel: '' };
    PK.m[id] = { v, at: 0, busy: false, none: false };
    DK.d = { cards: [{ id, title: v.matter.title }] };
    const card = DKC.pack(id);
    put('card title', esc(card.title)); put('card', card.html()); put('crumb', esc(pkCrumb()));
    if (!v.pack) { put('empty', pkEmpty(v)); put('brief none', pkBrief(id, true)); continue; }
    const m = pkM(id);
    put('head', pkHead(v, m));
    // (the matter's own open work, which the life page counts beside the package's issues)
    DK.m[id] = { v: { id, open: [{ id: 'w1' }, { id: 'w2' }] } };
    for (const [tab, fn] of [['over', pkOver], ['arch', pkArch], ['api', pkApi], ['run', pkRun], ['trace', pkTrace], ['life', pkLife]]) { route.tab = tab; put(tab, fn(v, m)); }
    // (the table of interfaces: all of them, one form of them, and what a word typed finds)
    route.tab = 'api';
    for (const [form, q] of [['', ''], ['http', ''], ['', 'api'], ['', 'no such interface anywhere']]) { PK.form = form; PK.q = q; put('api table ' + form + '/' + q, pkApiTable(v, m)); }
    PK.form = ''; PK.q = '';
    put('side', pkSideHome(v, m));
    for (const p of v.pack.parts || []) put('part ' + p.id, pkSidePart(p, v, m));
    for (const f of v.pack.flows || []) { put('flow ' + f.id, pkSideFlow(f, m)); put('calls ' + f.id, pkSeq(f, m)); }
    // (something picked on the long pages: a deployment or a guide, each a row that is opened by its address and
    // says the rest of itself only then; an issue)
    route.tab = 'run';
    for (const x of v.pack.deploys || []) { route.sel = x.id; put('run at ' + x.id, pkRun(v, m)); }
    for (const x of v.pack.guides || []) { route.sel = pkGuideAt(x.id); put('run at ' + x.id, pkRun(v, m)); }
    route.tab = 'life';
    for (const x of v.pack.issues || []) { route.sel = x.id; put('issue ' + x.id, pkIssues(v, m)); }
    route.sel = '';
    put('keep', pkKeep(v, m));
    // (on the matter's own page and card)
    put('brief', pkBrief(id, true)); put('brief sig', esc(JSON.stringify(pkSig(id))));
    PK.list = __in.list; put('line', pkLine({ id })); put('line sig', esc(JSON.stringify(pkLineSig(id))));
    __said.length = 0; pkReread(); for (const t of __said) put('reread', esc(t));
    for (const [k, xs] of [['n', v.pack.needs], ['f', v.pack.features], ['p', v.pack.parts]]) for (const x of xs || []) put('trace ' + k + ':' + x.id, pkTraceSay(v, m, k + ':' + x.id));
    // (a row picked on the page of needs and features: the page drawn with it open where it stands)
    route.tab = 'trace';
    for (const [k, xs] of [['n', v.pack.needs], ['f', v.pack.features], ['p', v.pack.parts]]) for (const x of (xs || []).slice(0, 2)) { route.sel = x.id; put('trace at ' + k + ':' + x.id, pkTrace(v, m)); }
    route.sel = '';
    route.tab = 'life';
    put('retire', pkRetire(v, m));
    // (what git was too slow to say in full, and a folder that cannot be read)
    const late = Object.assign({}, v, { facts: Object.assign({}, v.facts, { late: true, works: [] }) });
    put('life late', pkLife(late, m)); put('retire late', pkRetire(late, m));
    // (a worktree it went through only a part of, and one whose folder is not there any more)
    const work = (name, more) => Object.assign({ path: '/r/' + name, branch: name, head: 'abc1234', dirty: 0, main: false }, more);
    const part = Object.assign({}, v, { facts: Object.assign({}, v.facts, { there: true, late: false, works: [work('main', { main: true }), work('half', { dirty: 2, unsure: true }), work('lost', { gone: true })] }) });
    put('life part', pkLife(part, m)); put('retire part', pkRetire(part, m));
    put('life gone', pkLife(Object.assign({}, v, { facts: { root: v.facts.root, there: false } }), m));
    for (const e of v.events || []) put('event', esc(pkEventSay(e)));
  }
  // (a project held, and packages switched off, as the deck itself answers then: its page of life, and the list
  // gone through before it is retired)
  __in.quiet.forEach((v, i) => {
    const id = v.matter.id;
    route = { name: 'pack', id, tab: 'life', sel: '' };
    PK.m[id] = { v, at: 0, busy: false, none: false };
    const m = pkM(id);
    __out.push([lang + ' · life quiet ' + i, String(pkLife(v, m))]);
    __out.push([lang + ' · retire quiet ' + i, String(pkRetire(v, m))]);
  });
  // (the overview, as the page draws it: every row opened, every folder's files read, the rest unfolded; then with
  // each of the strip's facts pulled, a project held, and packages switched off)
  const over = (what, j) => { OV.j = j; OV.sig = ''; ovDraw(); __out.push([lang + ' · overview' + what, String(__drawn.ov || '')]); };
  route = { name: 'over' };
  OV.open = new Set(__in.over.rows.map(r => r.id)); OV.rest = true; OV.filter = ''; OV.files = {};
  for (const [id, f] of Object.entries(__in.files)) OV.files[id] = { v: f, at: Date.now(), busy: false, none: !f };
  over('', __in.over);
  for (const f of OV_FACTS) { OV.filter = f[0]; over(' only ' + f[0], __in.over); }
  OV.filter = '';
  // (every project held, and packages switched off: as the deck itself answers then)
  over(' held', __in.over_held); over(' off', __in.over_off);
  // (where a matter stands, in the desk's own three words (Matters::stand in the matters' record: a session of it asks the person, one is at
  // work, one has done a turn), on the deck's own rows; and the rows of an answer for which git was not waited for)
  over(' at work', Object.assign({}, __in.over, { rows: __in.over.rows.map((r, i) => Object.assign({}, r, { st: ['you', 'go', 'done'][i % 3] })) }));
  over(' late', Object.assign({}, __in.over, { late: true, rows: __in.over.rows.map(r => Object.assign({}, r, { late: true, git: null, files: null, pack: r.pack && Object.assign({}, r.pack, { behind: null, late: true }) })) }));
  OV.span = 7; over(' week', __in.over); OV.span = 30;
  // (every row in the folded list, each with how it is sorted, one of them by the person's word; a row whose tag
  // git did not name; and a folder whose files could not all be looked at, none of those looked at being there)
  over(' old', Object.assign({}, __in.over, { rows: __in.over.rows.map((r, i) => Object.assign({}, r, { under: false, sort_by: i % 2 ? 'you' : r.sort_by })) }));
  over(' no tag', Object.assign({}, __in.over, { rows: __in.over.rows.map(r => Object.assign({}, r, { git: r.git && r.git.there ? Object.assign({}, r.git, { tag: null, since_tag: null, version: '', dirty: 0, ahead: 0, upstream: true, gone: false }) : r.git })) }));
  const whole = OV.files;
  OV.files = {};
  const cutAs = (seen, found) => {
    for (const [id, f] of Object.entries(__in.files)) OV.files[id] = { v: Object.assign({}, f, { list: [], recent: [], more: f.n, cut: true, late: true, seen, found }), at: Date.now(), busy: false, none: false };
    return Object.assign({}, __in.over, { rows: __in.over.rows.map(r => Object.assign({}, r, { files: r.files && Object.assign({}, r.files, { recent: [], cut: true, late: true, seen, found }) })) });
  };
  // (some looked at, none of them there; none looked at for want of time; and those looked at all pictures, which
  // are there and are not named as the newest)
  over(' cut', cutAs(3, 0));
  over(' cut unread', cutAs(0, 0));
  over(' cut pictures', cutAs(2, 2));
  OV.files = whole;
}
// (what the person does on one page holds on the other at once; words in the line that were not sent stay whose
// they were; and a reading that never ends is given up)
__pending.push((async () => {
  LANG = 'zh'; route = { name: 'over' };
  const fresh = () => JSON.parse(JSON.stringify(__in.over)), pick = j => j.rows.find(x => x.folder && x.git && x.git.there && !x.held);
  let j = fresh(), r = pick(j);
  OV.j = j; OV.files = { [r.id]: { v: {}, at: Date.now() } };
  PK.m = { [r.id]: { v: { held: false }, at: Date.now() }, other: { v: {}, at: Date.now() } };
  api = async (what, body) => ({ ok: true, id: body.id, held: body.on });
  await ovAct({ do: 'hold', id: r.id, on: true });
  __out.push(['act · hold from the overview', JSON.stringify({ held: r.held, git: r.git, files: r.files, there: r.there, behind: r.pack ? r.pack.behind : null, cached: Object.keys(PK.m), details: Object.keys(OV.files) })]);
  j = fresh(); r = pick(j); OV.j = j; OV.at = Date.now();
  PK.onAct({ do: 'hold', id: r.id, on: true }, { ok: true, id: r.id, held: true });
  __out.push(['act · hold from the package', JSON.stringify({ held: r.held, git: r.git, there: r.there, at: OV.at })]);
  const press = id => { for (const h of __on.click || []) h({ target: { closest: s => (s === '[data-ov-write]' ? { dataset: { ovWrite: id } } : null) } }); };
  j = fresh(); r = pick(j); OV.j = j; route = { name: 'over' };
  __said.length = 0; press(r.id);
  __out.push(['act · words put', JSON.stringify({ to: __said.map(x => x[0] === r.id), what: __said.map(x => x[1].includes('amail pack format')) })]);
  // ---- what the third review found ----
  // (a hold acknowledged on the package's own page: nothing read before is shown there, nor on the desk's card,
  // and a step is not said to be under way on the word of an answer of before)
  const id3 = r.id;
  route = { name: 'pack', id: id3, tab: 'life', sel: '' };
  PK.m = { [id3]: { v: { held: false, facts: { works: [] }, behind: { known: true, commits: 2 }, auto: { state: 'running', mode: 'each' } }, at: Date.now() } };
  PK.list = { on: true, rows: [{ id: id3, has: true, behind: 3, version: '1.2', held: false }, { id: 'other', has: true, behind: 1, version: '2.0', held: false }] };
  api = async (what, body) => ({ ok: true, id: body.id, held: body.on });
  await pkAct({ do: 'hold', id: id3, on: true });
  const v3 = PK.m[id3].v, l3 = PK.list.rows;
  __out.push(['act · hold on the package page', JSON.stringify({ held: v3.held, facts: v3.facts, behind: v3.behind, state: v3.auto.state, line: [l3[0].behind, l3[0].version, l3[0].held], other: l3[1].behind })]);
  // (packages switched off from the overview, the answer coming when a package's page is the one in sight: that
  // page is drawn again and holds nothing of before, and the desk's cards say nothing read either)
  let drawnN = 0;
  render = () => { drawnN++; }; dkOn = () => true;
  OV.j = fresh(); route = { name: 'pack', id: id3, tab: 'life', sel: '' };
  PK.m = { [id3]: { v: { held: false, facts: {} }, at: Date.now() } };
  PK.list = { on: true, rows: [{ id: id3, has: true, behind: 3, version: '1.2', held: false }] };
  api = async () => ({ ok: true, on: false });
  await ovAct({ do: 'switch', on: false });
  __out.push(['act · off seen from a package page', JSON.stringify({ cached: Object.keys(PK.m).length, drawn: drawnN > 0, list: [PK.list.on, PK.list.rows[0].behind, PK.list.rows[0].version] })]);
  dkOn = () => false; render = () => {};
  // (an action the deck never answers is given up: its control is free again)
  PK.wait = 30; api = (_what, _body, most) => new Promise((_, no) => setTimeout(() => no(new Error('sturnus 服务没有回应')), most * 1000)); __told.length = 0;
  const lost = await pkAct({ do: 'update', id: id3 });
  __out.push(['act · no answer', JSON.stringify({ ok: lost.ok, told: __told.length, going: [...(PK.going || new Map()).keys()].filter(k => k.startsWith('update|')).length })]);
  PK.wait = 0;
  // (the folded list's control for a row's sort is the same control before and after it is pressed)
  const ctl = to => ({ dataset: { ovSort: 'm-x', to }, classList: { contains: n => ['ov-lnk', 'q'].includes(n) } });
  __out.push(['focus · folded sort', String(ovKey(ctl('other')) === ovKey(ctl('')))]);
  fetch = (url, o) => new Promise((yes, no) => o.signal.addEventListener('abort', () => no(new Error('given up'))));
  let said = 'answered';
  try { await pkRead('/never', 30); } catch (e) { said = e.message; }
  __out.push(['read · given up', said]);
})());
`;
// (in the page the scripts share one set of names; here pack.js and what drives it are one text, and every name in it
// that is not the language's own is looked for in what is given above)
// (strict, as pack.js is: its functions are then names of this text's own, found before what is given)
given.__text = "'use strict';\n" + real + '\n' + read('pack.js') + '\n' + read('over.js') + '\n' + driver;
with (world) { eval(__text); }
Promise.all(given.__pending).then(() => console.log(JSON.stringify(out)), e => { console.error(e); process.exit(1); });
