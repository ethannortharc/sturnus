// Draws publish's page (its three views, every piece open with each version's panel, the forms, the line on a
// matter's page) with crates/publish/web/publish.js's own functions, from what the deck answered, and prints the HTML
// each makes. For tests/page.rs: nothing a file, a session, a model or a platform said (titles, texts, names, notes,
// faults, a platform file's words) may reach the page as markup, nor as "[object Object]", and what is drawn is the
// deck's own answer in its real shape. Then the same with an answer whose texts are of another kind or are markup
// where a number is looked for (`hostile`): none of it may reach the page as markup either.
//
// stdin: {"web": the page's folder, "publish_js": the plugin's script, "answer": what GET /api/publish answered,
//         "files": {matter: what GET /api/publish?files= answered}, "matter": the matter's id,
//         "count": texts to be counted as the page counts them,
//         "track": what GET /api/publish?track=1 answered (跟踪's own answer), "lots": older lots (?before=), and for
//         the case of pieces left out: "old" (a project whose pieces were all left out of "answer") and "answers"
//         (what the deck answers each address the page asks)}
// stdout: [[what was drawn, its HTML], …], and ["count", [[as the person reads it, as X counts it], …]] first when asked;
//         with "old": what each view says of what was left out ("left · …"), ["asked", the addresses the page
//         asked for, in order], and ["sent", what the page's own handlers sent for a click on 「不对」 and a saved
//         account line] last
//
// publish.js is run whole, as the browser runs it after the page's own scripts, with the page's own esc, ago and the
// workflows page's dkWfTxt and dkSee from desk.js; the rest of what it names is given here, and a name it uses that is
// not given is an error, so that nothing is drawn by a stand-in without this file saying so.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const line = (src, begins) => {
  const l = src.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
const block = (src, begins) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  const j = ls.findIndex((l, k) => k > i && l === '}');
  return ls.slice(i, j + 1).join('\n');
};
const app = read('app.js'), desk = read('desk.js');
const real = [
  line(app, 'const esc = '), block(app, 'function ago('), line(app, 'const agoT = '),
  line(desk, 'const DKPLUG = '), line(desk, 'const dkHref = '), line(desk, 'const dkWfTxt = '),
  line(desk, 'const DKUNSEEN = '), line(desk, 'const dkSee = '),
].join('\n');

const out = [];
const kept = {};
const given = {
  window: { parseRoute: () => ({ name: '' }), build() {}, render() {}, dkCrumb: () => '' },
  document: { addEventListener(t, f) { (given.__on[t] = given.__on[t] || []).push(f); }, hidden: true, activeElement: null, getElementById: () => null },
  location: { hash: '' },
  store: { get: (k, d) => (k in kept ? kept[k] : d), set: (k, v) => { kept[k] = v; } },
  S: { sessions: [] }, DK: { surf: { piles: [] } }, DKP: [], DKX: { brief: () => '', briefSig: () => 0 }, LANG: 'zh', EN: {},
  route: { name: 'publish', view: 'content', m: '' },
  tt: (zh, en) => (given.LANG === 'en' ? en : zh),
  t: (zh, more) => (more ? zh.replace(/\{(\w+)\}/g, (_, k) => more[k]) : zh),
  dkGet: async u => { given.__asked.push(u); const a = given.__in.answers; return a && Object.prototype.hasOwnProperty.call(a, u) ? JSON.parse(JSON.stringify(a[u])) : null; },
  dkOn: () => false, dkPlugged() {}, toast() {}, render() {}, build() {}, phone: () => false,
  dkK: id => `#/k/${encodeURIComponent(id)}`, api: async (name, body) => { given.__sent.push([name, body]); return { ok: true }; }, $: () => null, dkFrame: b => b,
  __in: input, __out: out, __asked: [], __wait: null, __on: {}, __sent: [],
};
const world = new Proxy(given, {
  has: (t, k) => typeof k === 'string' && !(k in globalThis),
  get: (t, k) => {
    if (k === Symbol.unscopables) return undefined;
    if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
    return t[k];
  },
  set: (t, k, v) => { t[k] = v; return true; },
});

