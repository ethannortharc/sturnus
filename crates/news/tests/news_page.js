// Draws the news plugin's page (the issue, 调整, the first newsletter's form, an issue being made, a run that failed,
// the section under its row in the settings) with crates/news/web/news.js's own functions, from what the deck answered,
// and prints the HTML each makes. For tests/page.rs: nothing the web, a model or a file said (titles, summaries, sites,
// names, words, faults) may reach the page as markup, nor as "[object Object]"; a link only where it is a whole
// http(s) address, a picture only from the deck's own route. Then the same with an answer whose texts are of another
// kind or are markup where a number is looked for (`hostile`): none of it may reach the page as markup either. Then
// 调整's 模型 pulled open with each writer, and 调整 where Codex is not on this machine. Last, a few presses on the
// page's own handlers, and what they sent.
//
// stdin: {"web": the page's folder, "news_js": the plugin's script, "answers": {address: what GET answered},
//         "first": the address of the answer with newsletters, "empty": that of the answer with none, "unsigned": that of
//         the answer with newsletters as a reader not signed in is given it}
// stdout: [[what was drawn, its HTML], …, ["sent", what the handlers sent]]
//
// news.js is run whole, as the browser runs it after the page's own scripts, with the page's own esc, ago, agoT and
// desk.js's DKPLUG, dkHref, dkWfTxt and dkSee; the rest of what it names is given here, and a name it uses that is not
// given is an error, so that nothing is drawn by a stand-in without this file saying so.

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

