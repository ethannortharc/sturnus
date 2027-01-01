// Draws the sessions of a workspace by project, and a session's project and its other agent's panel, with the own
// functions of web/kept.js and web/place.js, from what the deck answered, and prints the HTML each of them makes. For
// tests/kept.rs: the list arranged by matter as the server's rows say (a line only where two or more of the list are on
// one), its folding and its cut, the workspace page's projects, the line of where a session is and the lists of each of
// its parts, the panel's "goes on from", the line with an undo after a placing; and no matter title or session title
// reaching the page as markup.
//
// stdin: {"web": the page's folder, "space": the workspace's id, "first": {"kept", "spaces", "sessions"}: the rows of
//         /api/state as the deck made them (kept_view's list and workspaces, and the rows that run the sessions),
//         "pinned": the same after two sessions were pinned, "archived": an archived session's row (kept_row),
//         "ids": {a short name: a session's id}, "mids": {a short name: a matter's id}}
// stdout: [[what was drawn, its HTML], …]
//
// The page's functions are taken out of app.js and kept.js by their first words, as the browser has them after those
// scripts ran (place.js is there as it is); the rest of what they name is given here, and a name they use that is not
// given is an error, so that nothing is drawn by a stand-in without this file saying so.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const { line, block, stmt, worldOf } = require('./from_page.js');
const app = read('app.js'), kept = read('kept.js');
const real = [
  // (app.js: the small things the list is drawn with)
  line(app, 'const FULL = '), line(app, 'const esc = '), line(app, 'const home = '), block(app, 'function ago('), line(app, 'const folder = '),
  line(app, 'let downAt = '), line(app, 'function underPress('), line(app, 'function draw('), stmt(app, 'const I = {'), stmt(app, 'const MARK = {'), line(app, 'const AT_REST = '),
  block(app, 'function mark('), block(app, 'function attention('), block(app, 'function standing('),
  line(app, 'const stopLine = '), line(app, 'const asking = '), block(app, 'function needOf('), line(app, 'const wsOf = '), line(app, 'const tt = '),
  line(app, 'const t = '), line(app, 'const big = '), line(app, 'const SIDE_RANK = '), line(app, 'const chev = '),
  line(app, 'const kidsOf = '), line(app, 'const subOn = '), block(app, 'function backOf('), line(app, 'const backN = '), line(app, 'const taskOpen = '), line(app, 'const TASKX = '), block(app, 'function sayBeside('),
  read('place.js').replace("'use strict';", ''),
  // (kept.js: what the person's choices are kept in, and the list, a session's head, foot and side, a workspace's page)
  stmt(kept, 'const KV = '), line(kept, 'KV.shut = '), line(kept, 'KV.mshut = '), line(kept, 'KV.mopen = '), line(kept, 'KV.mold = '), line(kept, 'const KNEED = '),
  line(kept, 'const KGROUP = '), line(kept, 'const KSORT = '), line(kept, 'KV.sort = '), line(kept, 'KV.arr = '),
  line(kept, 'Object.assign(KV, { sent:'), stmt(kept, 'const KI = {'), line(kept, 'KV.pages = '), block(kept, 'function kPage('),
  line(kept, 'const kSpace = '), line(kept, 'const kOf = '), line(kept, 'const kLive = '), line(kept, 'const kTitle = '),
  line(kept, 'const kStand = '), line(kept, 'const kHere = '), line(kept, 'const kNarrow = '), line(kept, 'const kInfoOn = '), line(kept, 'const kLone = '), line(kept, 'const kHref = '), line(kept, 'const kNewHref = '), line(kept, 'const kBy = '), line(kept, 'const kAfter = '),
  block(kept, 'function kLined('), block(kept, 'function kTogether('), block(kept, 'function kProjects('), block(kept, 'function kUndo('),
  block(kept, 'async function kPlace('), line(kept, 'const kAt = '), line(kept, 'const KREST = '), line(kept, 'const kBusy = '), line(kept, 'const kStirred = '), line(kept, 'const kRested = '), block(kept, 'const kBand = '), line(kept, 'const kNear = '), line(kept, 'const kHeld = '), line(kept, 'const kOrder = '),
  stmt(kept, 'const kSorter = '), line(kept, 'const kOld = '), line(kept, 'const kMShut = '), line(kept, 'const kTucked = '), line(kept, 'const kNewest = '), line(kept, 'const kInside = '), line(kept, 'const kScopes = '), line(kept, 'const kDo = '),
  line(kept, 'const kStopLine = '), block(kept, 'function kRow('), block(kept, 'function kGroup('), line(kept, 'const kGoHref = '),
  block(kept, 'function kGoWays('), line(kept, 'const kGoSay = '), line(kept, 'const kGoHtml = '), block(kept, 'function kParts('),
  line(kept, 'const kAbbr = '), line(kept, 'const kSideList = '), line(kept, 'const kFront = '), block(kept, 'function kSideHold('), block(kept, 'function kSidePut('),
  line(kept, 'const kNamed = '), block(kept, 'function kChips('), block(kept, 'function kInMenu('), block(kept, 'function kDrawSide('), block(kept, 'function kPast('), line(kept, 'const kModelName = '), line(kept, 'const kFast = '),
  block(kept, 'function kPlaceMenu('), block(kept, 'function kDrawHead('), block(kept, 'function kDrawFoot('),
  line(kept, 'const kSideTabs = '), block(kept, 'function kDrawInfo('), block(kept, 'function kGoLabel('),
  block(kept, 'function kDrawSpace('), block(kept, 'function kLine('), block(kept, 'function kDrawAll('),
].join('\n');

