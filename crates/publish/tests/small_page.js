// As much of a page as a script touches when it draws and is used, for tests/live.js and for the deck's
// crates/deck/tests/product_page.js: what it sets as innerHTML
// is parsed into a tree, its controls hold their values, one of them has the keyboard, and a person's acts (typing,
// leaving a field, pressing a button, Enter) send the events a browser sends, in its order. The markup is the page's
// own: attributes in double quotes, each element closed (but an option); anything else is an error here, as it would be a fault there.
'use strict';

const VOID = /^(INPUT|BR|IMG|HR|COL|LINK|META)$/;
const plain = s => s.replace(/&(amp|lt|gt|quot|#39|#x27);/g, (_, k) => ({ amp: '&', lt: '<', gt: '>', quot: '"' }[k] || "'"));
const camel = s => s.replace(/-(\w)/g, (_, c) => c.toUpperCase()), kebab = s => s.replace(/[A-Z]/g, c => '-' + c.toLowerCase());

class Page {
  constructor() {
    this.on = {};
    this.body = new El(this, 'BODY', {});
    this.active = this.body;
    this.body.innerHTML = '<div id="view"></div>';
  }
  listen(type, f) { (this.on[type] = this.on[type] || []).push(f); }
  make(tag) { return new El(this, tag.toUpperCase(), {}); }
  fire(type, target, more) { const e = { target, preventDefault() {}, stopPropagation() {}, stopImmediatePropagation() { e.over = true; }, ...more }; for (const f of this.on[type] || []) { f(e); if (e.over) break; } }
  // ---- what a person does
  type(el, text) { el.focus(); if (el.readOnly) return; el.value = text; el.setSelectionRange(text.length, text.length); this.fire('input', el); }
  tick(el) { el.focus(); el.checked = !el.checked; this.fire('click', el); this.fire('input', el); this.fire('change', el); }
  choose(el, value) { el.focus(); el.value = value; el.was = value; this.fire('input', el); this.fire('change', el); }
  // (by the mouse: as it goes down the keys come to what is pressed, unless the page holds them where they are)
  press(el) {
    if (el.disabled || el.closest('[inert]')) return false;
    let held = false;
    this.down = true;
    this.fire('pointerdown', el);
    this.fire('mousedown', el, { preventDefault() { held = true; } });
    if (!held) el.focus();
    this.down = false;
    return this.click(el);
  }
  click(el) {
    if (el.disabled || el.closest('[inert]')) return false;
    this.fire('click', el);
    const form = el.type === 'submit' && el.closest('form');
    if (form) this.fire('submit', form);
    return true;
  }
  enter(el) {  // (Enter in a field of a form: its change is told, then the form's own button is pressed for it)
    if (el.value !== el.was) { el.was = el.value; this.fire('change', el); }
    const form = el.closest('form'), button = form && form.querySelector('[type=submit]');
    if (!button || button.disabled) return;
    this.fire('click', button);
    this.fire('submit', form);
  }
  // (a key pressed and let go where the keyboard is; then what the browser does by itself, unless the page took the key)
  key(key, more) {
    let el = this.active, took = false;
    const e = { key, keyCode: 0, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, isComposing: false, ...more, preventDefault() { took = true; } };
    this.fire('keydown', el, e);
    const control = /^(BUTTON|A)$/.test(el.tagName), field = /^(INPUT|TEXTAREA)$/.test(el.tagName);
    if (!took && key === 'Enter') { if (control) this.click(el); else if (el.tagName === 'INPUT') this.enter(el); }
    if (!took && field && (key.length === 1 || (key === 'Enter' && el.tagName === 'TEXTAREA')) && !e.metaKey && !e.ctrlKey) this.write(key === 'Enter' ? '\n' : key);
    const space = !took && key === ' ' && el.tagName === 'BUTTON';
    el = this.active; took = false;
    this.fire('keyup', el, e);
    if (space && !took) this.click(el);
  }
  // (Its elements have no places until this is asked for: from then on each with words in it and nothing else is LINE high,
  // one stands under the other, and what is one of SCROLLS, a selector, is VIEW high and goes as far as what is in it. A
  // frame is as high as it was made; one of OUT, another selector, takes no room, nor does what a shut fold holds. As
  // Safari does it, what is written anew is laid out in two steps, and the place is cut to the first, which is without it;
  // and where something is taken away, without what was OUT before and whose height nobody asked for since)
  lay(scrolls, view = 100, line = 20, out = '') {
    const goes = el => el.is(scrolls), sum = l => l.reduce((n, k) => n + high(k), 0), long = el => sum(el.kids);
    const none = el => el.hidden || (out && el.is(out)) || (el.up && el.up.tagName === 'DETAILS' && el.tagName !== 'SUMMARY' && !el.up.open);
    const high = el => (none(el) ? (el.late = 0) : goes(el) ? view : el.tagName === 'IFRAME' ? parseFloat(el.style.height) || 0 : el.kids.length ? long(el) : el.textContent.trim() ? line : 0);
    const top = el => (el.up ? top(el.up) - (goes(el.up) ? el.up.scrollTop : 0) + sum(el.up.kids.slice(0, el.up.kids.indexOf(el))) : 0);
    for (const el of [this.body, ...this.body.inside()]) delete el.scrollTop;
    Object.defineProperty(El.prototype, 'scrollTop', { configurable: true, get() { return this.at || 0; }, set(v) { this.at = goes(this) ? Math.max(0, Math.min(v, long(this) - view)) : v; } });
    for (const [k, of] of Object.entries({ scrollHeight: el => (goes(el) ? Math.max(view, long(el)) : high(el)), clientHeight: high, offsetHeight: high })) Object.defineProperty(El.prototype, k, { configurable: true, get() { const h = of(this); if (!none(this)) delete this.late; return h; } });
    El.prototype.getBoundingClientRect = function () { const y = top(this), h = high(this); return { top: y, bottom: y + h, left: 0, right: 0, width: 0, height: h }; };
    this.wrote = [];  // (what was written anew since)
    const cut = (el, by) => { for (let m = el; m; m = m.up) { if (none(m)) return; if (m !== el && goes(m)) m.at = Math.max(0, Math.min(m.at || 0, long(m) - by - view)); } };
    this.drew = el => { this.wrote.push(el); cut(el, high(el)); };
    this.went = up => { const late = up.kids.filter(k => k.late === 0); if (late.length) cut(up, sum(late)); };
  }
  // (letters put in at the caret, one after the other, as they are typed)
  write(text) {
    const el = this.active;
    if (!/^(INPUT|TEXTAREA)$/.test(el.tagName) || el.readOnly) return;
    for (const c of text) {
      const a = el.selectionStart ?? el.value.length, b = el.selectionEnd ?? a;
      el.value = el.value.slice(0, a) + c + el.value.slice(b);
      el.selectionStart = el.selectionEnd = a + 1;
      this.fire('input', el);
      if (this.active !== el) return;
    }
  }
}

class El {
  constructor(page, tag, attrs) {
    // (what is set in `dataset` is an attribute of it from then on)
    const data = new Proxy({}, { set: (o, k, v) => { o[k] = attrs['data-' + kebab(k)] = String(v); return true; }, deleteProperty: (o, k) => { delete attrs['data-' + kebab(k)]; return delete o[k]; } });
    Object.assign(this, { page, tagName: tag, attrs, up: null, kids: [], parts: [], dataset: data, scrollTop: 0, was: '' });
    for (const [k, v] of Object.entries(attrs)) if (k.startsWith('data-')) this.dataset[camel(k.slice(5))] = v;
    for (const k of ['disabled', 'hidden', 'checked']) this[k] = k in attrs;
    const among = (k, tags) => Object.defineProperty(this, k, { get: () => this.kids.filter(x => tags.test(x.tagName)) });
    if (tag === 'TBODY' || tag === 'THEAD') among('rows', /^TR$/); else if (tag === 'TR') among('cells', /^T[DH]$/);
    this.value = this.defaultValue = attrs.value || '';
    this.classList = { toggle: (c, on) => { const all = new Set((this.attrs.class || '').split(/\s+/)); if (on ?? !all.has(c)) all.add(c); else all.delete(c); this.attrs.class = [...all].join(' '); } };
    this.style = { setProperty(k, v) { this[k] = v; }, removeProperty(k) { delete this[k]; } };
    this.classList.add = c => this.classList.toggle(c, true); this.classList.remove = c => this.classList.toggle(c, false); this.classList.contains = c => this.is('.' + c);
  }
  get id() { return this.attrs.id || ''; }
  set id(v) { this.attrs.id = v; }
  get className() { return this.attrs.class || ''; }
  set className(v) { this.attrs.class = v; }
  get name() { return this.attrs.name || ''; }
  get type() { return this.attrs.type || (this.tagName === 'BUTTON' ? 'submit' : this.tagName === 'INPUT' ? 'text' : ''); }
  set type(v) { this.attrs.type = v; }
  get readOnly() { return 'readonly' in this.attrs; }
  set readOnly(on) { if (on) this.attrs.readonly = ''; else delete this.attrs.readonly; }
  get open() { return 'open' in this.attrs; }
  set open(on) { if (on) this.attrs.open = ''; else delete this.attrs.open; }
  get form() { return this.closest('form'); }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  getAttributeNames() { return Object.keys(this.attrs); }
  setAttribute(k, v) { if (k.startsWith('data-')) this.dataset[camel(k.slice(5))] = v; else this.attrs[k] = String(v); }
  removeAttribute(k) { if (k.startsWith('data-')) delete this.dataset[camel(k.slice(5))]; else delete this.attrs[k]; }
  // (one that hears for itself hears what comes to it and to what is in it)
  addEventListener(type, f) { this.page.listen(type, e => { if (e.target && this.contains(e.target)) f(e); }); }
  get attributes() { return Object.entries(this.attrs).map(([name, value]) => ({ name, value })); }
  *inside() { for (const k of this.kids) { yield k; yield* k.inside(); } }
  // (selectors: a tag, an id, classes, attributes there or begun, ended or filled by a value, `:not()` of one of these, `:checked`, and one inside another)
  is(sel) { return sel.split(',').some(one => { const chain = one.trim().split(/\s+/), last = chain.pop(); if (!this.isOne(last)) return false; let at = this.up; for (const want of chain.reverse()) { while (at && !at.isOne(want)) at = at.up; if (!at) return false; at = at.up; } return true; }); }
  isOne(one) {
    const m = one.match(/^([a-z][a-z0-9-]*)?(#[\w-]+)?((?:\.[\w-]+)*)((?:\[[\w-]+(?:[\^$*]?=(?:"[^"]*"|[\w-]+))?\])*)((?::not\([^()]+\))*)(:checked)?$/i);
    if (!m) throw new Error('not a selector this page knows: ' + one);
    const [, tag, id, classes, attrs, nots, checked] = m, had = { '': (a, v) => a === v, '^': (a, v) => a.startsWith(v), $: (a, v) => a.endsWith(v), '*': (a, v) => a.includes(v) };
    return (!tag || tag.toUpperCase() === this.tagName) && (!id || id.slice(1) === this.id) && (!checked || !!this.checked)
      && classes.split('.').filter(Boolean).every(c => (this.attrs.class || '').split(/\s+/).includes(c))
      && [...attrs.matchAll(/\[([\w-]+)(?:([\^$*]?)=("[^"]*"|[\w-]+))?\]/g)].every(([, k, how, v]) => { const a = k === 'type' ? this.type : k === 'hidden' ? (this.hidden ? '' : undefined) : this.attrs[k]; return a !== undefined && (v === undefined || had[how](a, v.replace(/^"|"$/g, ''))); })
      && [...nots.matchAll(/:not\(([^()]+)\)/g)].every(([, x]) => !this.isOne(x));
  }
  matches(sel) { return this.is(sel); }
  closest(sel) { for (let x = this; x; x = x.up) if (x.is(sel)) return x; return null; }
  contains(x) { for (; x; x = x.up) if (x === this) return true; return false; }
  // (`:scope > X`: what is right in it)
  querySelectorAll(sel) { return sel.startsWith(':scope > ') ? this.kids.filter(x => x.is(sel.slice(9))) : [...this.inside()].filter(x => x.is(sel)); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  get firstChild() { return this.parts[0] || null; }
  // (its elements and its texts, each to be taken out)
  get childNodes() { return this.parts.map(x => (typeof x === 'string' ? { nodeType: 3, textContent: x, remove: () => { const i = this.parts.indexOf(x); if (i >= 0) this.parts.splice(i, 1); } } : x)); }
  get children() { return this.kids; }
  get firstElementChild() { return this.kids[0] || null; }
  get lastElementChild() { return this.kids[this.kids.length - 1] || null; }
  get nextElementSibling() { return (this.up && this.up.kids[this.up.kids.indexOf(this) + 1]) || null; }
  get parentElement() { return this.up; }
  appendChild(el) { if (el.nodeType === 3) { this.parts.push(el.data); return el; } el.remove(); el.up = this; this.kids.push(el); this.parts.push(el); return el; }
  insertBefore(el, at) { if (!at) return this.appendChild(el); el.remove(); el.up = this; this.kids.splice(this.kids.indexOf(at), 0, el); this.parts.splice(this.parts.indexOf(at), 0, el); return el; }
  after(el) { this.up.insertBefore(el, this.nextElementSibling); }
  replaceWith(el) { this.up.insertBefore(el, this); this.remove(); }
  remove() { const up = this.up; if (!up) return; up.kids.splice(up.kids.indexOf(this), 1); up.parts.splice(up.parts.indexOf(this), 1); this.up = null; if (this.page.went) this.page.went(up); }
  scrollIntoView() {}
  getBoundingClientRect() { return { top: 0, left: 0, width: 0, height: 0 }; }  // (nothing has a place here)
  // (a form's fields and buttons, in their order and by their names)
  get elements() { const all = this.querySelectorAll('input, textarea, select, button'); return Object.assign(all, Object.fromEntries(all.filter(x => x.name).map(x => [x.name, x]))); }
  setSelectionRange(a, b) { this.selectionStart = a; this.selectionEnd = b; }
  select() { this.setSelectionRange(0, this.value.length); }
  get isConnected() { let x = this; while (x.up) x = x.up; return x === this.page.body; }
  getClientRects() { for (let x = this; x; x = x.up) if (x.hidden) return []; return [1]; }
  // (`parts`: its texts and its elements, in their order)
  get textContent() { return this.parts.map(k => (typeof k === 'string' ? k : k.textContent)).join(''); }
  set textContent(s) { this.none(); this.parts = [String(s)]; }
  none() { for (const k of this.kids) k.up = null; this.kids = []; this.parts = []; }  // (what stood in it stands nowhere)
  get innerHTML() { return this.html || ''; }
  set innerHTML(html) {
    const at = this.page.active;
    // (gone with what it stood in: it is told so first where `leaves` is set, as Chrome tells it and Safari does not)
    if ([...this.inside()].includes(at)) { if (this.page.leaves) this.page.fire('focusout', at); this.page.active = this.page.body; }
    this.none(); this.html = '';
    if (this.tagName === 'TEXTAREA') { this.value = plain(html); this.parts = [this.value]; return; }
    this.insertAdjacentHTML('beforeend', html);
    if (this.page.drew) this.page.drew(this);
  }
  insertAdjacentHTML(where, html) {
    if (where === 'afterend' || where === 'beforebegin') {
      const box = new El(this.page, 'DIV', {}), up = this.up, more = where === 'afterend' ? 1 : 0;
      box.insertAdjacentHTML('beforeend', html);
      for (const k of box.kids) k.up = up;
      up.kids.splice(up.kids.indexOf(this) + more, 0, ...box.kids); up.parts.splice(up.parts.indexOf(this) + more, 0, ...box.parts);
      return;
    }
    if (where === 'afterbegin') {
      const box = new El(this.page, 'DIV', {});
      box.insertAdjacentHTML('beforeend', html);
      for (const k of box.kids) k.up = this;
      this.kids.unshift(...box.kids); this.parts.unshift(...box.parts);
      return;
    }
    if (where !== 'beforeend') throw new Error('not known here: ' + where);
    this.html = (this.html || '') + html;
    let at = this, i = 0;
    const text = to => { if (to > i) at.parts.push(plain(html.slice(i, to))); };
    for (const m of html.matchAll(/<(\/)?([a-z][a-z0-9-]*)((?:\s+[\w:-]+(?:="[^"]*")?)*)\s*(\/)?>/gi)) {
      if (m.index < i) continue;
      text(m.index);
      i = m.index + m[0].length;
      const tag = m[2].toUpperCase();
      if (at.tagName === 'OPTION' && (m[1] ? tag !== 'OPTION' : true)) at = at.up;  // (the one element that may be left open)
      if (m[1]) { if (at.tagName !== tag || at === this) throw new Error(`</${tag}> closes ${at.tagName}: ${html.slice(Math.max(0, m.index - 200), i)}`); at = at.up; continue; }
      const attrs = {};
      for (const [, k, v] of m[3].matchAll(/([\w:-]+)(?:="([^"]*)")?/g)) attrs[k] = plain(v || '');
      const el = new El(this.page, tag, attrs);
      el.up = at; at.kids.push(el); at.parts.push(el);
      if (tag === 'TEXTAREA') { const end = html.indexOf('</textarea>', i); el.value = plain(html.slice(i, end)); el.parts = [el.value]; i = end + 11; continue; }
      if (!m[4] && !VOID.test(tag)) at = el;
    }
    text(html.length);
    if (at !== this) throw new Error(`${at.tagName} is left open`);
    if (/<[a-z/]/i.test(html.replace(/<(\/)?([a-z][a-z0-9-]*)((?:\s+[\w:-]+(?:="[^"]*")?)*)\s*(\/)?>/gi, ''))) throw new Error('markup this page cannot read');
    for (const s of [...this.inside()].filter(x => x.tagName === 'SELECT' && !x.read)) { s.read = true; const all = s.querySelectorAll('option'), on = all.find(o => 'selected' in o.attrs) || all[0]; s.value = on ? ('value' in on.attrs ? on.attrs.value : on.textContent) : ''; }
  }
  focus() {
    const p = this.page;
    if (p.active === this || this.disabled || this.closest('[inert]') || !this.getClientRects().length) return;
    if (p.active !== p.body) p.active.blur();
    p.active = this; this.was = this.value;
    p.fire('focusin', this);
  }
  blur() {
    const p = this.page;
    if (p.active !== this) return;
    p.active = p.body;
    if (/^(INPUT|TEXTAREA)$/.test(this.tagName) && this.type !== 'checkbox' && this.value !== this.was) { this.was = this.value; p.fire('change', this); }
    p.fire('focusout', this);
  }
}

module.exports = { Page };