const driver = `
// What a file or a session could make the deck say, were it to pass it on as it is (it does not: tests/page.rs):
// markup in every text it has, a table where a text is looked for, markup where a number is.
const M = '<xss a="1">&', IMG = '<img src=x onerror=alert(1)>';
const TEXTS = ['title', 'say', 'text', 'summary', 'where', 'name', 'name_zh', 'voice', 'fill', 'about', 'about_zh', 'what',
  'what_zh', 'matter_title', 'note', 'fault', 'by', 'url', 'compose', 'path', 'account', 'lang', 'kind', 'for', 'for_zh', 'how',
  'how_zh', 'takes_line', 'format', 'piece_title', 'link'];
const NUMS = ['most', 'least', 'posts', 'value', 'change', 'at', 'made', 'looked', 'used_at', 'set_at', 'left_out', 'all_pieces',
  'all_posts', 'pieces', 'posts_left_out', 'stars_left_out', 'totals_left_out', 'matters_left_out', 'per_matter_left_out',
  'platforms_left_out', 'skipped_more'];
function hostile(v, k, n) {
  if (Array.isArray(v)) return v.map((x, i) => hostile(x, k, n + i));
  if (v && typeof v === 'object') { const o = {}; for (const [kk, x] of Object.entries(v)) o[kk] = hostile(x, kk, n + 1); return o; }
  if (typeof v === 'string' && TEXTS.includes(k)) return n % 3 === 0 ? { x: M } : n % 3 === 1 ? [M, 5] : M + v;
  if (typeof v === 'number' && NUMS.includes(k)) return IMG;
  if (k === 'tags') return [M, { x: M }, 7];
  return v;
}
function drawAll(tag) {
  for (const lang of ['zh', 'en']) {
    LANG = lang;
    const put = (what, html) => __out.push([tag + ' · ' + lang + ' · ' + what, String(html)]);
    route = { name: 'publish', view: 'content', m: '' };
    PB.open = {}; PB.cell = ''; PB.form = null; PB.files = {}; PB.sure = null; PB.pick = {};
    put('head', pbHeadHtml());
    put('content, closed', pbContentHtml());
    for (const pc of pbPieces()) {
      PB.open[pc.id] = true;
      PB.pick[pc.id] = new Set(pbPlatforms().map(p => p.id));
      PB.sure = { piece: pc.id, mine: pbPlatforms().map(p => p.id) };
      put('piece ' + pc.id, pbPieceHtml(pc));
      for (const v of pbA(pc.versions)) { PB.cell = v.id; put('version ' + v.id, pbPieceHtml(pc)); put('cell ' + v.id, pbCellHtml(pc, v)); }
      PB.cell = '';
      PB.form = { id: pc.id, matter: pc.matter, title: pbT(pc.title), say: pbT(pc.say), link: pbT(pc.link), files: [] };
      PB.files[pc.matter] = { list: pbA((__in.files[pc.matter] || {}).files) };
      put('piece form ' + pc.id, pbPieceHtml(pc));
      PB.form = null;
    }
    route = { name: 'publish', view: 'content', m: __in.matter };
    PB.form = { id: '', matter: __in.matter, title: M, say: M, link: M, files: [] };
    put('new piece form', pbContentHtml());
    PB.form = null;
    route = { name: 'publish', view: 'platforms', m: '' };
    put('platforms', pbPlatformsHtml());
    route = { name: 'publish', view: 'track', m: '' };
    put('track', pbTrackHtml());
    put('views', pbViewsHtml());
    put('matter line', pbBlock(__in.matter));
    put('matter line, another', pbBlock('repo:/nowhere'));
  }
}
// (the reviewer's case of pieces left out for size: what each view says of them, before and after it asked for its
// own answer, and what it asked for)
async function left() {
  const put = (what, html) => __out.push(['left · ' + LANG + ' · ' + what, String(html)]);
  const all = __in.answer, lots = __in.lots || [];
  for (const lang of ['zh', 'en']) {
    LANG = lang;
    PB.j = all; PB.lots = []; PB.t = null; PB.open = {}; PB.cell = ''; PB.form = null;
    route = { name: 'publish', view: 'content', m: '' };
    put('head', pbHeadHtml());
    put('content', pbContentHtml());
    PB.lots = lots; put('content, next lot', pbContentHtml()); PB.lots = [];
    route = { name: 'publish', view: 'content', m: __in.old };
    put('project, not read yet', pbContentHtml());
    route = { name: 'publish', view: 'track', m: '' };
    put('track, not read yet', pbTrackHtml());
    PB.t = __in.track; put('track', pbTrackHtml()); PB.t = null;
    put('matter line', pbBlock(__in.old));
  }
  LANG = 'en';
  // (the load the script began when it was read, ended first)
  await new Promise(r => setTimeout(r, 0));
  __asked.length = 0; PB.busy = false; PB.at = 0;
  PB.j = all; PB.lots = []; PB.t = null;
  route = { name: 'publish', view: 'content', m: __in.old };
  await pbLoad(true);
  put('project, read', pbContentHtml());
  route = { name: 'publish', view: 'content', m: '' };
  await pbLoad(true);
  await pbMore();
  put('content, more read', pbContentHtml());
  route = { name: 'publish', view: 'track', m: '' };
  await pbLoad(true);
  put('track, read', pbTrackHtml());
  __out.push(['asked', JSON.stringify(__asked)]);
  // (what the page's own handlers send: 「不对」 with the address drawn, an account line without a note)
  const fire = async (type, e) => { for (const f of __on[type] || []) await f(e); };
  const unprop = { dataset: { pbV: 'v-0000000001', pbUnprop: 'https://news.ycombinator.com/item?id=7' }, disabled: false };
  await fire('click', { target: { closest: s => (s === '[data-pb-v]' || s === '[data-pb-unprop]' ? unprop : null) } });
  const form = { id: '', dataset: { pbAcctform: 'hn' }, closest: () => form, querySelector: s => (s === '[name=account]' ? { value: 'someone' } : null) };
  await fire('submit', { target: form, preventDefault() {} });
  __out.push(['sent', JSON.stringify(__sent)]);
}
// (how each text of input.count is counted: as the person reads it, and as X counts it)
if (Array.isArray(__in.count) && __in.count.length) __out.push(['count', JSON.stringify(__in.count.map(s => [pbCount(s), pbCountX(s)]))]);
// (the older lots are drawn with the first, but in the case of pieces left out, where left() draws them)
const lots = __in.old ? [] : __in.lots || [];
PB.j = __in.answer; PB.t = __in.track || null; PB.lots = lots;
drawAll('real');
PB.j = hostile(JSON.parse(JSON.stringify(__in.answer)), '', 0);
PB.t = __in.track ? hostile(JSON.parse(JSON.stringify(__in.track)), '', 0) : null;
PB.lots = hostile(JSON.parse(JSON.stringify(lots)), '', 0);
__in.files = hostile(__in.files, '', 0);
drawAll('hostile');
PB.lots = [];
if (__in.old) __wait = left();
`;
given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.publish_js, 'utf8') + '\n' + driver;
with (world) { eval(__text); }
Promise.resolve(given.__wait).then(() => console.log(JSON.stringify(out)), e => { console.error((e && e.stack) || String(e)); process.exit(1); });