// (where the page writes what it draws, and the line it puts up after a placing: the last of them is kept here)
const node = () => ({ innerHTML: '', classList: { toggle() {} }, contains: () => false, querySelector: () => null });
const nodes = { '#ks': node(), '#kpHead': node(), '#kpFoot': node(), '#kpInfo': node(), '#spHead': node(), '#spBody': node(),
  '#allSub': node(), '#allShow': node(), '#allList': node() };
const toasts = [];
nodes['#toasts'] = { appendChild: el => toasts.push(el) };
const out = [], calls = [];
const given = {
  window: { addEventListener() {} }, matchMedia: () => ({ matches: false }), location: { hash: '' }, sig: {}, EN: {}, LANG: 'zh', S: null, route: { name: 'home' },
  lastOk: Date.now(), sideOff: false, phone: () => false,
  // (no page that is open for one time only: brief.js; whole_page.js has it)
  BRIEF: false, briefHtml: () => '', briefIcon: () => '',
  // (how safe this visit is: check_page.js)
  CK: { bad: false }, ckLive: () => '',
  store: { get: (_k, d) => d, set() {} },
  document: {
    activeElement: null, addEventListener() {}, visibilityState: 'visible', documentElement: { dataset: { theme: 'light' } },
    createElement: () => {
      const el = { className: '', innerHTML: '', style: {}, remove() { el.gone = true; } };
      const button = { addEventListener: (_what, fn) => { el.undo = fn; } };
      el.querySelector = sel => (sel === 'button' ? button : null);
      return el;
    },
  },
  $: sel => nodes[sel] || null,
  // (the deck: every call written down, each answered as done)
  api: async (what, body) => { calls.push([what, body]); return { ok: true }; },
  load: async () => {}, toast() {}, render() {}, setTimeout: () => 0,
  // (the parts of the page this test does not draw: the agents' accounts and limits)
  kAgentsTop: () => null, kAgents: () => [], acctRing: () => '', acctName: () => '', acctChip: () => '', acctSig: () => null,
  kAcct: () => null,
  // (what the overview has read of each project, and what agents.js says in a session's head: neither read here)
  OV: { j: null }, ovLoad() {}, DKPLUG: { tabs: [], chips: [] }, AG: { j: null }, agHeadLine: () => '', agModels: () => [], agTyped: () => true,
  stayPut: (at, fn) => fn(), wordsFill() {},  // (nothing scrolls here, nor is anything written: place_page.js)
  // (the page of every session reads the list again from the deck: here it draws the rows it has)
  kAll: () => {},
  __in: input, __out: out, __calls: calls, __toasts: toasts, __nodes: nodes,
};
const world = worldOf(given);

