// The world publish.js is run in by the tests of its page (publish_page.js, live.js): the script whole, as the browser
// runs it after the page's own scripts, with the page's own esc, ago and the workflows page's dkWfTxt and dkSee from
// desk.js, its Markdown (md.js whole) and the address of a matter's file (files.js); the rest of what it names is given
// here, and a name it uses that is not given is an error, so that nothing is drawn by a stand-in without this file saying
// so. (not strict: `with` gives the script its names)
//
// inWorld(input, driver, more): `input` {"web": the page's folder, "publish_js": the plugin's script}; `driver` text run
// after the script, where its own names can be used; `more(given)` what else is given, or given otherwise. Answers the
// names given, as the script and the driver left them.

const fs = require('fs');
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

module.exports = function inWorld(input, driver, more) {
  const read = name => fs.readFileSync(input.web + '/' + name, 'utf8'), app = read('app.js'), desk = read('desk.js');
  const real = [
    line(app, 'const esc = '), block(app, 'function ago('), line(app, 'const agoT = '),
    line(desk, 'const DKPLUG = '), line(desk, 'const dkHref = '), line(desk, 'const dkWfTxt = '),
    line(desk, 'const DKUNSEEN = '), line(desk, 'const dkSee = '),
    line(read('files.js'), 'function flFileUrl('), read('md.js'),
  ].join('\n');
  const kept = {}, given = {};
  Object.assign(given, {
    window: { parseRoute: () => ({ name: '' }), build() {}, render() {}, dkCrumb: () => '' },
    document: { addEventListener(t, f) { (given.__on[t] = given.__on[t] || []).push(f); }, hidden: true, activeElement: null, getElementById: () => null },
    location: { hash: '' },
    store: { get: (k, d) => (k in kept ? kept[k] : d), set: (k, v) => { kept[k] = v; } },
    S: { sessions: [] }, DK: { surf: { piles: [] } }, DKP: [], DKX: { brief: () => '', briefSig: () => 0 }, LANG: 'zh', EN: {},
    route: { name: 'publish', view: 'content', m: '' },
    tt: (zh, en) => (given.LANG === 'en' ? en : zh),
    t: (zh, more) => (more ? zh.replace(/\{(\w+)\}/g, (_, k) => more[k]) : zh),
    dkOn: () => false, dkPlugged() {}, toast() {}, render() {}, build() {}, phone: () => false, underPress: () => false,
    dkK: id => `#/k/${encodeURIComponent(id)}`, $: () => null, dkFrame: b => b, __on: {},
    // (a picture opened large, show.js: what it is asked to show is kept; and of marks an agent writes with a colon it knows none)
    ShThing: class { constructor(o) { Object.assign(this, o); } }, shOpen: x => given.__opened.push(x), __opened: [], shKnows: () => false,
  }, more(given));
  const world = new Proxy(given, {
    has: (t, k) => typeof k === 'string' && (k in t || !(k in globalThis)),
    get: (t, k) => {
      if (k === Symbol.unscopables) return undefined;
      if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
      return t[k];
    },
    set: (t, k, v) => { t[k] = v; return true; },
  });
  given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.publish_js, 'utf8') + '\n' + driver;
  with (world) { eval(__text); }
  return given;
};
