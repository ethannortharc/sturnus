// Draws what a session's background is on the page, with the own functions of web/app.js, place.js and kept.js, from the state
// the deck made of it, and prints the HTML each of them makes. For tests/sessions.rs: the session's row, its head,
// what stands under its conversation, and the tab 「后台」 as it opens, with a job pulled open, and when nothing runs.
//
// stdin: {"web": the page's folder, "first": /api/state while things run, "after": /api/state when they are over,
//         "back": what /api/back answers (asked for the job "bbuild1")}
// stdout: [[what was drawn, its HTML], …]
'use strict';

const fs = require('fs');
const { line, block, stmt, worldOf } = require('./from_page.js');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const app = read('app.js'), kept = read('kept.js');
const real = [
  line(app, 'const FULL = '), line(app, 'const esc = '), block(app, 'function ago('), line(app, 'const agoT = '), line(app, 'const folder = '),
  line(app, 'let downAt = '), line(app, 'function underPress('), line(app, 'function draw('), stmt(app, 'const I = {'), stmt(app, 'const MARK = {'), line(app, 'const AT_REST = '),
  block(app, 'function mark('), block(app, 'function attention('), block(app, 'function standing('), line(app, 'const titleOf = '),
  line(app, 'const stopLine = '), line(app, 'const asking = '), line(app, 'const tt = '), line(app, 'const t = '), line(app, 'const big = '), line(app, 'const chev = '),
  line(app, 'const kidsOf = '), line(app, 'const kidStop = '), line(app, 'const subsOn = '), line(app, 'const subOn = '), block(app, 'function backOf('), line(app, 'const backN = '), line(app, 'const backOwn = '), block(app, 'function askedPanel('),
  line(app, 'const jobName = '), line(app, 'const jobKind = '), line(app, 'function spanT('), block(app, 'function subLabel('), line(app, 'const subWho = '),
  read('place.js').replace("'use strict';", ''),
  stmt(kept, 'const KV = '), stmt(kept, 'const KI = {'), line(kept, 'const KNEED = '), line(kept, 'Object.assign(KV, { sent:'), line(kept, 'KV.pages = '), block(kept, 'function kPage('),
  line(kept, 'const kSpace = '), line(kept, 'const kOf = '), line(kept, 'const kLive = '), line(kept, 'const kTitle = '), line(kept, 'const kStand = '), line(kept, 'const kHere = '), line(kept, 'const kNarrow = '), line(kept, 'const kInfoOn = '), line(kept, 'const kLone = '),
  line(kept, 'const kHref = '), line(kept, 'const kBy = '), line(kept, 'const kAfter = '), line(kept, 'const kStopLine = '), block(kept, 'function kPast('),
  line(kept, 'const kModelName = '), line(kept, 'const kFast = '), block(kept, 'function kRow('), block(kept, 'function kDrawHead('),
  line(kept, 'const kSpan = '), line(kept, 'const kWorking = '), block(kept, 'function kBackPill('), block(kept, 'function kWorkHtml('),
  block(kept, 'async function kBackLoad('), line(kept, 'const kBackOf = '), line(kept, 'const KHOW = '), line(kept, 'const kHow = '), line(kept, 'const kSegs = '), line(kept, 'const kSince = '),
  block(kept, 'function kJobRow('), line(kept, 'const kSubRow = '), block(kept, 'function kKidRow('), line(kept, 'const KMADE = '), block(kept, 'function kMadeRow('), block(kept, 'function kDrawBack('), line(kept, 'const kSideTabs = '),
].join('\n');