const driver = `
__done = (async () => {
  const W = __in, N = __nodes, ids = W.ids, mids = W.mids;
  const put = (what, html) => __out.push([LANG + ' · ' + what, String(html)]);
  const fresh = () => { for (const k of Object.keys(sig)) delete sig[k]; };
  const onto = x => { S = { ...x, launch: { claude: 'claude', codex: 'codex' }, projects: {}, workspaces: [], tasks: [], boards: {}, version: '0' }; fresh(); };
  const side = what => { fresh(); kDrawSide(); put('side ' + what, N['#ks'].innerHTML); };
  const one = id => S.kept.find(k => k.id === id);
  for (const lang of ['zh', 'en']) {
    LANG = lang;
    onto(W.first);
    // (the sidebar by workspace: as it opens, opened out, and with a project folded shut)
    KV.view = 'space'; route = { name: 'home' };
    side('space');
    KV.open.add(W.space); side('space open');
    KV.mshut.add(W.space + '|' + mids.app); side('space open app shut'); KV.open.delete(W.space);
    route = { name: 'session', kept: ids.s4, tab: 'chat' }; side('space app shut at s4');
    route = { name: 'home' }; side('space app shut');
    KV.mshut.clear();
    // (a project's pages, brought out under its line)
    KV.go = W.space + '|' + mids.app; side('space app pages'); KV.go = '';
    // (a folded project behind the cut: one of what "N more" brings up. And the latest of a project's sessions pinned,
    // so not under its line: the line's + still goes on from it)
    KV.mshut.add(W.space + '|' + mids.tools); side('space tools shut'); KV.mshut.clear();
    S.kept = S.kept.map(k => k.id === ids.d ? { ...k, pinned: 1 } : k); side('space top pinned'); onto(W.first);
    // (grouped another way, or as one list: by matter nowhere)
    for (const v of ['state', 'kind', 'day', 'flat']) { KV.view = v; KV.open.add('~st:stopped'); side('view ' + v); }
    KV.view = 'space'; KV.open.clear();
    // (most of the project's sessions, and all of another's, did nothing for nine days: behind a line, and folded)
    const days = [ids.s1, ids.s4, ids.p, ids.t1, ids.t2];
    const old = () => { onto(W.first); S.kept = S.kept.map(k => (days.includes(k.id) ? { ...k, at: k.at - 9 * 86400 } : k)); };
    old(); side('days');
    KV.mold.add(W.space + '|' + mids.app); KV.mopen.add(W.space + '|' + mids.tools); side('days brought out');
    KV.mold.clear(); route = { name: 'session', kept: ids.s4, tab: 'chat' }; KV.mopen.clear(); side('days at s4');
    route = { name: 'home' }; KV.mopen.add(W.space + '|' + mids.app); side('days opened before');
    KV.mopen.clear();
    onto(W.pinned);
    KV.open.add(W.space); side('pinned'); KV.open.clear();
    onto(W.first);
    // (the workspace's own page: a line a project, and one of them and those on none brought out)
    route = { name: 'space', key: W.space, tab: 'projects' };
    const page = what => { fresh(); kDrawSpace(); put(what, N['#spHead'].innerHTML + N['#spBody'].innerHTML); };
    page('space page');
    PL.open.add(mids.app); PL.open.add('~' + W.space); page('space page open'); PL.open.clear();
    PL.way = 'space'; page('space page others'); PL.way = '';
    // (the page of every session: each row says its project, in one list with no project's line over any)
    route = { name: 'all' }; fresh(); kDrawAll(); put('all page', N['#allList'].innerHTML);
    // (a session's head: with each of the lists of its line, and the one of which project it belongs to)
    for (const [name, id] of Object.entries(ids)) {
      const k = one(id) || (id === W.archived.id ? W.archived : null);
      if (!k) throw new Error('no row for ' + name);
      route = { name: 'session', kept: id, tab: 'chat' };
      for (const [say, way, place] of [['', '', false], ['space ', 'space', false], ['project ', 'project', false], ['session ', 'session', false], ['menu ', 'project', true]]) {
        PL.way = way; KV.place = place; fresh(); kDrawHead(k, kLive(k), 'chat'); put('head ' + say + name, N['#kpHead'].innerHTML);
      }
      PL.way = ''; KV.place = false;
    }
    // (beside the words of a session: the way to another session that goes on from it)
    KV.full[W.archived.id] = { kept: W.archived };
    for (const name of ['w0', 's1', 'x']) { route = { name: 'session', kept: ids[name], tab: 'chat' }; put('beside ' + name, sayBeside()); }
    // (the panel for another agent: of a session that runs, and of one that is stopped)
    for (const name of ['w0', 's1']) {
      const k = one(ids[name]);
      route = { name: 'session', kept: k.id, tab: 'chat' };
      kPage(k.id).hand = { kind: '', note: '', busy: false, beside: !!kLive(k) };
      fresh(); kDrawFoot(k, kLive(k), 'chat'); put('foot ' + name, N['#kpFoot'].innerHTML);
      kPage(k.id).hand = null;
    }
    // (the side panel of the session that goes on from another)
    route = { name: 'session', kept: ids.d, tab: 'chat' }; fresh(); kDrawInfo(one(ids.d), null); put('info d', N['#kpInfo'].innerHTML);
    // (a session placed by the person's word, the line that says so, and its way back)
    for (const [name, to] of [['s2', mids.app], ['p', mids.lib]]) {
      __calls.length = 0; __toasts.length = 0;
      await kPlace(one(ids[name]), to);
      const el = __toasts[__toasts.length - 1];
      put('undo ' + name, el ? el.innerHTML : '');
      if (el) { el.undo(); await new Promise(r => setImmediate(r)); }
      put('calls ' + name, JSON.stringify(__calls));
    }
  }
})();
`;
given.__text = "'use strict';\n" + real + '\n' + driver;
with (world) { eval(__text); }
given.__done.then(() => console.log(JSON.stringify(out)), e => { console.error(e && e.stack || e); process.exit(1); });
