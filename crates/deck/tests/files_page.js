// Draws a matter's pages and files with web/files.js's own functions, from what the deck answered, and prints the
// HTML each of them makes. For tests/files.rs: no name, note, file name or matter title may reach the page as markup,
// and the counts are the deck's.
//
// stdin: {"web": the page's folder, "lists": [what GET /api/files answered, …], "texts": [the ids of the files of
//         words], "gone": [{"id": matter, "item", "name", "undo"}: what file_drop answered, as the page keeps it],
//         "over": what GET /api/overview answered}
// stdout: [[what was drawn, its HTML], …]
//
// files.js is run whole, as the browser runs it after the scripts before it, with the page's own `esc` and `md`, the
// desk's own small helpers and the overview's and the package's that it uses (taken out of their files by their first
// words), and the table of what can be shown (show.js, kinds.js), which draws what is in a file (tests/show.rs); the rest
// of what it names is given here, and a name it uses that is not given is an error, so that nothing is
// drawn by a stand-in without this file saying so.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const line = (src, begins) => {
  const l = src.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
// (a function of several lines: from its first line to the first line that is a closing brace alone)
const block = (src, begins) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  const j = ls.findIndex((l, k) => k > i && l === '}');
  return ls.slice(i, j + 1).join('\n');
};
// (the page's Markdown: from its first word to `md` itself)
const between = (src, from, to) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(from)), j = ls.findIndex(l => l.startsWith(to));
  if (i < 0 || j < i) throw new Error('not found in the page: ' + from);
  return ls.slice(i, j + 1).join('\n');
};
const app = read('app.js'), desk = read('desk.js'), over = read('over.js'), pack = read('pack.js');
const real = [
  line(app, 'const esc = '), read('md.js'),
  line(desk, 'const dkClock = '), line(desk, 'const dkMatter = '), line(desk, 'const dkHref = '), line(desk, 'const DKX = '),
  line(desk, 'function dkPageName('),
  line(pack, 'const pkDay = '), line(pack, 'const pkDec = '), line(pack, 'const pkWeb = '),
  line(over, 'const ovDayN = '), block(over, 'function ovWhen('), line(over, 'function ovSize('),
  line(over, 'const ovKeptSay = '), block(over, 'function ovKept('),
  read('show.js'), read('kinds.js'),
].join('\n');

const out = [];
const given = {
  window: { parseRoute: () => ({ name: '' }), build() {}, render() {}, dkCrumb: () => '' },
  document: { addEventListener() {}, hidden: true, activeElement: null },
  location: { hash: '' },
  S: {}, DK: { d: { cards: [] } }, DKP: [], LANG: 'zh',
  DI: { win: '<svg class="i-win"></svg>' }, KI: { pin: '<svg class="i-pin"></svg>', x: '<svg class="i-x"></svg>' },
  route: { name: 'files', id: '', item: '' },
  tt: (zh, en) => (given.LANG === 'en' ? en : zh),
  // (what the page escapes a selector with: the browser's own, here as the standard says for these names)
  CSS: { escape: s => String(s).replace(/[^a-zA-Z0-9_ -￿-]/g, c => '\\' + c) },
  toast() {}, render() {}, dkOn: () => false,
  // (nothing is drawn as it comes into sight, or anew by how wide it is: there is no sight here, and no width)
  IntersectionObserver: undefined, ResizeObserver: undefined, MutationObserver: undefined, customElements: undefined, addEventListener() {},
  WORDS: new Map(), WORDS_OPEN: {}, WORDS_AS: {},  // (nothing is begun in a form of the page here)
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
  for (const v of __in.lists) {
    const id = v.id;
    DK.d = { cards: [{ id, title: v.title }] };
    FS.m[id] = { v, at: Date.now(), busy: false, none: false, err: false, gen: 0, again: false };
    route = { name: 'files', id, item: '' };
    put('block ' + id, flBlock(id));
    put('head ' + id, flHead(v));
    put('list ' + id, flListHtml(id, v));
    put('count ' + id, esc(flCount(v.room || {})));
    for (const x of v.items || []) {
      route.item = x.id;


      put('row ' + x.id, flRowHtml(id, x));
      put('view head ' + x.id, flViewHead(id, x));
      put('title ' + x.id, esc(flSay(x)));
      if (x.kind === 'file') put('body ' + x.id, flBodyHtml(id, x));
      // (a text that was read, of a file of the folder: gone from the folder since, grown past what is read,
      // changed, or refused by the deck in its own words. What was read before is not what is drawn)
      if (x.kind === 'file' && __in.texts.includes(x.id)) {
        const of = { ...x, where: 'folder', path: 'docs/' + x.file, there: true, changed: 5 };
        const not = (y, how) => { FS.no.set(flNo(id, y), { late: false, gone: false, why: __in.why, at: Date.now(), ...how }); return y; };
        put('gone body ' + x.id, flBodyHtml(id, { ...of, there: false }));
        put('gone head ' + x.id, flViewHead(id, { ...of, there: false }));
        put('grown body ' + x.id, flBodyHtml(id, { ...of, size: 64 * 1024 * 1024 }));
        put('same ' + x.id, String([{ changed: 6 }, { version: 'another' }].some(v => flVer(id, of) === flVer(id, { ...of, ...v }))));
        put('refused body ' + x.id, flBodyHtml(id, not({ ...of, changed: 7 })));
        // (it could not be drawn: its words may be asked for all the same)
        FS.way = 'words';
        put('words body ' + x.id, flBodyHtml(id, { ...of, changed: 7 }));
        FS.way = 'look';
        put('late body ' + x.id, flBodyHtml(id, not({ ...of, changed: 8 }, { late: true })));
        // (a kept file the deck says cannot be read: in the deck's words, with nothing that leads to it. A picture
        // given again: another address, so that it is not drawn from the one the window has)
        const lost = { ...x, where: 'kept', path: '', changed: 0, at: (x.at || 0) + 7 };
        put('lost body ' + x.id, flBodyHtml(id, not(lost, { gone: true })));
        const pic = { ...x, type: 'image', where: 'kept', path: '', changed: 0 };
        put('pic again ' + x.id, String(!!flThing(id, pic).url() && flThing(id, pic).url() !== flThing(id, { ...pic, version: 'another' }).url()));
        // (a picture of the page's own folder, by leave of the page; a name with what an address is made of in it)
        put('part ' + x.id, new ShThing({ from: flThing(id, of).from, path: 'docs/a b&item=x.png', beside: of.path }).url());
      }
    }
    route.item = '';
    FS.edit = null;
  }
  // (what was removed, as the line at the foot says it)
  for (const g of __in.gone) {
    FS.gone = [{ how: 'drop', id: g.id, item: g.item, name: g.name, undo: g.undo, at: Date.now() }];
    route = { name: 'files', id: g.id, item: '' };
    put('foot ' + g.item, flFoot());
  }
  FS.gone = [];
  // (the overview's line of a matter's pages and files)
  for (const r of __in.over.rows) put('kept ' + r.id, ovKept(r));
}
`;
given.__text = "'use strict';\n" + real + '\n' + read('files.js') + '\n' + driver;
with (world) { eval(__text); }
console.log(JSON.stringify(out));