// (no timer of the page's keeps this program running)
globalThis.setInterval = () => 0;
const out = [];
const given = {
  window: { parseRoute: () => ({ name: '' }), build() {}, render() {}, dkCrumb: () => '', drawSettings() {} },
  // (in the browser a name of the window's is a name of the page's: the address is read by whatever stands there now)
  get parseRoute() { return this.window.parseRoute; },
  document: { addEventListener(t, f) { (given.__on[t] = given.__on[t] || []).push(f); }, hidden: true, activeElement: null, getElementById: () => null },
  // (the page was opened at one of the plugin's addresses, which the page's own scripts read as the first page)
  location: { hash: '#/news/new' },
  store: { get: (k, d) => d, set() {} },
  S: { sessions: [], agents: [{ kind: 'claude', version: '2.1.354' }] }, DKP: [],
  verNewer: (a, b) => a.localeCompare(b, 'en', { numeric: true }) > 0, LANG: 'zh', pane: '',
  route: { name: 'home' },
  tt: (zh, en) => (given.LANG === 'en' ? en : zh),
  t: (zh, more) => (more ? zh.replace(/\{(\w+)\}/g, (_, k) => more[k]) : zh),
  dkGet: async u => { given.__asked.push(u); const a = given.__in.answers; return a && Object.prototype.hasOwnProperty.call(a, u) ? JSON.parse(JSON.stringify(a[u])) : null; },
  toast() {}, render() {}, build() {}, drawSettings() {}, phone: () => given.__phone, dkLoad: undefined,
  confirm: () => true,
  api: (name, body) => given.__api(name, body), __api: async (name, body) => { given.__sent.push([name, body]); return { ok: true, id: 'l-00000000' }; }, $: () => null, dkFrame: b => b,
  __in: input, __out: out, __asked: [], __on: {}, __sent: [], __phone: false,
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
// (where the page stands once the plugin's script has run: at the address it was opened at)
__out.push(['opened at', JSON.stringify(route)]);
const M = '<xss a="1">&', IMG = '<img src=x onerror=alert(1)>';
const TEXTS = ['name', 'title', 'lead', 'summary', 'why', 'site', 'host', 'when', 'topic_name', 'want', 'wish', 'text', 'about',
  'label', 'key_label', 'path', 'docs', 'url', 'image', 'note', 'own_at', 'own_fault', 'until', 'since', 'step', 'source', 'lang', 'thumb', 'kind', 'at', 'sha',
  'to', 'service', 'state', 'by', 'from_value', 'from_label', 'from_hint', 'account_label', 'about_zh',
  'via', 'left', 'fault', 'topic', 'briefing', 'codex_model', 'search_model', 'model', 'default', 'chosen', 'openrouter'];
const NUMS = ['n', 'size', 'weight', 'rated', 'avg', 'score', 'begun', 'ended', 'since', 'from', 'searches', 'calls', 'pages', 'pictures', 'secs', 'ratings', 'learned_at', 'by_hand_today',
  'count', 'status', 'tries', 'email', 'sms', 'recipients', 'sends_an_hour',
  'read', 'fresh', 'used', 'taken', 'search', 'given'];
function hostile(v, k, n) {
  if (Array.isArray(v)) return v.map((x, i) => hostile(x, k, n + i));
  if (v && typeof v === 'object') { const o = {}; for (const [kk, x] of Object.entries(v)) o[kk] = hostile(x, kk, n + 1); return o; }
  if (typeof v === 'string' && TEXTS.includes(k)) return n % 3 === 0 ? { x: M } : n % 3 === 1 ? [M, 5] : M + v;
  if (typeof v === 'number' && NUMS.includes(k)) return IMG;
  if (k === 'words' || k === 'deck_words' || k === 'blocked' || k === 'faults' || k === 'skipped' || k === 'what' || k === 'models' || k === 'again') return [M, { x: M }, 7];
  return v;
}
function draw(tag, j) {
  for (const lang of ['zh', 'en']) {
    LANG = lang;
    const put = (what, html) => __out.push([tag + ' · ' + lang + ' · ' + what, String(html)]);
    NW.j = j; NW.form = null; NW.formOf = ''; NW.open = {}; NW.why = {};
    route = { name: 'news', view: 'issue', l: '', i: '' };
    NW.of = nwQ();
    put('head', nwHeadHtml());
    put('issue', nwBodyHtml());
    // (every item with its line of why open)
    for (const x of nwA(nwO(j && j.issue).items)) if (x && typeof x.id === 'string') NW.why[x.id] = true;
    put('issue, why open', nwBodyHtml());
    NW.why = {};
    // (what the issue looked through, pulled open)
    NW.looked = nwT(nwO(j && j.issue).id);
    put('issue, looked open', nwBodyHtml());
    NW.looked = '';
    // (the issue's sending asked for: it names to whom and through what, and waits for a yes)
    NW.confirm = nwT(nwO(j && j.issue).id);
    put('issue, confirm', nwBodyHtml());
    NW.confirm = '';
    route = { name: 'news', view: 'adjust', l: '', i: '' };
    NW.open = { 0: true, 1: true, 2: true };
    put('adjust', nwBodyHtml());
    // (模型 pulled open, made from what the deck answered)
    NW.mopen = true; NW.mform = null;
    put('adjust, models open', nwBodyHtml());
    NW.mopen = false; NW.mform = null;
    NW.form = null; NW.formOf = ''; NW.sform = null; NW.sformOf = '';
    route = { name: 'news', view: 'new', l: '', i: '' };
    put('new', nwBodyHtml());
    put('settings row', nwServicesHtml());
    __phone = true;
    route = { name: 'news', view: 'issue', l: '', i: '' };
    put('phone issue', nwBodyHtml());
    __phone = false;
  }
}
// (an answer as it is when an issue of the shown newsletter is being made, and when the last one failed)
function made(j, latest) {
  const r = JSON.parse(JSON.stringify(j));
  if (latest) r.latest = latest; else r.run = { letter: r.letter, issue: 'i-0000000009', step: 'links', counts: { words: [2, 2], topics: [2, 2], candidates: 9, links: [4, 9] }, since: r.now };
  return r;
}
const first = __in.answers[__in.first], empty = __in.answers[__in.empty], unsigned = __in.answers[__in.unsigned];
draw('real', first);
draw('hostile', hostile(JSON.parse(JSON.stringify(first)), '', 0));
draw('empty', empty);
draw('hostile empty', hostile(JSON.parse(JSON.stringify(empty)), '', 0));
draw('unsigned', unsigned);
draw('hostile unsigned', hostile(JSON.parse(JSON.stringify(unsigned)), '', 0));
for (const lang of ['zh', 'en']) {
  LANG = lang;
  route = { name: 'news', view: 'issue', l: '', i: '' };
  NW.j = made(first); NW.of = nwQ();
  __out.push(['made · ' + lang, nwBodyHtml()]);
  NW.j = hostile(made(first), '', 0);
  __out.push(['hostile made · ' + lang, nwBodyHtml()]);
  // (a run that failed: one asked for by hand is said for an hour; the clock's own, only where there is no issue at all
  // or when it missed four in a row)
  const real = Date.now() / 1000;
  const miss = (more, j) => { NW.j = made(j || first, Object.assign({ id: 'i-0000000010', n: 9, state: 'failed', why: M + ' the search failed', begun: first.now + 60, ended: real - 30, by: 'clock', misses: 1, steps: {} }, more)); return nwBodyHtml(); };
  __out.push(['failed · ' + lang, miss({ by: 'hand' })]);
  __out.push(['failed long ago · ' + lang, miss({ by: 'hand', ended: real - 3700 })]);
  __out.push(['missed once · ' + lang, miss({})]);
  __out.push(['missed four · ' + lang, miss({ misses: 4 })]);
  __out.push(['missed, no issue yet · ' + lang, miss({}, Object.assign({}, first, { issue: null, issues: [] }))]);
  __out.push(['stopped · ' + lang, miss({ state: 'stopped', by: 'hand' })]);
}
// (模型 pulled open with each writer; 调整 where Codex is not on this machine: offered only where the newsletter has it)
for (const lang of ['zh', 'en']) {
  LANG = lang;
  route = { name: 'news', view: 'adjust', l: '', i: '' };
  NW.j = JSON.parse(JSON.stringify(first)); NW.of = nwQ(); NW.form = null; NW.formOf = ''; NW.open = {};
  NW.mopen = true;
  for (const src of ['deck', 'claude', 'codex', 'api']) {
    NW.mform = null; nwModelsFormOf(nwO(NW.j.services)).source = src;
    __out.push(['models open · ' + src + ' · ' + lang, nwBodyHtml()]);
  }
  NW.mopen = false; NW.mform = null;
  // (a writer of Codex's, saved: said under who writes)
  NW.j.services.writer = { source: 'codex', model: '' };
  __out.push(['models, codex writes · ' + lang, nwBodyHtml()]);
  const none = JSON.parse(JSON.stringify(first)); none.services.codex = false;
  NW.j = none; NW.form = null; NW.formOf = '';
  __out.push(['no codex · ' + lang, nwBodyHtml()]);
  NW.mopen = true; NW.mform = null;
  __out.push(['no codex, models open · ' + lang, nwBodyHtml()]);
  NW.mopen = false; NW.mform = null;
  nwLetter().source = 'codex'; NW.form = null; NW.formOf = '';
  __out.push(['no codex, chosen · ' + lang, nwBodyHtml()]);
  NW.form = null; NW.formOf = '';
}
// (what 调整 sends when saved, as made from the newsletter the deck answered, with a topic added and one weight moved)
NW.j = JSON.parse(JSON.stringify(first)); NW.form = null; NW.formOf = '';
const f = nwFormOf(nwLetter());
f.topics.push({ id: '', name: 'Added', want: 'a line', words: 'one\\ntwo', deck: [], feeds: [{ url: 'https://forum.example/rss', name: 'Forum' }], on: false, weight: 0, rated: 0, avg: 0 });
f.topics[0].weight = 2; f.kind = 'day'; f.at = '06:45';
__out.push(['form body', JSON.stringify(nwFormBody(f))]);
NW.form = null; NW.formOf = '';
// (the addresses the page reads, as the browser gives them)
const routes = ['#/news', '#/news/new', '#/news/l/l-0123abcd', '#/news/l/l-0123abcd/adjust', '#/news/l/l-0123abcd/i/i-0123456789', '#/news/l/x<b>', '#/news/l/l-0123abcd/i/../../x'];
__out.push(['routes', JSON.stringify(routes.map(h => { location.hash = h; return window.parseRoute(); }))]);
// (presses: 赞 on an item, then 赞 again; a score; a block; 发送这一期, which asks first, then 发送)
async function presses() {
  LANG = 'en';
  NW.j = JSON.parse(JSON.stringify(first)); route = { name: 'news', view: 'issue', l: '', i: '' }; NW.of = nwQ();
  const item = nwA(nwO(NW.j.issue).items)[0];
  const fire = async (type, e) => { for (const f of __on[type] || []) await f(e); };
  const press = attrs => ({ target: { closest: s => { const m = s.match(/^\\[data-([a-z-]+)\\]$/); if (!m) return null; const k = m[1].replace(/-([a-z])/g, (_, c) => c.toUpperCase()); return Object.prototype.hasOwnProperty.call(attrs, k) ? { dataset: attrs, disabled: false, closest: () => ({ dataset: { nwItem: item.id } }) } : null; } } });
  await fire('click', press({ nwThumb: 'up' }));
  await fire('click', press({ nwThumb: 'up' }));
  await fire('click', press({ nwScore: '4' }));
  await fire('click', press({ nwBlock: 'spam.example', nwOn: '1' }));
  const issue = nwT(nwO(NW.j.issue).id);
  await fire('click', press({ nwSend: issue }));
  __out.push(['asked before sending', JSON.stringify({ sent: __sent.length, html: nwBodyHtml() })]);
  // (the sending set again meanwhile, in another tab say: the bar closes and says so; asked again, then 发送)
  const lt = nwLetter(), was = lt.send.at;
  lt.send.at = was + 5; nwConfirmCheck();
  __out.push(['asked, then the sending changed', nwBodyHtml()]);
  lt.send.at = was;
  await fire('click', press({ nwSend: issue }));
  // (another newsletter looked at meanwhile: the bar is closed there and nothing is said; back, it is asked again)
  // (a second newsletter, whose sending was set at another time: that is no change of the first one's)
  const letterWas = NW.j.letter, twin = Object.assign({}, lt, { id: lt.id.slice(0, -1) + (lt.id.endsWith('9') ? '8' : '9'), send: Object.assign({}, lt.send, { at: was + 3 }) });
  NW.j.letters.push(twin); NW.j.letter = twin.id; nwConfirmCheck();
  __out.push(['asked, then another newsletter', JSON.stringify({ confirm: NW.confirm, gone: NW.confirmGone, other: nwLetter() === twin })]);
  NW.j.letters.pop(); NW.j.letter = letterWas;
  await fire('click', press({ nwSend: issue }));
  // (the sending set again after the bar was drawn and before the page read it: 发送 carries the time the bar was
  // opened with, which the server refuses, not the time the page holds by now)
  lt.send.at = was + 9;
  await fire('click', press({ nwSendgo: issue }));
  lt.send.at = was;
  __out.push(['sent', JSON.stringify(__sent)]);
  // (a fixed source: typed and added by its button, by Enter (there already then), one of the common ones; one removed)
  NW.j = JSON.parse(JSON.stringify(first)); route = { name: 'news', view: 'adjust', l: '', i: '' }; NW.of = nwQ();
  NW.form = null; NW.formOf = '';
  const ft = nwFormOf(nwLetter()).topics[0], before0 = __sent.length, was_api = __api;
  __api = async (name, body) => { __sent.push([name, body]); return { ok: true, feed: body.url === 'makers.example' ? { url: 'https://makers.example/rss', name: 'Makers', week: 3 } : { url: body.url, name: 'Hacker News: Show HN', week: 9 } }; };
  ft.feedUrl = ' makers.example ';
  await fire('click', press({ nwFeedadd: '0' }));
  const typed0 = ft.feedUrl;
  ft.feedUrl = 'makers.example';
  let held = 0;
  await fire('keydown', { key: 'Enter', target: { dataset: { nwTf: 'feedUrl', nwT: '0' } }, preventDefault() { held++; } });
  await new Promise(r => setTimeout(r, 5));
  await fire('click', press({ nwFeedcommon: '0', nwT: '0' }));
  await new Promise(r => setTimeout(r, 5));
  __api = was_api;
  const had = JSON.parse(JSON.stringify(ft.feeds));
  await fire('click', press({ nwFeeddrop: '0', nwT: '0' }));
  __out.push(['feeds added', JSON.stringify({ sent: __sent.slice(before0), feeds: had, dropped: ft.feeds, typed: typed0, held })]);
  NW.form = null; NW.formOf = '';
  // (调整 saved: what was not changed is not sent; a source being read is waited for, one typed and not added is added;
  // one that cannot be read holds the saving back; what is read once the form was left goes nowhere)
  const save = () => fire('submit', { target: { closest: () => ({ dataset: { nwAdjust: '' } }) }, preventDefault() {} });
  let slow = false;
  const saving = async (go, answers) => {
    NW.j = JSON.parse(JSON.stringify(first)); route = { name: 'news', view: 'adjust', l: '', i: '' }; NW.of = nwQ(); NW.form = null; NW.formOf = '';
    const f = nwFormOf(nwLetter()), from = __sent.length, open = [];
    __api = (name, body) => { __sent.push([name, body]); return body.do !== 'feed_look' ? new Promise(r => { f.done = () => r({ ok: true, id: f.id }); if (!slow) f.done(); }) : new Promise(r => open.push(() => r((typeof answers === 'function' ? answers(body.url) : answers) ? { ok: true, feed: { url: 'https://' + body.url + '/rss', name: body.url, week: 1 } } : { ok: false, msg: 'no' }))); };
    const read = async () => { while (open.length) { open.shift()(); await new Promise(r => setTimeout(r, 1)); } };
    await go(f, read, open);
    await new Promise(r => setTimeout(r, 1));
    __api = was_api;
    return { did: __sent.slice(from).map(([, b]) => b.do), feeds: __sent.slice(from).filter(([, b]) => b.do === 'letter_set').map(([, b]) => b.topics.map(t => (t.feeds ? t.feeds.map(x => x.name) : null))), left: f.topics.map(t => t.feeds.length), typed: f.topics[0].feedUrl, open: NW.form === f };
  };
  const saved = {};
  saved.same = await saving(async f => { f.size = 5; await save(); }, true);
  saved.busy = await saving(async (f, read) => { nwFeedAdd(f.topics[0], 'one.example', ''); const s = save(); await new Promise(r => setTimeout(r, 1)); await read(); await s; }, true);
  saved.typed = await saving(async (f, read) => { f.topics[0].feedUrl = 'two.example'; const s = save(); await new Promise(r => setTimeout(r, 1)); await read(); await s; }, true);
  saved.refused = await saving(async (f, read) => { f.topics[0].feedUrl = 'no.example'; const s = save(); await new Promise(r => setTimeout(r, 1)); await read(); await s; }, false);
  saved.gone = await saving(async (f, read) => { const a = nwFeedAdd(f.topics[0], 'late.example', ''); NW.form = null; await read(); await a; }, true);
  saved.dropped = await saving(async (f, read) => { const t = f.topics[0], a = nwFeedAdd(t, 'late.example', ''); f.topics.splice(0, 1); await read(); await a; }, true);
  saved.typing = await saving(async (f, read) => { const t = f.topics[0]; t.feedUrl = 'one.example'; const a = nwFeedAdd(t, t.feedUrl, ''); t.feedUrl = 'next.exam'; await read(); await a; }, true);
  // (two topics: whichever is read first; one that begins to be read, or is typed, while another is waited for; one that
  // could not be read while another could; a topic taken away; the button pressed twice)
  const soon = () => new Promise(r => setTimeout(r, 1));
  const later = (one, more) => async (f, read, open) => { nwFeedAdd(f.topics[0], 'one.example', ''); nwFeedAdd(f.topics[1], 'two.example', ''); const s = save(); await soon(); open.splice(one, 1)[0](); await soon(); if (more) await more(f); await read(); await s; };
  saved.first = await saving(later(1), true);
  saved.second = await saving(later(0), true);
  saved.began = await saving(async (f, read, open) => { nwFeedAdd(f.topics[1], 'two.example', ''); const s = save(); await soon(); nwFeedAdd(f.topics[0], 'one.example', ''); open.shift()(); await soon(); f.topics[1].feedUrl = 'more.example'; await read(); await s; }, true);
  saved.unread = await saving(later(1), url => url !== 'two.example');
  saved.away = await saving(later(0, f => { f.topics.splice(1, 1); }), true);
  saved.twice = await saving(async (f, read) => { f.topics[0].feedUrl = 'two.example'; const a = save(), b = save(); await soon(); await read(); await a; await b; }, true);
  // (the page as it stands while a field is written in: it is not drawn anew, and its fields are read again with every
  // change. Each address is read once, and its field emptied. While the form is on its way it takes nothing in)
  const fields = ['one.example', 'two.example'].map((value, k) => ({ type: 'text', value, dataset: { nwTf: 'feedUrl', nwT: String(k) } })), whole = { inert: false }, was$ = $;
  $ = s => (s === '#nwBody' ? { querySelectorAll: q => (q === '[data-nw-tf]' ? fields : []) } : s === '#nwBody [data-nw-adjust]' ? whole : was$(s));
  saved.still = await saving(async (f, read) => { fields.forEach((el, k) => { f.topics[k].feedUrl = el.value; }); const s = save(); await soon(); for (let n = 0; n < 5; n++) await read(); await s; }, true);
  let posting = null;
  slow = true;
  saved.posting = await saving(async f => {
    const s = save(); await soon();
    posting = { inert: whole.inert, drawn: / inert/.test(nwAdjustHtml()), added: await nwFeedAdd(f.topics[1], 'late.example', '') };
    f.done(); await s;
  }, true);
  $ = was$; slow = false;
  __out.push(['form held', JSON.stringify({ ...posting, after: whole.inert, fields: fields.map(el => el.value) })]);
  __out.push(['form saved', JSON.stringify(saved)]);
  NW.form = null; NW.formOf = '';
  // (模型: OpenRouter's button fills the address; saved, who writes, then its key, then the searches' models)
  NW.j = JSON.parse(JSON.stringify(first)); route = { name: 'news', view: 'adjust', l: '', i: '' }; NW.of = nwQ();
  NW.mopen = true; NW.mform = null;
  const mf = nwModelsFormOf(nwO(NW.j.services));
  mf.source = 'api'; mf.url = '';
  await fire('click', press({ nwOpenrouter: '' }));
  __out.push(['openrouter filled', JSON.stringify(NW.mform)]);
  Object.assign(NW.mform, { model: 'openai/gpt-5.2', search: 'haiku', xsearch: ' gpt-5.2-codex ' });
  const before = __sent.length, typed = { value: 'sk-' + 'or-' + 'madeup' + 'K3y9' };
  await fire('submit', { target: { closest: () => ({ dataset: { nwMform: '' }, querySelector: () => typed }) }, preventDefault() {} });
  __out.push(['models sent', JSON.stringify({ sent: __sent.slice(before), key_left: typed.value, open: NW.mopen })]);
  // (a service's own model, beside its key)
  const before2 = __sent.length;
  await fire('submit', { target: { closest: () => ({ dataset: { nwSmodelform: 'openrouter' }, querySelector: () => ({ value: 'vendor/x' }) }) }, preventDefault() {} });
  __out.push(['service model sent', JSON.stringify(__sent.slice(before2))]);
}
__wait = presses();
`;
given.__wait = null;
given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.news_js, 'utf8') + '\n' + driver;
with (world) { eval(__text); }
Promise.resolve(given.__wait).then(() => console.log(JSON.stringify(out)), e => { console.error((e && e.stack) || String(e)); process.exit(1); });
