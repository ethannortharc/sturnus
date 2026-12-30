// The whole page as a browser loads it (whole_page.js) with what a conversation or a file shows drawn in it, for the
// scripts show_page.js and office_page.js, one scene a run.
//
// stdin: {"root": the repository, "scene": which, "phone": on a phone, "answers": {what was asked for: {status, headers,
//         body in base64}}, …: what the scene wants}
// stdout: {"asks": [[address, the part of it that is asked for], …]}: what the page asked the deck for and has no answer to
//         yet (tests/kept.rs has the deck answer it, and runs the scene again); without any, "ok"; or it ends with what
//         was not so
'use strict';

const assert = require('assert'), fs = require('fs'), vm = require('vm');
const t = JSON.parse(fs.readFileSync(0, 'utf8')), asks = [];
const frame = require('./whole_page.js')({ root: t.root, plugins: [] });
const turn = () => new Promise(f => setImmediate(f));
// (a page of HTML read, as far as frame.js asks: its links and its templates, and it written out again)
const written = el => el.parts.map(x => { if (typeof x === 'string') return /^(SCRIPT|STYLE)$/.test(el.tagName) ? x : x.replace(/&/g, '&amp;').replace(/</g, '&lt;'); const tag = x.tagName.toLowerCase(); return `<${tag}${Object.entries(x.attrs).map(([k, v]) => ` ${k}="${v.replace(/&/g, '&amp;').replace(/"/g, '&quot;')}"`).join('')}>${/^(IMG|BR|HR|INPUT|LINK|META|COL)$/.test(x.tagName) ? '' : `${written(x)}</${tag}>`}`; }).join('');
const reader = page => class {
  parseFromString(text) {
    const doc = page.make('div');
    doc.innerHTML = text.replace(/^\s*<!doctype[^>]*>/i, '');
    for (const l of doc.querySelectorAll('link, template')) { l.rel = l.attrs.rel || ''; l.content = l; }
    return { doctype: /^\s*<!doctype/i.test(text), querySelectorAll: x => doc.querySelectorAll(x), documentElement: { get outerHTML() { return written(doc); } }, head: { innerHTML: '' }, body: { get innerHTML() { return written(doc); } } };
  }
};

