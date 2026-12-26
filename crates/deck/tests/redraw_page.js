// What stays as the person had it when a part of the page is drawn anew, run as the browser runs it, for
// tests/package.rs: the focus (desk.js, `dkKeepFocus`) and the place of 总览's list (over.js, `ovStay` and `ovDraw`,
// under a panel that grows by itself or because the person opened something in it).
//
// stdin: {"root": the repository}
// stdout: {"focus": [[what, which control has it after], …], "stay": [[what, the list's place before and after], …]}

const fs = require('fs');
const { line, block, stmt, worldOf } = require('./from_page.js');
const { root } = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(`${root}/web/${name}`, 'utf8');
const desk = read('desk.js'), over = read('over.js');
const out = { focus: [], stay: [] };

// ---------- the focus ----------
let focused = null;
const control = (name, data = {}, href = '') => ({ name, tagName: href ? 'A' : 'BUTTON', dataset: data, getAttribute: k => (k === 'href' && href ? href : null), focus(o) { focused = `${name}${o && o.preventScroll ? '' : ' (and scrolled to)'}`; } });
const section = kids => ({ kids, contains(x) { return x === this || this.kids.includes(x); }, querySelectorAll() { return this.kids; } });
const listeners = [];
const given = {
  document: { activeElement: null, addEventListener: (type, f) => listeners.push([type, f]) }, route: { name: 'over' },
  $: sel => ({ '#ov': given.page, '#ovPlug': given.plug })[sel] || null, plug: {}, page: null, OV: { plugged: 0 },
  ovPage() {}, dkPlugParts(view, box) { if (view === 'over' && box === given.plug) given.grow(); },
};
given.__text = "'use strict';\n" + [line(desk, 'const DK_CTRL = '), line(desk, 'const dkCtrl = '), block(desk, 'function dkKeepFocus('), block(over, 'function ovStay('), block(over, 'function ovDraw('),
  stmt(over, "document.addEventListener('click', e => { if (route.name === 'over' && e.target.closest && e.target.closest('#ovPlug'))")].join('\n') + '\n__f.dkKeepFocus = dkKeepFocus; __f.ovStay = ovStay; __f.ovDraw = ovDraw;';
given.__f = {};
with (worldOf(given)) { eval(__text); }
const { dkKeepFocus, ovStay, ovDraw } = given.__f;

const again = (what, before, on, after) => {
  const el = section(before);
  focused = null; given.document.activeElement = on === 'itself' ? el : on;
  dkKeepFocus(el, () => { el.kids = after; });
  out.focus.push([what, focused]);
};
const alike = n => [control(`first ${n}`, { acDo: 'all' }), control(`way ${n}`, {}, '#/plans'), control(`second ${n}`, { acDo: 'all' }), control(`other ${n}`, { acDo: 'how' })];
const [a, way, b] = alike(1), was = [a, way, b];
again('the same control', was, a, alike(2));
again('of several alike the one in its place', was, b, alike(2));
again('a way by where it leads', was, way, alike(2));
again('one of them is left', was, b, alike(2).slice(0, 2));
again('it is gone', was, b, [control('x', { acDo: 'more' })]);
again('elsewhere on the page', was, control('outside', { acDo: 'all' }), alike(2));
again('on the section itself', was, 'itself', alike(2));
again('nowhere', was, null, alike(2));

// ---------- the place of the list ----------
// (a list 600 high at 100 from the top: ABOVE it something of that height, then rows of 40, under them the folded ones)
const listed = (above, rows, old, scrollTop) => {
  const body = { scrollTop, getBoundingClientRect: () => ({ top: 100, bottom: 700 }) };
  const row = (id, at, folded) => ({ dataset: { id }, matches: sel => folded === (sel === '.ov-old li'), getBoundingClientRect: () => ({ top: 100 + at - body.scrollTop, bottom: 140 + at - body.scrollTop }) });
  const all = [...rows.map((id, i) => [row(id, above + 40 * i, false), false]), ...old.map((id, i) => [row(id, above + 40 * (rows.length + i), true), true])];
  body.querySelectorAll = sel => all.filter(([, folded]) => (sel.includes('.ov-row') && !folded) || (sel.includes('.ov-old li') && folded)).map(([x]) => x);
  return body;
};
const holder = body => ({ body, querySelector(sel) { return sel === '.ov-body' ? this.body : null; } });
const names = (n, p) => Array.from({ length: n }, (_, i) => `${p}${i}`);
const stay = (what, [above, rows, old, at], [above2, rows2, old2]) => {
  const el = holder(listed(above, rows, old, at));
  ovStay(el, () => { el.body = listed(above2, rows2, old2, 0); });
  out.stay.push([what, at, el.body.scrollTop]);
};
const rows = names(20, 'm-'), old = names(20, 'z-');
stay('what is above grew', [400, rows, old, 500], [700, rows, old]);
stay('it shrank', [400, rows, old, 500], [300, rows, old]);
stay('a row came in above', [400, rows, old, 500], [400, ['new', ...rows], old]);
stay('in the folded list', [400, rows, old, 1300], [700, rows, old]);
stay('at the top', [400, rows, old, 0], [700, rows, old]);
stay('above the lists', [900, rows, old, 50], [1200, rows, old]);
stay('the row is gone', [400, rows, old, 500], [700, rows.slice(5), old]);
// (a panel over the list: one that grew by itself, one the person opened something in, just now and a while ago)
const now = Date.now();
const panel = (what, pressed) => {
  given.page = holder(listed(400, rows, old, 500));
  given.grow = () => { const at = given.page.body.scrollTop; given.page.body = listed(700, rows, old, at); };
  given.OV.plugged = 0;
  if (pressed !== null) { for (const [, f] of listeners) f({ target: { closest: sel => (sel === '#ovPlug' ? {} : null) } }); given.OV.plugged -= pressed; }
  ovDraw();
  out.stay.push([what, 500, given.page.body.scrollTop]);
};
panel('a panel grew by itself', null);
panel('the person opened something in it', 0);
panel('that was a while ago', 5000);
if (Math.abs(Date.now() - now) > 1500) throw new Error('too slow to tell');
process.stdout.write(JSON.stringify(out));
