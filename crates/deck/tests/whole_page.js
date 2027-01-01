// The whole page as a browser loads it, in one shared scope: every script of web/index.html in its order, then the scripts
// of the built-in plugins named, over a page that only knows its elements' ids. For the tests of what goes through more
// than one script: crates/machine/tests/frame_page.js, crates/reviews/tests/briefing_page.js, pack_anew_page.js, product_page.js.
//
// require('…/whole_page.js')({root: the repository, plugins: [ids, in their order; `id/file` another script of one's]}) answers frame(mobile, hash, more):
// `kept` what the browser had kept, `keeps` that it goes on keeping, `held` what it holds for this window until it is shut
// (without it the page can hold nothing there), `append` what is done with a script put on the page, `brief` that this
// browser is signed in for this time only.
// The scripts of each frame are read by the engine as its own: what it has learned of one frame's globals is not taken for
// another's, which would then not see what the first had not.
'use strict';

const fs = require('fs'), vm = require('vm');
const { Page } = require('../../publish/tests/small_page.js');

let frames = 0;
module.exports = function wholePage(input) {
const read = f => fs.readFileSync(`${input.root}/${f}`, 'utf8');
const index = read('web/index.html'), scripts = [...index.matchAll(/<script src="([^"]+)"/g)].map(m => 'web/' + m[1]);
const nothing = () => {};

function frame(mobile, hash, { kept = {}, keeps, held, append, brief } = {}) {
  const heard = {}, ids = {}, asked = [], focused = [], waits = [], media = [], sized = new Set(), noted = [], fits = (q, small) => (q.includes('max-width') ? small : !small && q.includes('min-width'));
  class Element {
    constructor(id = '') { Object.assign(this, { id, style: { setProperty: nothing, removeProperty: nothing }, dataset: {}, hears: {}, clientWidth: 400, offsetWidth: 120, hidden: false, value: '', html: '', own: [], tagName: 'DIV', isConnected: true, classList: { toggle: nothing, add: nothing, remove: nothing, contains: () => false } }); }
    get parentNode() { return new Element(); }
    get children() { return [0, 1, 2].map(() => new Element()); }
    get firstChild() { return new Element(); }
    focus() { document.activeElement = this; focused.push(this.id); }
    get innerHTML() { return this.html; }
    set innerHTML(v) { for (const k of this.own) delete ids[k]; this.own = []; this.html = v; this.insertAdjacentHTML('', v); }
    insertAdjacentHTML(_, v) { for (const [tag, id] of v.matchAll(/<[^>]*\sid="([^"]+)"[^>]*>/g)) { const n = ids[id] = new Element(id); this.own.push(id); n.hidden = / hidden[ >]/.test(tag); } }
    // (what is written in it by the person)
    typed(v) { this.value = v; for (const f of this.hears.input || []) f({ target: this }); }
    addEventListener(k, f) { (this.hears[k] = this.hears[k] || []).push(f); } setAttribute() {} removeAttribute() {} getAttribute() { return ''; } querySelector(s) { return /^\.(k-|hands|n$|va$|nd$|pc$)/.test(s) ? new Element() : null; } querySelectorAll() { return []; } closest() { return null; } contains() { return false; }
    appendChild() {} prepend() {} remove() {} blur() {} scrollIntoView() {} getBoundingClientRect() { return { top: 0, left: 0, width: 0, height: 0 }; }
  }
  const root = new Element(), app = new Element(), edge = new Element(), body = new Element();
  body.tagName = 'BODY'; if (brief) root.dataset.brief = '1'; if (append) body.appendChild = append; root.insertAdjacentHTML('', index);
  // (one that hears a thing on its way down hears it before those that hear it on its way up)
  const listen = (k, f, how) => { const all = heard[k] = heard[k] || Object.assign([], { early: 0 }); if (how === true || (how && how.capture)) all.splice(all.early++, 0, f); else all.push(f); };
  // (what is asked for by more than an id: the page's frame, and the two menus' lines and buttons, by the words asked with)
  const document = { documentElement: root, body, head: new Element(), activeElement: body, hidden: false, visibilityState: 'visible', hasFocus: () => true, createElement: () => new Element(),
    querySelector: s => (s === '.app' ? app : s === '.side-edge' ? edge : /^#[\w-]+$/.test(s) ? ids[s.slice(1)] || null : /menuitem|data-k(places|menu)|^\.entry$/.test(s) ? new Element(s) : null),
    querySelectorAll: () => [], getElementById: k => ids[k] || null, addEventListener: listen, dispatchEvent: e => { for (const f of heard[e.type] || []) f(e); } };
  const world = vm.createContext({ console, document, CustomEvent: class { constructor(type, o) { this.type = type; this.detail = (o || {}).detail; } }, navigator: { language: 'zh-CN', userAgent: 'test' }, localStorage: { getItem: k => kept[k] ?? null, setItem: keeps ? (k, v) => { kept[k] = String(v); } : nothing, removeItem: keeps ? k => { delete kept[k]; } : nothing },
    location: { hash, origin: 'https://example.invalid', reload: nothing,
      // (to another of the page's own addresses: it is told of it a moment after, as by a link)
      replace: to => { if (/^#/.test(to)) { world.location.hash = to; setImmediate(() => tell('hashchange', {})); } } },
    matchMedia: q => { const m = { q, matches: fits(q, mobile), hears: [], addEventListener: (_, f) => { m.hears.push(f); } }; media.push(m); return m; },
    setInterval: nothing, clearInterval: nothing, setTimeout: nothing, clearTimeout: nothing, requestAnimationFrame: nothing, getComputedStyle: () => ({ getPropertyValue: () => '' }), addEventListener: listen, removeEventListener: nothing,
    innerWidth: mobile ? 390 : 1440, innerHeight: 844, performance, crypto: globalThis.crypto, URL, Headers, AbortController, TextEncoder, TextDecoder, AbortSignal,
    // (a value in a selector's quotes is read as it stands by the elements of small_page.js: nothing to escape)
    CSS: { escape: String, supports: () => false }, open: nothing,
    // (what is asked of the deck waits until it is answered: named by its path, or by what it asks to be done)
    fetch: (url, o = {}) => new Promise(ok => { const sent = o.body ? JSON.parse(o.body) : null; asked.push(String(url)); waits.push({ what: (sent && sent.do) || String(url).split('?')[0], url: String(url), sent, ok }); }), Element, HTMLElement: Element,
    ResizeObserver: class { constructor(f) { this.f = f; this.on = new Set(); sized.add(this); } observe(el) { this.on.add(el); } disconnect() { this.on.clear(); } }, MutationObserver: class { constructor(f) { noted.push(f); } observe() {} disconnect() {} } });
  if (held) world.sessionStorage = { getItem: k => held[k] ?? null, setItem: (k, v) => { held[k] = String(v); }, removeItem: k => { delete held[k]; } };
  world.window = world;
  world.history = { replaceState: (_, __, to) => { world.location.hash = to; } };
  const run = (src, filename = 'test') => vm.runInContext(src, world, { filename }), nth = ++frames, load = f => run(`${read(f)}\n// ${nth}`, f);
  for (const f of scripts) load(f);
  for (const p of input.plugins) { const [of, file = of] = p.split('/'); load(`crates/${of}/web/${file}.js`); }
  const tell = (k, e) => { for (const f of (heard[k] || []).slice()) { f(e); if (e && e.over) break; } };
  // (from now on the elements of these ids are real ones, of crates/publish/tests/small_page.js: what is put into them is
  // parsed, typed in and pressed, and one of them may have the keyboard. MARKUP: what stands in each at first. ALL: they
  // are the whole page, and whatever is asked for is looked for in them)
  const real = (markup, all) => {
    const page = new Page(), was = document.querySelector;
    page.body.innerHTML = Object.entries(markup).map(([id, html]) => `<div id="${id}">${html}</div>`).join('');
    page.fire = (type, target, more) => { const e = { target, preventDefault: nothing, stopPropagation: nothing, stopImmediatePropagation() { e.over = true; }, ...more }; tell(type, e); };
    page.listen = listen;
    if (all) { document.createElement = tag => page.make(tag); document.body = page.body; }
    document.querySelector = s => ((all || /^(#[\w-]+( \.[\w-]+)?|\[data-[\w-]+\])$/.test(s)) && page.body.querySelector(s)) || (all && !/^(#[\w-]+|\.app|\.side-edge)$/.test(s) ? null : was(s));
    document.querySelectorAll = s => (all || /^\[data-[\w-]+\]$/.test(s) ? page.body.querySelectorAll(s) : []);
    document.getElementById = id => [...page.body.inside()].find(x => x.id === id) || ids[id] || null;
    Object.defineProperty(document, 'activeElement', { get: () => page.active, set: nothing });
    return page;
  };
  const of = what => waits.filter(w => w.what === what);
  // (the window made as narrow as a phone's (SMALL), or wide)
  const turn = small => { world.innerWidth = small ? 390 : 1440; const all = media.filter(m => m.matches !== fits(m.q, small)); for (const m of all) m.matches = !m.matches; for (const m of all) for (const f of m.hears) f(m); };
  return { world, run, load, ids, asked, focused, body, document, tell, turn, real, grew: el => { for (const o of sized) if (o.on.has(el)) o.f([{ target: el }]); },
    // (something of the page's outermost element was changed, its colours: those that watch it are told)
    marked: () => { for (const f of noted) f([]); }, waiting: what => of(what).length, urls: what => of(what).map(w => w.url),
    // (until what was begun has come to where it waits for something)
    quiet: async () => { for (let n = 0; n < 6; n++) await new Promise(f => setImmediate(f)); },
    // (V answers the oldest of what waits by that name, or the NTH after it, with STATUS. Answers what was sent with it)
    answer: async (what, v, nth = 0, status = 200) => { const w = of(what)[nth]; if (!w) throw new Error(`${what} was not asked for`); waits.splice(waits.indexOf(w), 1); w.ok({ ok: status < 400, status, headers: new Headers(), json: async () => JSON.parse(JSON.stringify(v)), text: async () => JSON.stringify(v) }); for (let n = 0; n < 6; n++) await new Promise(f => setImmediate(f)); return w.sent; },
    // (the mouse pressed on the page, and let go: then what a press does (ACT), then what the page had put off until after it)
    down: (target = body) => tell('pointerdown', { pointerType: 'mouse', button: 0, target }),
    up: (target = body, act = nothing) => { const was = world.setTimeout, later = []; world.setTimeout = (f, ms) => { if (!ms) later.push(f); }; tell('pointerup', { pointerType: 'mouse', button: 0, target }); act(); world.setTimeout = was; for (const f of later) f(); },
    // (the deck's first answer, with what is GIVEN of it)
    state: (given = {}) => { world.given = given; run(`S = { sessions: [{ id: 'claude:a', name: 'one', title: 'One <b>', kind: 'claude', state: 'idle', cwd: '/a' }], kept: [{ id: 's-1', kind: 'claude', title: 'One <b>', folder: '/a', show: 'a', live: 'claude:a', at: 100, conv: 'a' }],
      spaces: [], workspaces: [], projects: {}, groups: {}, tasks: [], queue: [], boards: {}, talk: [], events: [], ...given }; lastOk = Date.now(); render();`); } };
}
return frame;
};