const node = () => ({ innerHTML: '', scrollTop: 0, contains: () => false, querySelector: () => null, querySelectorAll: () => [] });
const nodes = { '#kpHead': node(), '#kpInfo': node() }, out = [], asked = [];
const given = {
  matchMedia: () => ({ matches: false }), sig: {}, EN: {}, LANG: 'zh', S: null, route: { name: 'home' },
  store: { get: (_k, d) => d, set() {} }, window: { addEventListener() {} }, document: { activeElement: null, addEventListener() {} }, $: x => nodes[x] || null, render() {},
  fetch: async url => { asked.push(url); return { json: async () => input.back }; },
  acctChip: () => '', acctSig: () => null, OV: { j: null }, AG: { j: null }, agHeadLine: () => '', agModels: () => [], kProjects: () => [], kPlaceMenu: () => '',
  sayHow: () => 'type', phone: () => false, wordsFill() {}, __in: input, __out: out, __nodes: nodes,  // (what is begun in a field is looked at in place_page.js)
};
const driver = `
__done = (async () => {
  const W = __in, N = __nodes, put = (what, html) => __out.push([LANG + ' · ' + what, String(html)]);
  const fresh = () => { for (const k of Object.keys(sig)) delete sig[k]; };
  for (const lang of ['zh', 'en']) {
    LANG = lang;
    for (const [when, st] of [['first', W.first], ['after', W.after]]) {
      const s = st.sessions.find(x => x.id === 'claude:C-bg'), k = { id: 'k1', kind: 'claude', title: 'A session', folder: '/r', show: '/r', live: s.id, conv: 'C-bg', at: s.at };
      S = { ...st, kept: [k], spaces: [] }; KV.pages.clear(); route = { name: 'session', kept: 'k1', tab: 'chat' }; KV.pane = 'back';
      const tab = what => { fresh(); kDrawBack(k, s, N['#kpInfo']); put(when + ' ' + what, N['#kpInfo'].innerHTML); };
      put(when + ' standing', JSON.stringify([standing(s), backN(s)]));
      put(when + ' row', kRow(k));
      fresh(); kDrawHead(k, s, 'chat'); put(when + ' head', N['#kpHead'].innerHTML);
      put(when + ' pill', kWorkHtml(s));
      tab('tab'); await new Promise(r => setImmediate(r)); await new Promise(r => setImmediate(r)); tab('tab read');
      if (when === 'first') { kBackOf(k).open.add('bbuild1'); await kBackLoad(k, s, true); tab('tab open'); }
      // (a day without a stir: what was left on is said, and is no work going on)
      if (when === 'first') { const x = { ...s, stale: true }; delete x.busy_back; put('left on', JSON.stringify(standing(x)) + kWorkHtml(x)); }
      // (a sub-agent it waited for, cut off with the turn: nothing of it goes on, though it wrote a moment ago)
      if (when === 'after') { const x = { ...s, subs: [{ id: 'a00000009', task: 'Cut off', type: 'w', state: 'working', start: 1, at: Date.now() / 1000 }] }; put('cut off', JSON.stringify([standing(x), backN(x), kBackPill(x)])); }
      // (a row that is gone from the tab is asked for no more, and another conversation begins with nothing of this one's)
      if (when === 'after') { kBackOf(k).open.add('bbuild1'); await kBackLoad(k, s, true); const left = kBackOf(k).open.size, was = kBackOf(k); put('let go', JSON.stringify([left, kBackOf({ ...k, live: 'claude:other' }) === was])); }
    }
    // (what has the keyboard as the tab is drawn again has it after: the output being read, not the row's head)
    for (const part of ['.kb-o', '.kb-c', 'summary']) {
      const st = W.first, s = st.sessions.find(x => x.id === 'claude:C-bg'), k = { id: 'k1', live: s.id, at: s.at }, box = N['#kpInfo'], got = [];
      const job = { hasAttribute: a => a === 'data-kb', getAttribute: () => 'bbuild1', querySelector: q => ({ focus: () => got.push(q) }) };
      const el = { closest: q => q === part ? el : q[0] === '[' ? job : null };
      S = { ...st, kept: [k], spaces: [] }; document.activeElement = el;
      box.contains = x => x === el; box.querySelectorAll = q => q === '[data-kb]' ? [job] : [];
      fresh(); kDrawBack(k, s, box);
      box.contains = () => false; box.querySelectorAll = () => []; document.activeElement = null;
      put('keyboard ' + part, JSON.stringify(got));
    }
    fresh(); kDrawBack({ id: 'k2' }, null, N['#kpInfo']); put('stopped', N['#kpInfo'].innerHTML);
    // (what a session started can be stopped while it runs, but not a thread Codex itself started for another)
    put('kids stopped', JSON.stringify([{ id: 'run', state: 'working' }, { id: 'over', state: 'gone' }, { id: 'thread', state: 'working', sub: 'explorer' }].map(kidStop)));
    // (its turn is over, and it waits for a session it started; seven it started in all, one of them away from the list
    // of those that run)
    { const st = W.after, was = st.sessions.find(x => x.id === 'claude:C-bg'), now = Date.now() / 1000;
      const s = { ...was, busy_back: true, awaits: ['m2'] }, k = { id: 'k1', kind: 'claude', title: 'A session', folder: '/r', show: '/r', live: s.id, conv: 'C-bg', at: s.at };
      const made = (n, how) => ({ id: 'm' + n, kind: n % 2 ? 'codex' : 'claude', title: 'Made ' + n + ' <b>it</b>', folder: '/r', show: '/r', live: n === 2 ? 'claude:M2' : '', at: now, by: { name: 'x', kept: 'k1', at: now - n * 3600, how } });
      const all = [made(1, 'own'), made(2, 'answer'), made(3, 'pass'), made(4, 'answer'), made(5, 'later-word'), made(6, 'answer'), made(7, 'answer'), { ...made(8, 'answer'), by: { name: 'x', kept: 'k9', at: now } }];
      S = { ...st, sessions: [...st.sessions.filter(x => x.id !== s.id), s, { ...was, id: 'claude:M2', title: 'Made 2 <b>it</b>', state: 'working' }], kept: [k, ...all], spaces: [] }; KV.pages.clear(); route = { name: 'session', kept: 'k1', tab: 'chat' };
      const tab = (what, of = s) => { fresh(); kDrawBack(k, of, N['#kpInfo']); put('waits ' + what, N['#kpInfo'].innerHTML); };
      put('waits standing', JSON.stringify([standing(s), backN(s), backOwn(s)])); put('waits pill', kWorkHtml(s)); put('waits phone', askedPanel(s)); put('waits phone not', askedPanel(was)); fresh(); kDrawHead(k, s, 'chat'); put('waits head', N['#kpHead'].innerHTML);
      tab('tab'); kBackOf(k).made = true; tab('all'); kBackOf(k).made = false;
      // (one it waits for that the record did not know this session yet when it asked for: counted, so in the list too)
      { const m2 = all[1], by = m2.by; m2.by = { ...by, kept: '' }; tab('unknown asker'); m2.by = by; }
      const more = { ...s, jobs: W.first.sessions.find(x => x.id === 'claude:C-bg').jobs }; put('waits and runs pill', kWorkHtml(more)); tab('and runs', more); put('waits and runs count', JSON.stringify([backN(more), backOwn(more)]));
      const rest = { ...was }; tab('not', rest); put('waits not standing', JSON.stringify([standing(rest), backN(rest)])); tab('stopped', null);
      KV.pane = 'info'; }
  }
})();
`;
given.__text = "'use strict';\n" + real + '\n' + driver;
const world = worldOf(given);
new Function('w', 'with (w) { eval(__text); }')(world);
given.__done.then(() => console.log(JSON.stringify([...out, ['asked', JSON.stringify(asked)]])), e => { console.error(e && e.stack || e); process.exit(1); });