// The page at HASH. What it asks for: its own files are there, and the deck's answers are those given. What stands in a
// frame says how high it is, as one does once it is drawn.
function open(hash = '#/', state) {
  const p = frame(!!t.phone, hash, { keeps: true, append: () => {} }), page = p.real({ view: '', ks: '', crumbs: '', toasts: '', rail: '', side: '', conn: '<span></span>' }, true), { body } = page, said = [], w = p.world, see = p.run('shSee'), seen = new Set(), later = new Map();
  let timers = 0;
  // (what waits for nothing but its turn gets it; what waits for a time to pass gets it when a scene says that it has: `later`)
  Object.assign(w, { Blob, Response, btoa, atob, DecompressionStream, DOMParser: reader(page), setTimeout: (f, ms) => { if (ms) later.set(++timers, [f, ms]); else setImmediate(f); return ms ? timers : 0; }, clearTimeout: id => { later.delete(id); }, console: { ...console, error: (...a) => { throw new Error(`the page complains: ${a.map(x => (x && x.stack) || x).join(' ')}`); } } });
  // (the answer to URL, or none yet)
  const answer = (url, range) => {
    const what = url + (range ? ' ' + range : ''), a = o_.answers[what] || (t.answers || {})[what];
    if (!a && /^\/api\/(?:transcript|step|shown)\b/.test(url)) asks.push([url, range || '']);  // (what else the page wants to know stays unanswered)
    return a;
  };
  w.fetch = async (url, o = {}) => {
    url = String(url);
    if (!url.startsWith('/api/')) return new Response(fs.readFileSync(`${t.root}/web/${url.split('?')[0]}`));
    if (o_.hold) await o_.hold(url);  // (a scene may have it wait)
    const a = answer(url, o.headers && o.headers.Range);
    if (a) return new Response(typeof a.body === 'string' ? Buffer.from(a.body, 'base64') : a.body, { status: a.status || 200, headers: a.headers || {} });
    return new Promise(() => {});
  };
  Object.assign(p.document, { compatMode: 'CSS1Compat', createElementNS: (_, tag) => page.make(tag), createTextNode: data => ({ nodeType: 3, data }) });  // (the formulas ask)
  w.URL.createObjectURL = () => `blob:${said.push(['blob']) }`;
  w.open = (...a) => said.push(['open', ...a]);
  w.toast = (words, ok) => said.push(['toast', words, ok]);
  p.document.head.appendChild = el => { if (el.src) p.load('web/' + el.src); setImmediate(() => el.onload && el.onload()); };
  const o_ = {
    p, page, body, said, answers: {}, run: p.run,
    // (until nothing more happens: each place begins, as it does in a browser once it stands on the page, and each page in a
    // frame that has not said its height yet says it)
    quiet: async () => {
      for (let i = 0; i < 40; i++) {
        await turn();
        for (const el of body.querySelectorAll('x-show')) if (el.shRow === undefined) see(el);
        for (const x of body.querySelectorAll('img, video, audio')) {
          const src = (x.src || x.attrs.src || '').split('#')[0];
          if (!src || seen.has(x)) continue;
          const a = src.startsWith('/api/') ? answer(src) : { status: 200 };
          seen.add(x);
          if (a) page.fire((a.status || 200) < 400 ? (x.tagName === 'IMG' ? 'load' : 'loadedmetadata') : 'error', x);
        }
        for (const f of body.querySelectorAll('iframe')) if (!f.contentWindow) { f.contentWindow = { name: 'page', postMessage: m => said.push(['told', m]) }; await turn(); o_.tells(f, { shown: 'high', high: 300 }); }
      }
    },
    tells: (f, data, from) => p.tell('message', { source: from || f.contentWindow, data }),
    // (nothing of what an agent wrote became markup: MARK would be an element)
    clean: () => { const bad = [...body.inside()].filter(e => e.tagName === 'XSS' || Object.keys(e.attrs).some(k => /^on/.test(k))); assert(!bad.length, `markup: ${bad.map(e => `<${e.tagName} ${Object.keys(e.attrs)}> in <${e.up.tagName} class="${e.up.attrs.class}">`)}`); },
    all: s => body.querySelectorAll(s), one: s => { const l = body.querySelectorAll(s); assert.strictEqual(l.length, 1, `${l.length} of ${s}`); return l[0]; },
    press: async el => { page.press(typeof el === 'string' ? o_.one(el) : el); await o_.quiet(); },
    // (the time has passed for all that wait for it, in MOST ms or less: how long each did)
    later: async (most = Infinity) => { const due = [...later].filter(([, [, ms]]) => ms <= most); for (const [id] of due) later.delete(id); for (const [, [f]] of due) f(); await o_.quiet(); return due.map(([, [, ms]]) => ms); },
  };
  if (state) p.state(state);
  return o_;
}
const say = el => el.textContent.replace(/\s+/g, ' ').trim();
const has = (text, ...words) => { for (const x of words) assert(text.includes(x), `no ${JSON.stringify(x)} in ${JSON.stringify(text.slice(0, 1500))}`); };

