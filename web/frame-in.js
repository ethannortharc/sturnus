// Inside the frame (web/frame.js puts this at the head of a page an agent made): what the page may count on by the names the
// two apps give their models, and what is told to the deck outside. It has no more rights than the page it stands in, and
// the deck takes its word for nothing.
(() => {
  'use strict';
  const me = window.__shown || {}, host = parent, root = document.documentElement;  // (the frame round this one, which hands on what is said and adds whether this page was just pressed)
  delete window.__shown;
  const say = (shown, more, hand) => host.postMessage({ shown, ...more }, '*', hand || []);
  const all = (sel, of) => [...(of || document).querySelectorAll(sel)];

  // ---------- the ways out that the rules round this page say nothing of ----------
  // (a call to another machine, and what a browser fetches ahead of time: taken away here, and in every page this one makes
  // within itself. A bar and no wall: a page that knows of it finds a way round, with what the agent wrote into it)
  function shut(plain) {
    for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection']) delete window[k];
    const text = (of, k) => { const d = Object.getOwnPropertyDescriptor(of, k); Object.defineProperty(of, k, { ...d, set(v) { d.set.call(this, v === null ? v : plain(String(v))); } }); };
    const put = Element.prototype.insertAdjacentHTML, write = document.write, set = Element.prototype.setAttribute, rel = Object.getOwnPropertyDescriptor(HTMLLinkElement.prototype, 'rel');
    const fine = v => !/(?:^|\s)(?:prerender|prefetch|preconnect|dns-prefetch)(?:\s|$)/i.test(v);
    text(Element.prototype, 'innerHTML'); text(Element.prototype, 'outerHTML');
    Element.prototype.insertAdjacentHTML = function (at, h) { put.call(this, at, plain(String(h))); };
    document.write = (...h) => write.call(document, plain(h.join('')));
    Element.prototype.setAttribute = function (k, v) { if (!(this instanceof HTMLLinkElement) || String(k).toLowerCase() !== 'rel' || fine(v)) set.call(this, k, v); };
    Object.defineProperty(HTMLLinkElement.prototype, 'rel', { ...rel, set(v) { if (fine(v)) rel.set.call(this, v); } });
    const head = '<script>(' + shut + ')(' + plain + ')<\/script>';
    const look = el => {
      for (const f of el.matches && el.matches('iframe, frame') ? [el] : el.querySelectorAll ? el.querySelectorAll('iframe, frame') : []) {
        if (/^\s*javascript:/i.test(f.getAttribute('src') || '')) f.removeAttribute('src');
        const doc = f.getAttribute('srcdoc'), at = s => (/^\s*<!doctype[^>]*>/i.exec(s) || [''])[0].length;
        if (doc !== null && !doc.startsWith(head, at(doc))) { const page = plain(doc), n = at(page); f.setAttribute('srcdoc', page.slice(0, n) + head + page.slice(n)); }
      }
    };
    const watch = at => new MutationObserver(l => { for (const m of l) { if (m.type === 'attributes') look(m.target); m.addedNodes.forEach(look); } }).observe(at, { childList: true, subtree: true, attributes: true, attributeFilter: ['src', 'srcdoc'] });
    const attach = Element.prototype.attachShadow;
    Element.prototype.attachShadow = function (how) { const r = attach.call(this, how); watch(r); return r; };
    watch(document);
  }
  shut(me.plain);

  // ---------- what a page counts on in a browser and does not have in here ----------
  // (what it keeps, for as long as it stands here; its address stays as it is)
  for (const k of ['localStorage', 'sessionStorage']) {
    try { window[k].length; } catch (e) {
      const held = new Map(), own = { getItem: n => (held.has(String(n)) ? held.get(String(n)) : null), setItem: (n, v) => { held.set(String(n), String(v)); }, removeItem: n => { held.delete(String(n)); }, clear: () => held.clear(), key: i => [...held.keys()][i] ?? null };
      Object.defineProperty(window, k, { configurable: true, value: new Proxy(own, {
        get: (o, n) => (n === 'length' ? held.size : n in o ? o[n] : held.get(n)), set: (o, n, v) => { held.set(String(n), String(v)); return true; }, has: (o, n) => n in o || held.has(n),
        deleteProperty: (o, n) => { held.delete(n); return true; }, ownKeys: () => [...held.keys()], getOwnPropertyDescriptor: (o, n) => (held.has(n) ? { value: held.get(n), writable: true, enumerable: true, configurable: true } : undefined) }) });
    }
  }
  try { document.cookie; } catch (e) { Object.defineProperty(document, 'cookie', { configurable: true, get: () => '', set: () => {} }); }
  for (const k of ['pushState', 'replaceState']) { const was = history[k]; history[k] = (state, name, url) => { try { was.call(history, state, name, url); } catch (e) { was.call(history, state, name); } }; }
  // (a box of the browser's own would hold up the whole deck: the words are said by the deck, and the page goes on)
  window.alert = text => say('note', { text: String(text === undefined ? '' : text) });
  window.confirm = text => { window.alert(text); return true; };
  window.prompt = (text, v) => (v === undefined ? null : String(v));
  // (words for the clipboard)
  const clip = {
    async writeText(text) { say('copy', { text: String(text) }); },
    async write(items) { for (const i of items) if (i.types.includes('text/plain')) return clip.writeText(await (await i.getType('text/plain')).text()); throw new DOMException('Only words can be copied from here', 'NotAllowedError'); },
    async readText() { throw new DOMException('Not to be read from here', 'NotAllowedError'); },
    async read() { return clip.readText(); },
  };
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: clip });
  // (a file it made. The address is often taken back the moment after: it holds a little longer here)
  const save = async a => { try { const b = await (await fetch(a.href)).blob(), bytes = await b.arrayBuffer(); say('save', { name: a.download, type: b.type, bytes }, [bytes]); } catch (e) { /* nothing to be read there */ } };
  const own = a => a.hasAttribute('download') && /^(blob|data):/i.test(a.href);
  const back = URL.revokeObjectURL;
  URL.revokeObjectURL = url => { setTimeout(() => back.call(URL, url), 10000); };
  HTMLAnchorElement.prototype.click = function () { if (own(this) && !this.isConnected) save(this); else HTMLElement.prototype.click.call(this); };

  // ---------- how high it is, and how wide it would have to be ----------
  // In the conversation (`most`: how high its place may get) its place is as high as it is, and it has no bars: one that came
  // while the page grew would take some of its width, and stay for the height the page has with it. It can be moved for all
  // that, so nothing is ever out of reach, and it has a bar (`x`, `y`) where something to be seen stays beyond its edge. A few
  // pixels too many, or a length with nothing on it, are nothing to go to: there it holds `still`, or a wheel turned over it
  // would move it and not the conversation. In the panel the bars are the browser's, but for a width of that kind (`cut`): one
  // as wide as the window stands out by the width of the bar at its side, and got a second one for it.
  const few = 4, mark = (k, v) => { const n = `data-shown-${k}`; if ((root.getAttribute(n) || '') === v) return false; if (v) root.setAttribute(n, v); else root.removeAttribute(n); return true; };
  try {
    const s = new CSSStyleSheet(), none = 'html:not([data-shown-x]):not([data-shown-y])', hold = (k, way) => `html[data-shown-${k}=html],html[data-shown-${k}=body] body{overflow-${way}:hidden!important}`;
    s.replaceSync((me.most ? `${none},${none} body{scrollbar-width:none!important}${none}::-webkit-scrollbar,${none} body::-webkit-scrollbar{display:none!important}${hold('still', 'y')}` : '') + hold('cut', 'x'));
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, s];
  } catch (e) { /* an older browser: it has its bars */ }

  // (how far to the EDGE what is in an element is seen: a box within the page that moves by itself, or cuts off, ends with its own.
  // SPARE: so much of one that moves may be further on, as the browser's own margin puts it there)
  const holder = e => { if (e === root) return null; const p = getComputedStyle(e).position; return p === 'fixed' ? null : p === 'absolute' && e.offsetParent !== undefined ? e.offsetParent : e.parentElement; };
  const limits = (edge, spare = 0) => {
    const known = new Map(), of = e => {
      if (!e || e === document.body || e === root) return Infinity;
      if (!known.has(e)) {
        const s = getComputedStyle(e), o = edge === 'right' ? s.overflowX : s.overflowY;
        known.set(e, Math.min(of(holder(e)), o === 'visible' ? Infinity : e.getBoundingClientRect()[edge] - (/auto|scroll/.test(o) ? spare : 0)));
      }
      return known.get(e);
    };
    return of;
  };
  // (whether something is to be seen beyond END, the EDGE of its frame, wherever it was moved to, 2: words, what stands for
  // itself, or what has a ground, a line or a picture of its own and is for the greater part out there; the ground of the whole
  // page that goes on there is nothing new. Where the page goes on, to SIZE, but none of its elements does, a rule of its styles
  // put something there: words, as the number at the end of a bar, or, 1, a mere ground: no bar for that, and no hold either.
  // Looked for anew after whatever may have changed it: its TURN)
  let turn = 0;
  const clear = c => /^(?:transparent|rgba\(.*, 0\))$/.test(c), drawn = s => s.backgroundImage !== 'none' || !clear(s.backgroundColor) || s.boxShadow !== 'none' || ['Top', 'Right', 'Bottom', 'Left'].some(k => parseFloat(s[`border${k}Width`]) > 0 && !clear(s[`border${k}Color`]));
  const made = e => Math.max(...['::before', '::after'].map(k => { const p = getComputedStyle(e, k); return /^(?:none|normal|)$/.test(p.content) ? 0 : /[^"'\s]/.test(p.content) ? 2 : drawn(p) ? 1 : 0; }));
  const paints = e => { const s = getComputedStyle(e); return s.visibility === 'visible' && (drawn(s) || !!e.shadowRoot || e.localName.includes('-') || made(e) > 0); };
  const found = {}, lost = (edge, end, size, spare = 0) => {
    const of = [end, size, turn, root.scrollWidth, root.scrollHeight].join(), key = edge + spare;
    if (found[key] && found[key][0] === of) return found[key][1];
    const b = document.body, right = edge === 'right', gone = right ? scrollX + b.scrollLeft : scrollY + b.scrollTop, box = e => e.getBoundingClientRect(), upto = limits(edge, spare);
    const out = n => n + gone > end + few, past = r => r.width > 0 && r.height > 0 && out(r[edge]), most = r => (r[edge] + gone - end) * 2 > (right ? r.width : r.height), words = document.createTreeWalker(b, NodeFilter.SHOW_TEXT), at = document.createRange();
    let is = all('img, svg, canvas, video, audio, iframe, object, embed, input, button, select, textarea, progress, meter').some(e => past(box(e)) && out(upto(holder(e))));
    while (!is && words.nextNode()) if (words.currentNode.data.trim()) { at.selectNodeContents(words.currentNode); is = past(box(at)) && out(upto(words.currentNode.parentElement)); }
    is = is || all('body *').some(e => { const r = box(e); return past(r) && most(r) && out(upto(holder(e))) && paints(e); });
    let much = is ? 2 : 0;
    const every = is ? [] : [root, b, ...all('body *')], goes = e => { const to = Math.min(box(e)[edge], upto(holder(e))) + gone; return to >= size - few || to > size - 200 && to + parseFloat(getComputedStyle(e)[right ? 'marginRight' : 'marginBottom']) >= size - few; };
    if (!is && !every.some(goes)) for (const e of every) if ((much = Math.max(much, made(e))) > 1) break;
    found[key] = [of, much];
    return much;
  };

  // The width it would have to have: known once all it asked for has come and it was the same for a quarter of a second, for
  // styles that a script makes come late, and null until then; 0 where it has enough. To what it is given it answers at once.
  // (ENOUGH: a width it has had enough of; where it wants more all the same, that is something new in it)
  let asked = null, laid = 0, since = 0, quick = 250, enough = 0;
  const needs = over => {
    if (document.readyState !== 'complete') return null;
    const n = over > few ? innerWidth + over : 0, now = performance.now(), wait = n ? quick : 250;
    if (!n) enough = innerWidth;
    if (asked === null || laid !== innerWidth || Math.abs(n - asked) > 2) { asked = n; laid = innerWidth; since = now; setTimeout(tell, wait + 10); return null; }
    if (now - since < wait) return null;
    if (n) quick = 50;
    return n;
  };
  // (whether it would do with no more than WIDTH: tried on the spot, and nothing of it is seen)
  const does = width => {
    const s = root.style, was = s.cssText, b = document.body;
    s.setProperty('width', `${width}px`, 'important');
    const r = b.getBoundingClientRect(), ok = Math.max(r.right, r.left + b.scrollWidth * (b.currentCSSZoom || 1)) <= width + few;
    s.cssText = was;
    return ok;
  };

  // The height to ask for. One whose height goes with its frame's (`min-height: 100vh` and a margin) asks for as much again,
  // whatever it is given, and one of nine tenths of it for less and less. So a step like the one before waits until the page
  // stands still, for one that opens slowly is no such page; and where the next is like it again, the frame goes back to where
  // that began and stays (GOES: by how much the page is higher than it there; BELOW: the bar it may have got since).
  // One that is laid out by the height it has, and in the higher frame wants the lower one again, goes up and down: the
  // second time that it would go back to a height in which it wanted more (GREW), soon after it was given another, it stays, and
  // only grows from then on (SWAYS: the height it would go back to). And so does any that went up and came down again six times,
  // by however little and for whatever reason (FELL): so there is an end to it always. In another width, or where a person was
  // at it (TOUCHED) and it wants another height than that one, it begins anew. (CAME: how often it got the bar at its side since
  // then: see there)
  let step = { at: 0, wide: 0, high: 0, more: 0, n: 0 }, goes = 0, grew = [], sways = -1, came = 0, fell = 0, up = false, touched = -1e9, changed = 0;
  const calm = () => { grew = []; sways = -1; came = fell = 0; up = false; }, anew = () => { touched = performance.now(); came = 0; if (sways < 0) calm(); };
  const steps = (high, below) => {
    if (sways >= 0 && performance.now() - touched < 3000 && Math.abs(high - sways) > few) { calm(); step = { ...step, at: 0, n: 0 }; }
    const at = innerHeight, now = performance.now(), more = high - at, was = step;
    if (at === was.at && innerWidth === was.wide && Math.abs(high - was.high) < 1) { if (was.n && now - was.since < 290) setTimeout(tell, 300); return was.n && now - was.since >= 290 ? high : last; }  // (what was asked for is still to come, or was not given)
    const again = Math.abs(more) > few && more * was.more > 0 && more * (at - was.at) > 0 && Math.abs(more) > Math.abs(was.more) * (more > 0 ? .7 : .25);
    step = { ...was, at, wide: innerWidth, high, more, seen: at === was.at && was.seen };
    if (innerWidth !== was.wide) calm();
    if (more > few && !step.seen) { step.seen = true; grew = [...grew.slice(-200), at]; }
    if (more < -few && now - changed < 700 && grew.filter(x => Math.abs(x - high) <= few).length > 1) sways = high;
    if (high - was.high >= 1) up = true; else if (up && was.high - high >= 1) { up = false; if (++fell > 5) sways = high; }
    if (sways >= 0 && more < 0) { step.n = 0; return Math.abs(at - last) <= few ? last : at; }
    if (high > me.most) { step.n = 0; return high; }
    if (goes && (Math.abs(more - goes) <= few || Math.abs(more - below - goes) <= few)) { step.n = 0; return Math.abs(at - last) <= few ? last : at; }
    if (at === was.at || innerWidth !== was.wide || !again) { step.n = 0; return high; }  // (it changed by itself, or is another in another width)
    if (was.n) { goes = was.first; step.n = 0; return was.from; }
    Object.assign(step, { n: 1, since: now, from: was.at, first: was.more });
    setTimeout(tell, 300);
    return last;
  };

  let last = 0, wide = 0, tall = 0, need = null, far = 0, near = 0, asis = false, given = false, room = 0, used = -1e9, full = 0, looked = 0, low = 0, tried = 0, wrong = -1;
  const tell = () => {
    const b = document.body;
    if (!b) return;
    const rs = getComputedStyle(root), bs = getComputedStyle(b), shut = /hidden|clip/, moves = /auto|scroll/, cut = root.getAttribute('data-shown-cut');
    // (whose rule for what stands out holds for the window: the root's, or the body's where the root has none. Where both have
    // one, the body moves within the root)
    const free = rs.overflowX === 'visible' && rs.overflowY === 'visible', by = free && (bs.overflowX !== 'visible' || bs.overflowY !== 'visible') ? 'body' : 'html';
    // (how much stands out on the right, but for what the page cuts off itself; how much is out of sight further down)
    const it = !free && moves.test(bs.overflowX) && b.scrollWidth - b.clientWidth > root.scrollWidth - root.clientWidth ? b : root;
    const over = it === root && (shut.test(bs.overflowX) && cut !== 'body' || shut.test(rs.overflowX) && cut !== 'html') ? 0 : it.scrollWidth - it.clientWidth, some = over > few && over <= 24 ? lost('right', root.clientWidth, root.clientWidth + over) : 0, bare = over > 0 && over <= 24 && some < 2;
    // (as wide as the window, and so behind the bar at its side: no width is enough for that. One that was given what it needed
    // may be so by chance, and is asked about once more: FULL, the first width it was so in, until something shows that it is not)
    const whole = over > few && it.scrollWidth === innerWidth, beside = whole && (!given || full > 0 && full !== innerWidth);
    if (whole) full = full || innerWidth; else if (over > few || innerWidth > root.clientWidth) full = 0;
    const left = root.scrollHeight - root.clientHeight, within = !free && moves.test(bs.overflowY) ? b.scrollHeight - b.clientHeight : 0, bar = innerHeight - root.clientHeight;
    // (as high as it is, or as far down as something of it stands that is in none of its boxes: seen only while its frame is lower than that)
    const boxes = Math.max(root.getBoundingClientRect().height, b.scrollHeight * (b.currentCSSZoom || 1) + parseFloat(bs.marginTop) + parseFloat(bs.marginBottom));
    if (left > few) { if (low && turn === looked && root.scrollHeight >= low) wrong = tried; low = 0; far = root.scrollHeight; } else if (low && innerHeight < low - few) low = 0;
    if (left <= few && Math.abs(boxes - near) >= 1) far = 0;
    else if (left <= few && far > boxes + few && turn !== looked) {  // (it may be gone, and is asked for as far as the last element goes. WRONG: where that was too low, for what stands there is no element)
      looked = turn;
      const upto = limits('bottom');
      let end = 0;
      for (const e of all('body *')) { const r = e.getBoundingClientRect(); if (r.width && r.height && r.bottom + scrollY > end) end = Math.max(end, Math.min(r.bottom, upto(holder(e))) + scrollY); }
      if (end < far - few && Math.abs(end - wrong) > few) { low = far; tried = end; far = end > boxes + few ? end : 0; }
    }
    near = boxes;
    const below = me.most && bar > few ? bar : 0, high = Math.max(boxes, far) + below;
    let n = needs(bare || beside ? 0 : over);
    if (n === 0 && given && room < innerWidth && performance.now() - used < 3000 && does(room)) { used = -1e9; n = -1; }  // (what wanted the width is put away, at once or slowly: it can be drawn at its size again)
    const want = me.most ? steps(high, below) : high, other = Math.abs(want - last) >= 1;
    if (other || innerHeight !== tall) { changed = performance.now(); tall = innerHeight; setTimeout(tell, 360); }
    if (other || innerWidth !== wide || n !== need) {
      last = want; wide = innerWidth; need = n;
      say('high', { high: want, wide, need, own: enough === innerWidth });
    }
    mark('cut', bare && !some ? by : '');
    if (!me.most) { held(); return; }
    // (it has been given the height it asked for by now, or will not get it, and nobody is drawing at its place. Until then it
    // gets no bar, and one it has stays: with one more or less the page would be another height)
    const late = high > me.most || performance.now() - changed > 350, out = Math.max(left, within), had = root.hasAttribute('data-shown-y');
    const x = (asis || beside) && over > 0 && !bare, more = spare => lost('bottom', root.clientHeight, root.scrollHeight, spare);
    // (the last line of a box within the page is read as it is where the browser's margin has the box go on for some pixels, and
    // two bars side by side would be one too many: there it has none, and can be moved so far all the same)
    let y = out > few && (!late ? had : high > me.most || within > few || want > innerHeight + few || (x ? more(0) > 0 : more(8) > 1));
    // (a picture as wide as the page is lower beside the bar, and needs none then: the second time that it comes, it stays)
    if (y && !had) came++; else if (had && came > 1) y = true;
    mark('still', !y && (x || out > 0 && (out <= few || late && !more(0))) ? by : ''); held();
    if (mark('x', x ? '1' : '') | mark('y', y ? '1' : '')) setTimeout(tell, 20);  // (a bar takes room)
  };
  // (what holds still, or is cut off, is held where it begins, or that would be out of reach: a field at its end that got the
  // keyboard may have moved it)
  const held = () => { const x = root.hasAttribute('data-shown-cut') ? 0 : scrollX, y = root.hasAttribute('data-shown-still') ? 0 : scrollY; if (x !== scrollX || y !== scrollY) scrollTo({ left: x, top: y, behavior: 'instant' }); };
  // Whatever may have changed it: what a script did to it, what came late or has moved to its end, a person at it. One that
  // changes all the time and stays as it is, is looked at once in a second.
  const watch = () => {
    let due = 0, gap = 50;
    const look = () => { due = due || setTimeout(() => { const was = last; due = 0; tell(); gap = last === was ? Math.min(gap * 2, 1000) : 50; }, gap); }, soon = () => { turn++; look(); };
    const hand = e => { if (/^(?:click|change|keyup)$/.test(e.type)) { used = performance.now(); anew(); } if (gap > 50) { gap = 50; clearTimeout(due); due = 0; } if (/^(?:wheel|touchmove|pointerover)$/.test(e.type)) look(); else soon(); };
    new MutationObserver(soon).observe(document, { childList: true, subtree: true, characterData: true, attributeFilter: ['class', 'style', 'hidden', 'open', 'width', 'height', 'src'] });  // (and of its attributes these: a drawing that moves sets others a thousand times in a second)
    for (const k of ['load', 'toggle', 'transitionend', 'animationend']) addEventListener(k, soon, true);
    for (const k of ['click', 'change', 'input', 'keyup', 'pointerup', 'pointerover', 'wheel', 'touchmove', 'focusin']) addEventListener(k, hand, { capture: true, passive: true });
    if (typeof ResizeObserver === 'function') { const o = new ResizeObserver(() => setTimeout(tell)); o.observe(root); if (document.body) o.observe(document.body); }
    addEventListener('resize', () => setTimeout(tell));
    addEventListener('load', tell);
    addEventListener('scroll', () => { if (root.hasAttribute('data-shown-cut') && scrollX || root.hasAttribute('data-shown-still') && scrollY) tell(); }, { passive: true });  // (it may have been moved to something that has just come)
  };

  // ---------- light and dark; the keyboard; where a link goes ----------
  addEventListener('message', e => {
    const t = e.source === host && e.data && e.data.shownTheme;
    if (e.source === host && e.data && typeof e.data.shownFit === 'number') { given = e.data.shownFit > 0; asis = !given; if (room && room !== e.data.room) used = performance.now(); room = +e.data.room || 0; tell(); }  // (0: it is not drawn smaller, and has the width there is, ROOM)
    if (!t) return;
    const name = t.dark ? 'dark' : 'light', at = document.getElementById('shown-theme');
    if (at) { at.textContent = `:root{${t.css}}`; root.dataset.theme = root.dataset.mode = name; root.classList.remove('dark', 'light'); root.classList.add(name); }
    turned({ theme: name });
  });
  // (nothing here takes the keyboard before it was pressed: the person may be writing outside)
  let pressed = false;
  for (const k of ['pointerdown', 'keydown']) addEventListener(k, e => { if (e.isTrusted) pressed = true; }, true);
  const focus = HTMLElement.prototype.focus;
  HTMLElement.prototype.focus = function (...a) { if (pressed) focus.apply(this, a); };
  window.focus = () => {};
  const open = url => { try { const u = new URL(url, 'https://nowhere.invalid/'); if (/^https?:$/.test(u.protocol) && u.hostname !== 'nowhere.invalid') say('link', { url: u.href }); } catch (e) { /* no address */ } };
  window.open = url => { open(url); return null; };
  addEventListener('click', e => {
    const a = e.target.closest && e.target.closest('a[href], area[href]'), to = a && a.getAttribute('href');
    if (!a || e.defaultPrevented) return;
    e.preventDefault();
    if (own(a)) save(a); else if (to[0] === '#') { const at = document.getElementById(decodeURIComponent(to.slice(1))); if (at) at.scrollIntoView({ block: 'nearest' }); } else open(to);
  });

  // ---------- Codex's names: window.openai ----------
  let state = me.state == null ? null : me.state;
  const turned = more => window.dispatchEvent(new CustomEvent('openai:set_globals', { detail: { globals: { widgetState: state, ...more } } }));
  const ask = text => { if (typeof text === 'string' && text.trim()) say('ask', { text }); };
  window.openai = {
    get widgetState() { return state; },
    get theme() { return root.dataset.theme || (me.dark ? 'dark' : 'light'); },
    displayMode: 'inline', locale: document.documentElement.lang || navigator.language,
    async setWidgetState(v) {
      const text = JSON.stringify(v === undefined ? null : v);
      if (new TextEncoder().encode(text).length > 16384) throw Object.assign(new Error('The state is larger than 16 KiB'), { code: -32000, data: { code: 'widget_state_persistence_failed' } });
      state = JSON.parse(text);
      say('state', { state: text });
    },
    async sendFollowUpMessage(m) { ask(m && (m.prompt || m.text)); },
    async openExternal(m) { open(m && m.href); },
  };
  // ---------- Claude's names ----------
  window.sendPrompt = ask;
  window.openLink = open;

  // ---------- what works by itself ----------
  const show = (tabs, tab) => {
    for (const t of tabs) {
      const on = t === tab, id = t.getAttribute('aria-controls') || (t.getAttribute('data-bs-target') || '').replace(/^#/, ''), panel = id && document.getElementById(id);
      t.classList.toggle('active', on); t.setAttribute('aria-selected', String(on)); t.tabIndex = on ? 0 : -1;
      if (panel) panel.hidden = !on;
    }
  };
  function tabsOf(list) {
    const tabs = all('[role="tab"]', list), on = tabs.find(t => t.classList.contains('active') || t.getAttribute('aria-selected') === 'true') || tabs[0];
    if (!tabs.length) return;
    show(tabs, on);
    list.addEventListener('click', e => { const t = e.target.closest('[role="tab"]'); if (t && tabs.includes(t)) show(tabs, t); });
    list.addEventListener('keydown', e => {
      const i = tabs.indexOf(document.activeElement), to = { ArrowRight: i + 1, ArrowDown: i + 1, ArrowLeft: i - 1, ArrowUp: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
      if (i < 0 || to === undefined) return;
      e.preventDefault();
      const t = tabs[(to + tabs.length) % tabs.length];
      show(tabs, t); t.focus();
    });
  }
  function carousel(box) {
    const cards = all(':scope > [data-variant]', box);
    if (cards.length < 2) return;
    let at = Math.max(0, cards.findIndex(c => c.dataset.variant === box.dataset.activeVariant));
    const bar = document.createElement('div'), says = document.createElement('span'), btn = (label, sign, by) => { const b = document.createElement('button'); b.type = 'button'; b.className = 'btn btn-ghost'; b.textContent = sign; b.setAttribute('aria-label', label); b.onclick = () => go(at + by); return b; };
    const go = i => { at = (i + cards.length) % cards.length; cards.forEach((c, k) => { c.hidden = k !== at; }); box.dataset.activeVariant = cards[at].dataset.variant; says.textContent = `${at + 1} / ${cards.length}`; };
    bar.className = 'viz-carousel-bar';
    bar.append(btn(box.dataset.previousLabel || 'Previous', '‹', -1), says, btn(box.dataset.nextLabel || 'Next', '›', 1));
    box.append(bar);
    go(at);
  }
  // (a few words at the pointer, or at what the keyboard is on)
  function tips() {
    const tip = document.createElement('div');
    tip.className = 'shown-tip'; tip.setAttribute('role', 'tooltip'); tip.hidden = true;
    document.body.append(tip);
    const on = e => {
      const el = e.target.closest && e.target.closest('[data-tooltip]'), text = el && el.getAttribute('data-tooltip');
      if (!text) { tip.hidden = true; return; }
      tip.textContent = text; tip.hidden = false;
      const r = el.getBoundingClientRect(), t = tip.getBoundingClientRect();
      tip.style.left = `${Math.max(4, Math.min(r.left + r.width / 2 - t.width / 2, innerWidth - t.width - 4))}px`;
      tip.style.top = `${r.top - t.height - 6 > 0 ? r.top - t.height - 6 : r.bottom + 6}px`;
    };
    addEventListener('pointerover', on); addEventListener('focusin', on); addEventListener('focusout', () => { tip.hidden = true; });
  }
  // (Claude's forms: pills to pick from, words of one's own, and one line for the agent at the end)
  function form(f) {
    const others = all('.elicit-other', f);
    for (const o of others) o.hidden = true;
    f.addEventListener('click', e => {
      const pill = e.target.closest('.elicit-pill'), set = pill && pill.closest('.elicit-pills');
      if (!set) return;
      e.preventDefault();
      const on = pill.getAttribute('aria-pressed') !== 'true', many = set.hasAttribute('data-multi') && set.dataset.multi !== 'false';
      if (!many) for (const p of all('.elicit-pill', set)) p.setAttribute('aria-pressed', 'false');
      pill.setAttribute('aria-pressed', String(on));
      const other = others.find(o => o.dataset.for === set.dataset.name);
      if (other) other.hidden = !all('.elicit-pill[data-other][aria-pressed="true"]', set).length;
    });
    const said = () => {
      const out = [], name = el => { const g = el.closest('.elicit-group'), q = g && g.querySelector('.elicit-question, label, legend'); return ((q && q.textContent) || el.dataset.name || el.name || '').trim().replace(/[:：]$/, ''); };
      for (const set of all('.elicit-pills', f)) {
        const other = others.find(o => o.dataset.for === set.dataset.name), field = other && (other.matches('input, textarea') ? other : other.querySelector('input, textarea'));
        const v = all('.elicit-pill[aria-pressed="true"]', set).map(p => (p.hasAttribute('data-other') ? (field && field.value.trim()) || '' : p.dataset.value || p.textContent.trim())).filter(Boolean);
        if (v.length) out.push(`${name(set)}: ${v.join(', ')}`);
      }
      for (const x of all('input:not([type=button]):not([type=submit]):not([type=file]), textarea, select', f)) {
        if (x.closest('.elicit-other')) continue;
        const v = x.type === 'checkbox' || x.type === 'radio' ? (x.checked ? x.value : '') : x.value.trim();
        if (v) out.push(`${name(x)}: ${v}`);
      }
      return out;
    };
    const title = () => ((f.querySelector('.elicit-header h1, .elicit-header h2, .elicit-header h3, .elicit-header') || {}).textContent || '').trim().split('\n')[0];
    const send = e => { e.preventDefault(); const v = said(); if (v.length) ask([title(), v.join(' · ')].filter(Boolean).join(' — ')); };
    f.addEventListener('submit', send);
    for (const b of all('.elicit-submit', f)) b.addEventListener('click', send);
    for (const b of all('.elicit-skip', f)) b.addEventListener('click', e => { e.preventDefault(); ask(`${title() || 'Form'} — skipped`); });
  }
  const sheet = href => { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = href; document.head.append(l); };
  function begin() {
    if (me.way === 'codex') {
      for (const x of all('.nav[role="tablist"], [role="tablist"]')) tabsOf(x);
      for (const x of all('.viz-carousel')) carousel(x);
      const draw = () => window.lucide && window.lucide.createIcons && window.lucide.createIcons({ attrs: { width: 16, height: 16 } });
      if (window.lucide) draw();
      else if (document.querySelector('[data-lucide]')) { const s = document.createElement('script'); s.src = 'https://unpkg.com/lucide@1.17.0/dist/umd/lucide.js'; s.onload = () => { draw(); tell(); }; document.head.append(s); }
    }
    if (me.way === 'claude') {
      for (const x of all('form.elicit, .elicit')) form(x);
      if (document.querySelector('.ti')) sheet('https://cdn.jsdelivr.net/npm/@tabler/icons-webfont@3.34.0/dist/tabler-icons.min.css');
    }
    if (me.way !== 'html' && document.querySelector('[data-tooltip]')) tips();
    if (state !== null) turned();
    tell();
    for (const ms of [30, 120, 400, 1200, 3000]) setTimeout(tell, ms);  // (a frame out of sight is not drawn, and hears nothing of its own growing)
    watch();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', begin); else begin();
})();
