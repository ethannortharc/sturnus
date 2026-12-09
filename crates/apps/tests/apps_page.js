// Draws the apps' list, an app's own page and its card with crates/apps/web/apps.js's own functions, from what the
// deck answered, and prints the HTML each of them makes. For tests/apps.rs: nothing an app or a program says (its
// words, its commands, its folder, what it printed, a command line found on the machine) may reach the page as
// markup, and what is drawn is the deck's own answer in its real shape.
//
// stdin: {"web": the page's folder, "apps_js": the plugin's script, "list": what GET /api/apps answered, "ones": {id:
//         what GET /api/apps?id= answered}, "found": what GET /api/apps?found=1 answered, "sessions": [names]}
// stdout: [[what was drawn, its HTML], …]
//
// apps.js is run whole, as the browser runs it after the page's own scripts, with the page's own `esc`, `home` and
// clock words; the rest of what it names is given here, and a name it uses that is not given is an error, so that
// nothing is drawn by a stand-in without this file saying so.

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
  line(app, 'const esc = '), block(app, 'function ago('), line(app, 'const home = '), line(app, 'const agoT = '),
  line(desk, 'const DKPLUG = '),
].join('\n');

const out = [];
const kept = {};
const given = {
  window: { parseRoute: () => ({ name: '' }), build() {}, render() {}, dkCrumb: () => '' },
  document: { addEventListener() {}, hidden: true, activeElement: null },
  location: { hash: '' },
  store: { get: (k, d) => (k in kept ? kept[k] : d), set: (k, v) => { kept[k] = v; } },
  S: { sessions: (input.sessions || []).map(name => ({ name })) }, DK: { surf: { piles: [] } }, DKP: [], DKC: {}, LANG: 'zh',
  I: { chev: '<svg class="i-chev"></svg>' }, DI: { gear: '<svg class="i-gear"></svg>' },
  route: { name: 'apps', id: '' },
  tt: (zh, en) => (given.LANG === 'en' ? en : zh),
  // (the page's own words: Chinese as written, English from its table; here the Chinese with what is put in)
  t: (zh, more) => (more ? zh.replace(/\{(\w+)\}/g, (_, k) => more[k]) : zh),
  dkGet: async () => null, dkOn: () => false, dkPlugged() {}, dkWebOk: () => true, dkProdBar: () => '',
  toast() {}, render() {}, build() {}, dkWide: () => true, phone: () => false, dkWebOut: url => url,
  __in: input, __out: out,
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
for (const lang of ['zh', 'en']) {
  LANG = lang;
  const put = (what, html) => __out.push([lang + ' · ' + what, String(html)]);
  AP.j = __in.list;
  put('tab', DKPLUG.tabs.map(p => p.more()).join(''));
  for (const a of __in.list.apps) {
    const one = __in.ones[a.id];
    AP.one[a.id] = { v: one, at: Date.now(), busy: false, none: false };
    put('row ' + a.id, apRow(a));
    put('state ' + a.id, esc(apStWords(a)));
    put('wait ' + a.id, apWaitHtml(a));
    put('wait in a card ' + a.id, apWaitHtml(a, true));
    put('side ' + a.id, apSideTopHtml(one.app));
    put('track ' + a.id, apTrack(one.app));
    put('tabs ' + a.id, apTabsOf(one.app));
    put('events ' + a.id, apEventsHtml(one.events || []));
    const card = DKC.app(a.id);
    put('card ' + a.id, esc(card.title) + ' | ' + esc(card.n) + ' | ' + card.dot);
    route = { name: 'app', id: a.id };
    put('crumb ' + a.id, esc(window.dkCrumb()));
    route = { name: 'apps', id: '' };
    // (its settings: what it was given, back in the fields it is changed in)
    apFormOpen(one.app);
    put('form ' + a.id, apFormHtml());
  }
  // (a new one, and one taken in from what was found on the machine)
  apFormOpen(null);
  put('form new', apFormHtml());
  AP.found = __in.found.found; AP.others = __in.found.others; AP.foundOpen = true;
  put('found', apFoundHtml());
  AP.othersOpen = true; put('found, the others open', apFoundHtml()); AP.othersOpen = false;
  for (const x of AP.found) { apFormOpen(null, { name: '', folder: x.folder, run: x.cmd, port: String(x.port) }); put('form found ' + x.pid, apFormHtml()); }
  AP.found = []; put('found none', apFoundHtml());
  AP.others = []; put('found none at all', apFoundHtml());
  AP.form = null;
}
`;
given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.apps_js, 'utf8') + '\n' + driver;
with (world) { eval(__text); }
console.log(JSON.stringify(out));