// (what is drawn of a place: the place of KIND whose language, tool or name is WHAT, the NTH of them)
const placeOf = (o, kind, what, nth = 0) => { const l = o.all(`x-show[kind="${kind}"]`).filter(e => what === undefined || [e.dataset.lang, e.dataset.name, e.dataset.src].includes(what)); assert(l[nth], `no ${kind} ${what} ${nth}`); return l[nth]; };
// (a frame of a page: nothing but its scripts and its forms, no way out by its own rules, and HTML within; gives the page inside)
function frames(o, f, html) {
  assert.deepStrictEqual([f.attrs.sandbox, f.attrs.referrerpolicy, f.attrs.src, f.src], ['allow-scripts allow-forms', 'no-referrer', undefined, undefined]);
  const [, rules, inner] = /^<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="([^"]*)">[\s\S]*<iframe sandbox="allow-scripts allow-forms" srcdoc="([^"]*)"><\/iframe>$/.exec(f.srcdoc);
  for (const r of ["default-src 'none'", "frame-src 'none'", 'connect-src blob: data:', "form-action 'none'", "base-uri 'none'", "object-src 'none'"]) assert(rules.split('; ').includes(r), `${r} in ${rules}`);
  const page = inner.replace(/&(amp|lt|gt|quot|#39);/g, (_, k) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" }[k]));
  has(page, html);
  return page;
}

// The time of all that stands in one another, the deck's and that of the pages in its frames: what waits for some of it stands
// in one line. Every sixteen thousandths of a second it is drawn, and what has another size by then is told so (EYES)
function clockOf(o) {
  const w = o.p.world, due = [], eyes = [], was = [w.setTimeout, w.clearTimeout], start = o.run('Date.now()');
  let now = 0, n = 0;
  const drop = id => { const i = due.findIndex(x => x[1] === id); if (i >= 0) due.splice(i, 1); }, wait = (g, ms = 0) => { due.push([now + ms, ++n, g]); return n; };
  w.setTimeout = (g, ms) => (ms ? -wait(g, ms) : was[0](g, ms)); w.clearTimeout = id => (id < 0 ? drop(-id) : was[1](id));
  o.run('x => { Date.now = x; }')(() => start + now);
  return { eyes, wait, drop, now: () => now, go(ms) {
    for (let end = now + ms, tick = now, i = 0; ; i++) {
      assert(i < 2e5, 'it never comes to rest');
      due.sort((x, y) => x[0] - y[0] || x[1] - y[1]);
      if (due.length && due[0][0] <= Math.min(tick, end)) { const [at, , g] = due.shift(); now = Math.max(now, at); g(); continue; }
      if (tick > end) { now = end; return; }
      now = Math.max(now, tick); tick += 16;
      for (const eye of eyes) eye();
    }
  } };
}
// A page in its frame F, all three that stand in one another as they are: the deck's side (web/frame.js), the frame between,
// and what the deck puts at the head of the page (web/frame-in.js). What a browser makes of the page is for PLAN to say, in a
// window so wide, so long after it began, and so high (whether only tried so wide, whether with a bar at its side): how HIGH it
// comes out, and where it is not as every page is, how WIDE (as its place: the window, less that bar), the height of its
// outermost BOX (it has the window's), of a body that moves by itself (OWN), how FAR down something of it stands that is in
// none of its boxes (and how far its elements go, where that is less, [to the right, down]: ENDS; and what a rule of its styles
// puts there, words or none, on a ground: MADE), what it does with what stands out (CUT), how far there is something to be SEEN, [to the right, down], and whether that is a picture (PIC) and no words, or in a box that
// moves by itself, up and down, and ends there (WITHIN: so does the last of it, once the box was moved to its end), where
// something with a ground of its own stands (GROUND: its left, top, right and bottom), and whether nothing tells of its changes
// (MUTE), as of those that a pointer over it brings.
// `pass`: time goes by, until it has come to rest and stays so, and all that is to be seen of it can be got to; `go`: so much
// of it. `moves`: a person moves it so far, where it lets them. `fits`: what the deck told it; `marks`: its bars, and what else
// it was marked with; `size`: its window's; `highs`: each height it has had; `went`: how often all its elements were gone through
function framed(o, f, plan) {
  const [, between, srcdoc] = /<script>([\s\S]*?)<\/script><iframe sandbox="[^"]*" srcdoc="([^"]*)">/.exec(f.srcdoc), [, head] = /<script>(window\.__shown=[\s\S]*?)<\/script>/.exec(frames(o, f, ''));
  assert(srcdoc && head);
  const clock = o.clock = o.clock || clockOf(o), began = clock.now(), fits = [], marks = new Map(), slot = { style: { cssText: '' } }, sized = [], noted = [], panel = f.style.height === '100%', nothing = () => {};
  const world = (more, size) => {
    const on = {}, w = { on, setTimeout: clock.wait, clearTimeout: clock.drop, addEventListener: (k, g) => (on[k] = on[k] || []).push(g), performance: { now: clock.now }, navigator: {}, ...more };
    w.window = w;
    ['innerWidth', 'innerHeight'].forEach((k, i) => Object.defineProperty(w, k, { get: () => size()[i] }));
    return vm.createContext(w);
  };
  const fire = (w, k, e) => { for (const g of w.on[k] || []) g(e); }, post = to => ({ postMessage: m => clock.wait(() => to(m)) });  // (a message is read when its turn comes, as in a browser)
  // (the place it has; and the page's own window: all of that, or larger and drawn smaller from its corner, so that it fills it)
  const place = () => [f.clientWidth, panel ? 800 : parseInt(f.style.height, 10)];
  let out = place(), at = out, thin = 0, was = '', seen = [], off = [0, 0], css = '', moved = 0, went = 0;
  const highs = [f.style.height], style = f.style; let height = style.height, again = 0;
  Object.defineProperty(style, 'height', { configurable: true, get: () => height, set: v => { if (v === height) again++; height = v; } });
  const drawn = () => {
    const css = slot.style.cssText, m = /^width:(\d+)px;height:([\d.]+)%;transform:scale\(([\d.]+)\);transform-origin:0 0$/.exec(css);
    assert(!css || m && Math.abs(m[1] * m[3] - out[0]) < .01 && Math.abs(m[2] * m[3] - 100) < .01, `${css} in ${out}`);
    return m ? [+m[1], out[1] * m[2] / 100] : out;
  };
  const outer = world({ parent: post(m => o.tells(f, m)), document: { documentElement: { style: {} }, querySelector: () => slot } }, () => out);
  outer.frames = [post(m => fire(inner, 'message', { data: m, source: inner.parent }))];
  const has = (k, v) => (v ? marks.get(`data-shown-${k}`) === v : marks.has(`data-shown-${k}`)), says = () => plan(thin || at[0], clock.now() - began, at[1], !!thin, has('y'));
  // (a bar takes fifteen pixels, at its side and below: in the conversation where it was given one, in the panel at its side where it is higher than that)
  const bars = () => (panel ? [says().high > at[1], false] : [has('y'), has('x')]).map(x => (x ? 15 : 0)), clear = () => (thin || at[0]) - (thin ? 0 : bars()[0]);
  const comes = () => { const c = { wide: clear(), ...says() }; return { box: c.high, far: 0, seen: [c.wide, c.high], ...c }; };
  const root = {
    getAttribute: k => (marks.has(k) ? marks.get(k) : null), hasAttribute: k => marks.has(k), setAttribute: (k, v) => { if (marks.get(k) !== v) moved++; marks.set(k, v); }, removeAttribute: k => { if (marks.delete(k)) moved++; },
    style: { get cssText() { return ''; }, set cssText(v) { thin = 0; }, setProperty: (k, v) => { assert.strictEqual(k, 'width'); thin = parseInt(v, 10); } },
    getBoundingClientRect: () => ({ height: comes().box }), get clientWidth() { return at[0] - bars()[0]; }, get clientHeight() { return at[1] - bars()[1]; },
    get scrollWidth() { const c = comes(); return Math.max(this.clientWidth, c.own ? 0 : Math.round(c.wide)); }, get scrollHeight() { const c = comes(); return Math.max(this.clientHeight, c.own ? 0 : c.high, c.far); },
  };
  const theirs = { getBoundingClientRect: () => ({ left: 0, right: clear() }), get scrollWidth() { return Math.round(comes().wide); }, get clientWidth() { return clear(); }, get offsetWidth() { return clear(); }, get scrollHeight() { return comes().high; }, get clientHeight() { const c = comes(); return c.own || c.box; } };
  const rect = ([right, bottom]) => ({ width: 9, height: 9, right: right - off[0], bottom: bottom - off[1] });
  const stands = (where, backgroundColor, more) => ({ localName: 'div', parentElement: theirs, css: { visibility: 'visible', position: 'static', overflowX: 'visible', overflowY: 'visible', backgroundImage: 'none', backgroundColor, boxShadow: 'none', content: 'none', ...more }, getBoundingClientRect: () => { const [left, top, right, bottom] = where(); return { width: right - left, height: bottom - top, right: right - off[0], bottom: bottom - off[1] }; } });
  const holds = stands(() => [0, 0, comes().aside || at[0], comes().within], 'rgba(0, 0, 0, 0)', { overflowX: 'auto', overflowY: 'auto' });
  const to = (x, y) => { const was = off.join(); off = [Math.min(x, root.scrollWidth - root.clientWidth), Math.min(y, root.scrollHeight - root.clientHeight)].map(n => Math.max(n, 0)); if (off.join() !== was) fire(inner, 'scroll', {}); };
  // (what it says itself of what stands out, and what it was marked with, which comes first)
  const rules = (x, part) => {
    const c = comes();
    if (part) return { content: x === theirs && c.made || 'none', backgroundImage: 'none', backgroundColor: 'rgb(1, 2, 3)' };
    if (x.css) return x.css;
    const [it, own] = x === theirs ? ['body', c.cut ? [c.cut, 'auto'] : c.own ? ['auto', 'auto'] : ['visible', 'visible']] : ['html', c.own ? ['hidden', 'hidden'] : ['visible', 'visible']];
    let [across, down] = own;
    if (has('cut', it)) { across = 'hidden'; if (down === 'visible') down = 'auto'; }
    if (has('still', it)) { down = 'hidden'; if (across === 'visible') across = 'auto'; }
    return { marginTop: '0', marginBottom: '0', marginRight: '0', overflowX: across, overflowY: down };
  };
  class Element { get innerHTML() { return ''; } set innerHTML(v) {} get outerHTML() { return ''; } set outerHTML(v) {} insertAdjacentHTML() {} setAttribute() {} attachShadow() {} }
  class HTMLElement extends Element { focus() {} click() {} }
  const inner = world({
    parent: post(m => fire(outer, 'message', { data: m, source: outer.frames[0] })), Element, HTMLElement, HTMLLinkElement: class extends HTMLElement { get rel() { return ''; } set rel(v) {} }, HTMLAnchorElement: class extends HTMLElement {},
    document: { documentElement: root, body: theirs, readyState: 'complete', adoptedStyleSheets: [], querySelectorAll: s => (s === 'body *' ? went++ < 0 || [stands(() => { const c = comes(); return [0, 0, ...(c.ends || [c.wide, Math.max(c.high, c.far)])]; }, 'rgba(0, 0, 0, 0)', { marginRight: '0', marginBottom: '0' }), stands(() => comes().ground || [0, 0, 0, 0], 'rgb(1, 2, 3)')] : /^img/.test(s) && comes().pic ? [{ ...stands(() => [], ''), getBoundingClientRect: () => rect(comes().seen) }] : []), querySelector: () => null, getElementById: () => null, addEventListener: nothing, write: nothing,
      createTreeWalker: () => { let left = 1; return { nextNode: () => left-- > 0, currentNode: { data: 'words', get parentElement() { return comes().within ? holds : theirs; } } }; }, createRange: () => ({ selectNodeContents: nothing, getBoundingClientRect: () => rect(comes().pic ? [9, 9] : comes().seen) }) },
    NodeFilter: { SHOW_TEXT: 4 }, getComputedStyle: rules, CSSStyleSheet: class { replaceSync(v) { css = v; } }, ResizeObserver: class { constructor(g) { sized.push(g); } observe() {} },
    MutationObserver: class { constructor(g) { this.g = g; } observe(_, how) { if (how.characterData) noted.push(this.g); } },
    history: { pushState: nothing, replaceState: nothing }, URL: { revokeObjectURL: nothing }, localStorage: { length: 0 }, sessionStorage: { length: 0 }, CustomEvent: class {}, dispatchEvent: nothing, scrollTo: o => { assert.strictEqual(o.behavior, 'instant'); to(o.left, o.top); },
  }, () => at);
  ['scrollX', 'scrollY'].forEach((k, i) => Object.defineProperty(inner, k, { get: () => off[i] })); theirs.scrollLeft = theirs.scrollTop = 0;
  f.contentWindow = post(m => { if (typeof m.shownFit === 'number') fits.push(m.shownFit); fire(outer, 'message', { data: m, source: outer.parent }); });
  vm.runInContext(between, outer); vm.runInContext(head, inner);
  for (const it of ['html[data-shown-cut=html]', 'html[data-shown-cut=body] body', ...(panel ? [] : ['html[data-shown-still=html]', 'html[data-shown-still=body] body'])]) assert(css.replace(/\s/g, '').includes(it.replace(' ', '')) || css.includes(it), `${it} in ${css}`);
  clock.eyes.push(() => {
    const is = place();
    if (is.join() !== out.join()) { out = is; fire(outer, 'resize', {}); }
    const now = drawn();
    if (now.join() !== at.join()) { at = now; fire(inner, 'resize', {}); }
    // (its own size is another; or what is in it is, by itself: a script changed something then)
    const c = comes(), box = [at[0], c.box].join(), here = [at, [...marks]].join(), it = [c.wide, c.high, c.far].join();
    if (box !== was) { was = box; for (const g of sized) g(); }
    if (here === seen[0] && it !== seen[1] && !c.mute) for (const g of noted) g([]);
    seen = [here, it]; to(...off);
    if (f.style.height !== highs[highs.length - 1]) highs.push(f.style.height);
  });
  const is = () => [fits.length, highs.length, f.style.height, moved, [...marks].join()];
  const pass = (ms = 8000) => {
    clock.go(ms); const then = is(); clock.go(4000); assert.deepStrictEqual(is(), then, 'it has come to rest: what it was told, its heights, its marks');
    assert(again < 2, 'a height it has is not written once more, but for the first');
    const c = comes(), end = [Math.min(c.seen[0], c.wide), c.within || c.seen[1]], gone = [root.clientWidth, root.clientHeight].map((x, i) => end[i] - x), more = [gone[0] > 4 && !c.cut, gone[1] > 4 && !c.own], held = [has('cut'), has('still')];
    // (what is out there can be got to, and there is a bar that says so, but for the margin that a box within was put lower by)
    if (!c.mute) for (const i of [0, 1]) assert(!(held[i] && (off[i] || more[i])) && (panel || !more[i] || has('xy'[i]) || i && c.within && gone[1] <= 12), `out of reach: ${c.seen} in ${[root.clientWidth, root.clientHeight]}, moved by ${off}, marks ${[...marks.keys()]}`);
  };
  return { pass, highs, went: () => went, to, off: () => off, moves: (x, y) => { to(has('cut') ? off[0] : x, has('still') ? off[1] : y); return off; }, go: clock.go, fits, size: () => at[0], tall: () => at[1], marks: () => [...marks.keys()].map(k => k.replace('data-shown-', '')).sort().join(' '), tells: m => inner.parent.postMessage(m),
    // (a person at it: K, a press or a wheel turned)
    hand: k => fire(inner, k, { type: k, target: { closest: () => null } }) };
}

// (one scene of those a script has, and what came of it)
function run(scenes) {
  (async () => {
    await scenes[t.scene]();
    console.log(JSON.stringify(asks.length ? { asks } : 'ok'));
    process.exit(0);
  })().catch(e => { console.error(e && e.stack || e); process.exit(1); });
}
module.exports = { t, asks, turn, open, say, has, placeOf, frames, framed, run };
