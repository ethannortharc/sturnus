// The whole page as a browser loads it, in one shared scope: every script of web/index.html in its order, the other
// built-in plugins' scripts, then this plugin's, over a page that only knows its elements' ids. For tests/frame.rs:
// where the way in to 「统计」 is (the row, the strip, a phone's menu, search) with the plugin and without it, a page
// opened at its address before the deck's first word, the addresses a session's row leads to, the row's ··· menu, and
// what the usage plugin counts at the start.
//
// stdin: {"root": the repository, "plugins": [the other built-in plugins' ids, in their order], "phone": bool, "bare": without
//         this plugin}
// stdout: one object: each case's name → what was there. One page a run: several in one process share what the engine
//         has learned of their globals, and one then does not see what another had not

const fs = require('fs'), vm = require('vm');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = f => fs.readFileSync(`${input.root}/${f}`, 'utf8');
const index = read('web/index.html'), scripts = [...index.matchAll(/<script src="([^"]+)"/g)].map(m => 'web/' + m[1]);
const nothing = () => {};

function frame(mobile, hash, { kept = {}, append } = {}) {
  const heard = {}, ids = {}, asked = [], focused = [];
  class Element {
    constructor(id = '') { Object.assign(this, { id, style: { setProperty: nothing, removeProperty: nothing }, dataset: {}, clientWidth: 400, offsetWidth: 120, hidden: false, value: '', html: '', own: [], tagName: 'DIV', isConnected: true, classList: { toggle: nothing, add: nothing, remove: nothing, contains: () => false } }); }
    get parentNode() { return new Element(); }
    get children() { return [0, 1, 2].map(() => new Element()); }
    get firstChild() { return new Element(); }
    focus() { document.activeElement = this; focused.push(this.id); }
    get innerHTML() { return this.html; }
    set innerHTML(v) { for (const k of this.own) delete ids[k]; this.own = []; this.html = v; this.insertAdjacentHTML('', v); }
    insertAdjacentHTML(_, v) { for (const [tag, id] of v.matchAll(/<[^>]*\sid="([^"]+)"[^>]*>/g)) { const n = ids[id] = new Element(id); this.own.push(id); n.hidden = / hidden[ >]/.test(tag); } }
    addEventListener() {} setAttribute() {} removeAttribute() {} getAttribute() { return ''; } querySelector(s) { return /^\.(k-|hands|n$|va$|nd$|pc$)/.test(s) ? new Element() : null; } querySelectorAll() { return []; } closest() { return null; } contains() { return false; }
    appendChild() {} prepend() {} remove() {} blur() {} scrollIntoView() {} getBoundingClientRect() { return { top: 0, left: 0, width: 0, height: 0 }; }
  }
  const root = new Element(), app = new Element(), edge = new Element(), body = new Element();
  body.tagName = 'BODY'; if (append) body.appendChild = append; root.insertAdjacentHTML('', index);
  const listen = (k, f) => { (heard[k] = heard[k] || []).push(f); };
  // (what is asked for by more than an id: the page's frame, and the two menus' lines and buttons, by the words asked with)
  const document = { documentElement: root, body, head: new Element(), activeElement: body, hidden: false, visibilityState: 'visible', hasFocus: () => true, createElement: () => new Element(),
    querySelector: s => (s === '.app' ? app : s === '.side-edge' ? edge : /^#[\w-]+$/.test(s) ? ids[s.slice(1)] || null : /menuitem|data-k(places|menu)|^\.entry$/.test(s) ? new Element(s) : null),
    querySelectorAll: () => [], getElementById: k => ids[k] || null, addEventListener: listen, dispatchEvent: e => { for (const f of heard[e.type] || []) f(e); } };
  const world = vm.createContext({ console, document, CustomEvent: class { constructor(type, o) { this.type = type; this.detail = (o || {}).detail; } }, navigator: { language: 'zh-CN', userAgent: 'test' }, localStorage: { getItem: k => kept[k] ?? null, setItem: nothing, removeItem: nothing },
    location: { hash, origin: 'https://example.invalid', replace: nothing, reload: nothing }, matchMedia: q => ({ matches: q.includes('max-width') ? mobile : !mobile && q.includes('min-width'), addEventListener: nothing }),
    setInterval: nothing, clearInterval: nothing, setTimeout: nothing, clearTimeout: nothing, requestAnimationFrame: nothing, getComputedStyle: () => ({ getPropertyValue: () => '' }), addEventListener: listen, removeEventListener: nothing,
    innerWidth: mobile ? 390 : 1440, innerHeight: 844, performance, URL, Headers, AbortController, TextEncoder, TextDecoder, fetch: url => { asked.push(String(url)); return new Promise(nothing); }, Element, HTMLElement: Element,
    ResizeObserver: class { observe() {} disconnect() {} }, MutationObserver: class { observe() {} disconnect() {} } });
  world.window = world;
  const run = (src, filename = 'test') => vm.runInContext(src, world, { filename }), load = f => run(read(f), f);
  for (const f of scripts) load(f);
  for (const p of input.plugins) load(`crates/${p}/web/${p}.js`);
  return { world, run, load, ids, asked, focused, body, document, tell: (k, e) => { for (const f of heard[k] || []) f(e); },
    state: () => run(`S = { sessions: [{ id: 'claude:a', name: 'one', title: 'One <b>', kind: 'claude', state: 'idle', cwd: '/a' }], kept: [{ id: 's-1', kind: 'claude', title: 'One <b>', folder: '/a', show: 'a', live: 'claude:a', at: 100, conv: 'a' }],
      spaces: [], workspaces: [], projects: {}, groups: {}, tasks: [], queue: [], boards: {}, talk: [], events: [] }; lastOk = Date.now(); render();`) };
}

const MINE = 'crates/machine/web/machine.js', out = {};
const SAMPLE = `MC.j = { mem: { total: 1000, used: 250, swap_used: 0, level: 0 }, cpu: { share: .3, cores: 4, load: 1 }, disk: { total: 10000, left: 1000, level: 0 } };
  MC.who = mcWhoOf({ sessions: [{ id: 'claude:a', mem: 100, n: 1, cpu: 30 }], others: [{ name: 'x', mem: 30, n: 1 }] }); render();`;
const search = p => { const of = q => p.run(`kPalPages(${JSON.stringify(q)}).map(x => x.href)`); return { zh: of('统计'), en: of('machine') }; };
const mobile = input.phone, o = out;
// ---- without the plugin: no way in anywhere, and its address is the first page's
function without() {
  const bare = frame(mobile, '#/');
  bare.state();
  Object.assign(o, { search: search(bare), route: bare.run("location.hash = '#/machine'; parseRoute().name"), menu: mobile ? (bare.run('openMenu()'), bare.ids.menuBody.html.includes('machine')) : bare.ids.ks.html.includes('machine') });
}
function withIt() {
  // ---- opened at its address: the plugin's script comes, then the deck's first word
  const p = frame(mobile, '#/machine');
  o.counted_before = p.run('[...US.out.keys()]');
  p.load(MINE); p.state();
  o.cold = p.run(`[route.name, !!$('#mcWho')]`);
  // (the scripts are in, and the person goes on at once: what was opened is counted, before the first beat)
  const counted = p => p.run('[...US.out.values()].map(e => [e.n, e.d, e.o])');
  p.run('plugSay(false)'); o.counted = counted(p);
  p.run("location.hash = '#/agents'"); p.tell('hashchange', {}); o.counted_next = counted(p);
  p.run("location.hash = '#/machine'"); p.tell('hashchange', {});
  // (an address that means nothing: the first page, once the deck has said which plugins are on)
  { const n = frame(mobile, '#/no-such-page'); n.state(); n.run('plugSay(false)'); const early = counted(n); n.run('plugSay(true)'); o.nowhere = [early, counted(n)]; }
  // (the new-session page for a project is the first page, and says so itself)
  if (!mobile) { const n = frame(mobile, '#/new/one'); o.new_here = counted(n); }
  p.run(SAMPLE);
  const href = p.ids.mcWho.html.match(/<a href="([^"]+)"/)[1];
  o.row = [href, p.run(`location.hash = ${JSON.stringify(href)}; parseRoute().name`)];
  p.run("location.hash = '#/machine'");
  o.search = search(p); p.run("LANG = 'en'"); o.search_en = search(p); p.run("LANG = 'zh'");
  if (mobile) { p.run('openMenu()'); o.menu = p.ids.menuBody.html.includes('#/machine'); return; }
  o.menu = p.ids.ks.html.includes('#/machine');
  p.run('sideOff = true; kDrawSide()'); o.strip = p.ids.ks.html.includes('#/machine'); p.run('sideOff = false; kDrawSide()');
  // ---- the row's ···: shut by going elsewhere, by Escape and by a click beside it; with the keyboard the focus goes along
  const open = () => p.run('[KV.places, $("#ks").innerHTML.includes("ks-menu")]');
  const click = (sel, detail) => p.tell('click', { target: { closest: s => (s === sel ? { dataset: {} } : null), dataset: {} }, detail, preventDefault: nothing, stopPropagation: nothing });
  const escape = () => { p.document.activeElement = p.body; p.tell('keydown', { key: 'Escape', target: p.body, preventDefault: nothing, stopImmediatePropagation: nothing, stopPropagation: nothing }); };
  const did = f => { p.focused.length = 0; f(); return [open(), [...p.focused]]; };
  o.places = { mouse: did(() => click('[data-kplaces]', 1)), beside: did(() => click('nothing', 1)), keys: did(() => click('[data-kplaces]', 0)), escape: did(escape) };
  click('[data-kplaces]', 1); p.run("location.hash = '#/agents'");
  o.places.elsewhere = did(() => p.tell('hashchange', {}));
  p.run("location.hash = '#/machine'"); p.tell('hashchange', {});
  // (gone to the desk with a small menu open: none is left open behind it, where Escape is the desk's)
  o.desk = ['[data-kplaces]', '[data-karr]', '[data-kmenu]'].map(b => {
    p.run("location.hash = '#/k/s-1'"); p.tell('hashchange', {}); click(b, 1);
    const up = () => p.run('[KV.places, KV.arr, KV.menu].filter(Boolean).length'), was = up();
    p.run("location.hash = '#/desk'"); p.tell('hashchange', {}); return [p.run('route.name'), was, up()];
  });
  // ---- a session's head: what stands beside its title, for each page of it
  o.head = {};
  p.run("location.hash = '#/k/s-1'"); p.tell('hashchange', {});
  // (its ··· menu, with the keyboard and with the mouse)
  const menu = () => p.run('KV.menu'), used = f => { p.focused.length = 0; f(); return [menu(), [...p.focused]]; };
  o.menu_k = { keys: used(() => click('[data-kmenu]', 0)), escape: used(escape), mouse: used(() => click('[data-kmenu]', 1)) }; escape();
  p.run('delete sig.khead');
  for (const [k, up, past, tab] of [['chat', 1, 0, 'chat'], ['term', 1, 0, 'term'], ['overview', 1, 0, 'overview'], ['msgs', 1, 0, 'msgs'], ['past', 0, 1, 'chat'], ['past overview', 0, 1, 'overview'], ['nothing', 0, 0, 'chat']]) {
    p.run(`S.reports = ${past ? "{ 'claude:a': {} }" : '{}'}; kDrawHead(S.kept[0], ${up ? 'S.sessions[0]' : 'null'}, '${tab}')`);
    const nav = (p.ids.kpHead.html.match(/<nav class="seg ktabs">(.*?)<\/nav>/s) || ['', ''])[1];
    o.head[k] = [...nav.matchAll(/<a href="[^"]*" class="([^"]*)">([^<]+)<\/a>/g)].map(m => (m[1] ? '*' : '') + m[2]);
  }
}
// ---- the plugin switched off, in a browser that has no room for the new list: what it remembered of the old one is gone
// before the page is loaded anew, or the page would be loaded anew again and again
async function switchedOff() {
  const p = frame(mobile, '#/machine'), kept = { 'deck.plugins': JSON.stringify([{ id: 'machine', on: true }]) };
  let again = 0;
  p.world.fetch = async () => ({ ok: true, status: 200, headers: { get: () => null }, json: async () => ({ ok: true, plugins: [{ id: 'machine', on: false, name: 'x' }] }) });
  p.world.localStorage.removeItem = k => { delete kept[k]; };
  p.world.localStorage.setItem = () => { throw new Error('no room'); };
  p.world.location.reload = () => { again += 1; };
  await p.run("PLUG.loaded.add('machine'); plugLoad()");
  o.off = [again > 0, Object.keys(kept)];
}
// ---- the script does not come at first: it is asked for again, once, the page is there then, and what was opened is
// counted when it is known, not before
async function comesLate() {
  const p = frame(mobile, '#/machine'), said = [], asks = [];
  let down = true;
  p.document.addEventListener('plugs', e => said.push(e.detail));
  p.world.fetch = async () => ({ ok: true, status: 200, headers: { get: () => null }, json: async () => ({ ok: true, plugins: [{ id: 'machine', on: true, name: 'x', styles: [], scripts: ['/plug/machine/machine.js'] }] }) });
  p.body.appendChild = s => { if (!s.src) return; asks.push(s.src); Promise.resolve().then(() => { if (down) return s.onerror(); p.load(MINE); s.onload(); }); };
  p.state();
  const now = () => [p.run('route.name'), asks.length, p.run('[...US.out.values()].map(e => [e.n, e.o])')];
  await p.run('plugLine'); p.run('usBeat()'); o.late = [now()];
  down = false; await Promise.all([p.run('plugLoad()'), p.run('plugLoad()')]);
  o.late.push(now(), [...said]);
}
// ---- the plugin remembered from the last time, and the deck slow to say which are on: its page is counted as soon as its
// script has run, before any beat of the counting
async function remembered() {
  const list = JSON.stringify([{ id: 'machine', on: true, scripts: ['/plug/machine/machine.js'] }]);
  const p = frame(mobile, '#/machine', { kept: { 'deck.plugins': list }, append: s => { if (s.src) Promise.resolve().then(() => { p.load(MINE); s.onload(); }); } });
  p.state(); await new Promise(r => setImmediate(r));
  o.remembered = [p.run('route.name'), p.run('[...US.out.values()].map(e => [e.n, e.o])')];
}
if (input.bare) without(); else withIt();
(input.bare ? switchedOff().then(comesLate).then(remembered) : Promise.resolve()).then(() => process.stdout.write(JSON.stringify(out)));
