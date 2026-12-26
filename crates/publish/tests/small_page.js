// As much of a page as a script touches when it draws and is used, for tests/live.js and for the deck's
// crates/deck/tests/product_page.js: what it sets as innerHTML
// is parsed into a tree, its controls hold their values, one of them has the keyboard, and a person's acts (typing,
// leaving a field, pressing a button, Enter) send the events a browser sends, in its order. The markup is the page's
// own: attributes in double quotes, each element closed (but an option); anything else is an error here, as it would be a fault there.
'use strict';

const VOID = /^(INPUT|BR|IMG|HR)$/;
const plain = s => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, k) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" }[k]));
const camel = s => s.replace(/-(\w)/g, (_, c) => c.toUpperCase());

class Page {
  constructor() {
    this.on = {};
    this.body = new El(this, 'BODY', {});
    this.active = this.body;
    this.body.innerHTML = '<div id="view"></div>';
  }
  listen(type, f) { (this.on[type] = this.on[type] || []).push(f); }
  fire(type, target, more) { for (const f of this.on[type] || []) f({ target, preventDefault() {}, ...more }); }
  // ---- what a person does
  type(el, text) { el.focus(); if (el.readOnly) return; el.value = text; this.fire('input', el); }
  tick(el) { el.focus(); el.checked = !el.checked; this.fire('click', el); this.fire('input', el); this.fire('change', el); }
  choose(el, value) { el.focus(); el.value = value; el.was = value; this.fire('input', el); this.fire('change', el); }
  press(el) {
    if (el.disabled || el.closest('[inert]')) return false;
    el.focus();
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
}

class El {
  constructor(page, tag, attrs) {
    Object.assign(this, { page, tagName: tag, attrs, up: null, kids: [], parts: [], dataset: {}, scrollTop: 0, was: '' });
    for (const [k, v] of Object.entries(attrs)) if (k.startsWith('data-')) this.dataset[camel(k.slice(5))] = v;
    for (const k of ['disabled', 'hidden', 'checked']) this[k] = k in attrs;
    this.value = this.defaultValue = attrs.value || '';
    this.classList = { toggle: (c, on) => { const all = new Set((this.attrs.class || '').split(/\s+/)); if (on ?? !all.has(c)) all.add(c); else all.delete(c); this.attrs.class = [...all].join(' '); } };
    this.classList.add = c => this.classList.toggle(c, true); this.classList.remove = c => this.classList.toggle(c, false); this.classList.contains = c => this.is('.' + c);
  }
  get id() { return this.attrs.id || ''; }
  get name() { return this.attrs.name || ''; }
  get type() { return this.attrs.type || (this.tagName === 'BUTTON' ? 'submit' : this.tagName === 'INPUT' ? 'text' : ''); }
  get readOnly() { return 'readonly' in this.attrs; }
  set readOnly(on) { if (on) this.attrs.readonly = ''; else delete this.attrs.readonly; }
  get form() { return this.closest('form'); }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  get attributes() { return Object.entries(this.attrs).map(([name, value]) => ({ name, value })); }
  *inside() { for (const k of this.kids) { yield k; yield* k.inside(); } }
  // (selectors: a tag, an id, classes, attributes there or begun, ended or filled by a value, `:not()` of one of these, and one inside another)
  is(sel) { return sel.split(',').some(one => { const chain = one.trim().split(/\s+/), last = chain.pop(); if (!this.isOne(last)) return false; let at = this.up; for (const want of chain.reverse()) { while (at && !at.isOne(want)) at = at.up; if (!at) return false; at = at.up; } return true; }); }
  isOne(one) {
    const m = one.match(/^([a-z]+)?(#[\w-]+)?((?:\.[\w-]+)*)((?:\[[\w-]+(?:[\^$*]?=(?:"[^"]*"|[\w-]+))?\])*)((?::not\([^()]+\))*)$/i);
    if (!m) throw new Error('not a selector this page knows: ' + one);
    const [, tag, id, classes, attrs, nots] = m, had = { '': (a, v) => a === v, '^': (a, v) => a.startsWith(v), $: (a, v) => a.endsWith(v), '*': (a, v) => a.includes(v) };
    return (!tag || tag.toUpperCase() === this.tagName) && (!id || id.slice(1) === this.id)
      && classes.split('.').filter(Boolean).every(c => (this.attrs.class || '').split(/\s+/).includes(c))
      && [...attrs.matchAll(/\[([\w-]+)(?:([\^$*]?)=("[^"]*"|[\w-]+))?\]/g)].every(([, k, how, v]) => { const a = k === 'type' ? this.type : k === 'hidden' ? (this.hidden ? '' : undefined) : this.attrs[k]; return a !== undefined && (v === undefined || had[how](a, v.replace(/^"|"$/g, ''))); })
      && [...nots.matchAll(/:not\(([^()]+)\)/g)].every(([, x]) => !this.isOne(x));
  }
  matches(sel) { return this.is(sel); }
  closest(sel) { for (let x = this; x; x = x.up) if (x.is(sel)) return x; return null; }
  contains(x) { for (; x; x = x.up) if (x === this) return true; return false; }
  querySelectorAll(sel) { return [...this.inside()].filter(x => x.is(sel)); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  get firstChild() { return this.parts[0] || null; }
  // (a form's fields and buttons, in their order and by their names)
  get elements() { const all = this.querySelectorAll('input, textarea, select, button'); return Object.assign(all, Object.fromEntries(all.filter(x => x.name).map(x => [x.name, x]))); }
  setSelectionRange(a, b) { this.selectionStart = a; this.selectionEnd = b; }
  getClientRects() { for (let x = this; x; x = x.up) if (x.hidden) return []; return [1]; }
  // (`parts`: its texts and its elements, in their order)
  get textContent() { return this.parts.map(k => (typeof k === 'string' ? k : k.textContent)).join(''); }
  set textContent(s) { this.kids = []; this.parts = [String(s)]; }
  get innerHTML() { return this.html || ''; }
  set innerHTML(html) {
    if ([...this.inside()].includes(this.page.active)) this.page.active = this.page.body;  // (gone with what it stood in)
    this.kids = []; this.parts = []; this.html = '';
    this.insertAdjacentHTML('beforeend', html);
    if (this.page.drew) this.page.drew(this);
  }
  insertAdjacentHTML(where, html) {
    if (where !== 'beforeend') throw new Error('not known here: ' + where);
    this.html = (this.html || '') + html;
    let at = this, i = 0;
    const text = to => { if (to > i) at.parts.push(plain(html.slice(i, to))); };
    for (const m of html.matchAll(/<(\/)?([a-z][a-z0-9]*)((?:\s+[\w:-]+(?:="[^"]*")?)*)\s*(\/)?>/gi)) {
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
    if (/<[a-z/]/i.test(html.replace(/<(\/)?([a-z][a-z0-9]*)((?:\s+[\w:-]+(?:="[^"]*")?)*)\s*(\/)?>/gi, ''))) throw new Error('markup this page cannot read');
    for (const s of [...this.inside()].filter(x => x.tagName === 'SELECT' && !x.read)) { s.read = true; const all = s.querySelectorAll('option'), on = all.find(o => 'selected' in o.attrs) || all[0]; s.value = on ? ('value' in on.attrs ? on.attrs.value : on.textContent) : ''; }
  }
  focus() {
    const p = this.page;
    if (p.active === this || this.disabled || this.closest('[inert]') || !this.getClientRects().length) return;
    if (p.active !== p.body) p.active.blur();
    p.active = this; this.was = this.value;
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
