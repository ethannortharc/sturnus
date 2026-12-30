// Draws publish's page (its three views, every piece open with each version's panel, as it is changed and as it will look
// (「version ID」, 「look ID」), the forms, the line on a matter's page) with crates/publish/web/publish.js's own functions, from what the deck answered, and prints the HTML
// each makes. For tests/page.rs: nothing a file, a session, a model or a platform said (titles, texts, names, notes,
// faults, a platform file's words) may reach the page as markup, nor as "[object Object]", and what is drawn is the
// deck's own answer in its real shape. Then the same with an answer whose texts are of another kind or are markup
// where a number is looked for (`hostile`): none of it may reach the page as markup either.
//
// stdin: {"web": the page's folder, "publish_js": the plugin's script, "answer": what GET /api/publish answered,
//         "files": {matter: what GET /api/publish?files= answered}, "matter": the matter's id,
//         "count": texts to be counted as the page counts them, "same": [field, one text, another] for each to be compared,
//         "track": what GET /api/publish?track=1 answered (跟踪's own answer), "lots": older lots (?before=), and for
//         the case of pieces left out: "old" (a project whose pieces were all left out of "answer") and "answers"
//         (what the deck answers each address the page asks)}
// stdout: [[what was drawn, its HTML], …], and ["count", [[as the person reads it, as X counts it], …]] and ["same", [whether
//         the page takes the two for one, …]] first when asked;
//         with "old": what each view says of what was left out ("left · …"), ["asked", the addresses the page
//         asked for, in order], and ["sent", what the page's own handlers sent for a click on 「不对」 and a saved
//         account line] last
//
// publish.js is run whole, in the world of page_world.js. (what happens as a person types while the deck is slow and
// others write: live.js)

const fs = require('fs');
const inWorld = require('./page_world.js');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const driver = `
// What a file or a session could make the deck say, were it to pass it on as it is (it does not: tests/page.rs):
// markup in every text it has, a table where a text is looked for, markup where a number is.
const M = '<xss a="1">&', IMG = '<img src=x onerror=alert(1)>';
const TEXTS = ['title', 'say', 'text', 'summary', 'where', 'name', 'name_zh', 'voice', 'fill', 'about', 'about_zh', 'what',
  'what_zh', 'matter_title', 'note', 'fault', 'by', 'url', 'compose', 'path', 'account', 'lang', 'kind', 'for', 'for_zh', 'how',
  'how_zh', 'takes_line', 'format', 'piece_title', 'link', 'v'];
const NUMS = ['most', 'least', 'cover', 'posts', 'value', 'change', 'at', 'made', 'looked', 'used_at', 'set_at', 'left_out', 'all_pieces',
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
    PB.open = {}; PB.cell = ''; PB.forms = {}; PB.files = {}; PB.sure = null; PB.pick = {}; PB.plat = {}; PB.how = false;
    put('head', pbHeadHtml());
    put('content, closed', pbContentHtml());
    PB.how = true; put('content, the steps shown', pbContentHtml()); PB.how = false;
    for (const pc of pbPieces()) {
      PB.open[pc.id] = true;
      PB.pick[pc.id] = new Set(pbPlatforms().map(p => p.id));
      PB.sure = { piece: pc.id, mine: Object.fromEntries(pbPlatforms().map(p => [p.id, 1])) };
      put('piece ' + pc.id, pbPieceHtml(pc));
      for (const v of pbA(pc.versions)) {
        PB.cell = v.id;
        for (const [way, as] of [['edit', 'version '], ['look', 'look ']]) { PB.way = { [v.id]: way }; put(as + v.id, pbPieceHtml(pc)); }
        put('copied ' + v.id, pbRich(v.text));
        put('cell ' + v.id, pbCellHtml(pc, v));
      }
      PB.cell = ''; PB.way = {};
      // (as it is opened; with each field changed here and elsewhere; and with the matter's files not to be read again)
      const f = pbFormNew(pc), list = pbA((__in.files[pc.matter] || {}).files);
      PB.forms = { [pc.id]: f };
      PB.files[pc.matter] = { list };
      put('piece form ' + pc.id, pbPieceHtml(pc));
      Object.assign(f, { title: M, say: M, link: M, files: list.map(x => x && x.id).reverse(), clash: { title: true, say: true, link: true, files: true } });
      PB.files[pc.matter] = { list, fault: true };
      put('piece form, changed twice ' + pc.id, pbPieceHtml(pc));
      PB.files[pc.matter] = { list: null, fault: true };
      put('piece form, no files read ' + pc.id, pbPieceHtml(pc));
      PB.forms = {}; PB.files[pc.matter] = { list };
    }
    route = { name: 'publish', view: 'content', m: __in.matter };
    PB.forms = { '': { ...pbFormNew(null, __in.matter), title: M, say: M, link: M } };
    put('new piece form', pbContentHtml());
    PB.forms = {};
    route = { name: 'publish', view: 'platforms', m: '' };
    put('platforms', pbPlatformsHtml());
    for (const p of pbPlatforms()) PB.plat[p.id] = true;
    put('platforms, pulled open', pbPlatformsHtml());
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
    PB.j = all; PB.lots = []; PB.t = null; PB.open = {}; PB.cell = ''; PB.forms = {};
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
  PB.acct = { hn: 'someone' };  // (typed there: one that was not is not sent)
  await fire('submit', { target: form, preventDefault() {} });
  __out.push(['sent', JSON.stringify(__sent)]);
}
// (how each text of input.count is counted: as the person reads it, and as X counts it)
if (Array.isArray(__in.count) && __in.count.length) __out.push(['count', JSON.stringify(__in.count.map(s => [pbCount(s), pbCountX(s)]))]);
if (Array.isArray(__in.same)) __out.push(['same', JSON.stringify(__in.same.map(([f, a, b]) => pbSame(f, a, b)))]);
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
const given = inWorld(input, driver, given => ({
  dkGet: async u => { given.__asked.push(u); const a = input.answers; return a && Object.prototype.hasOwnProperty.call(a, u) ? JSON.parse(JSON.stringify(a[u])) : null; },
  api: async (name, body) => { given.__sent.push([name, body]); return { ok: true }; },
  __in: input, __out: [], __asked: [], __sent: [], __wait: null,
}));
Promise.resolve(given.__wait).then(() => console.log(JSON.stringify(given.__out)), e => { console.error((e && e.stack) || String(e)); process.exit(1); });
