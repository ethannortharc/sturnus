// What stays as the person had it when a part of the page is drawn anew, run as the browser runs it, for
// tests/package.rs: the focus (desk.js, `dkKeepFocus`) and the place of 总览's list (over.js, `ovStay` and `ovDraw`,
// under a panel that grows by itself or because the person opened something in it); and the marks that turn as long as
// something is at work, whose clock is the page's (app.js).
//
// stdin: {"root": the repository}
// stdout: {"focus": [[what, which control has it after], …], "stay": [[what, the list's place before and after], …],
//          "clock": [[a mark, when it began before and after], …], "later": [[how much later one moves than the first,
//          when it began, how far its steps are from the others'], …], "written": [[what is written into the page, how
//          often what moves was gone through, when each began], …], "calm": [[what, whether they move by steps], …],
//          "steps": [how each of them moves while nobody touches the page], "safari": [the same in Safari]}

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
  $: sel => ({ '#ov': given.page, '#ovPlug': given.plug })[sel] || null, plug: {}, page: null, OV: { plugged: 0 }, fgOver() {},
  ovPage() {}, dkPlugParts(view, box) { if (view === 'over' && box === given.plug) given.grow(); },
};
given.__text = "'use strict';\n" + [line(desk, 'const DK_CTRL = '), line(desk, 'const dkCtrl = '), block(desk, 'function dkKeepFocus('), block(over, 'function ovStay('), block(over, 'function ovDraw('),
  stmt(over, "for (const on of ['click', 'keydown']) document.addEventListener(on, e => { if (route.name === 'over'")].join('\n') + '\n__f.dkKeepFocus = dkKeepFocus; __f.ovStay = ovStay; __f.ovDraw = ovDraw;';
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
// (a part written in the page as it stands, no row of the lists in sight: that part has kept the place itself)
const stands = holder(listed(900, rows, old, 50));
ovStay(stands, () => { stands.body.scrollTop = 202; });
out.stay.push(['a part over what is read grew', 50, stands.body.scrollTop]);
// (a panel over the list: one that grew by itself, one the person opened something in, just now and a while ago)
const now = Date.now();
const panel = (what, pressed) => {
  given.page = holder(listed(400, rows, old, 500));
  given.grow = () => { const at = given.page.body.scrollTop; given.page.body = listed(700, rows, old, at); };
  given.OV.plugged = 0;
  if (pressed !== null) { for (const [, f] of listeners) f({ target: { closest: sel => (sel === '#ovTop, #ovFigs, #ovPlug' ? {} : null) } }); given.OV.plugged -= pressed; }
  ovDraw();
  out.stay.push([what, 500, given.page.body.scrollTop]);
};
panel('a panel grew by itself', null);
panel('the person opened something in it', 0);
panel('that was a while ago', 5000);
if (Math.abs(Date.now() - now) > 1500) throw new Error('too slow to tell');

// ---------- the marks that turn ----------
const app = read('app.js'), from = app.indexOf('const CALM = '), to = app.indexOf('\n', app.indexOf('setInterval(() => { if (performance.now() - handAt > CALM)', from));
if (from < 0 || to < from) throw new Error('the marks are not where they were');
const turns = (name, startTime, iterations, duration = 1500, delay = 0) => { const t = { iterations, duration, delay, easing: 'linear' }; return { animationName: name, startTime, effect: { getTiming: () => ({ ...t }), updateTiming: x => Object.assign(t, x) } }; };
const moves = l => l.map(a => a.effect.getTiming().easing);
function marksIn(safari, some) {
  const hears = {}, every = [], hear = (k, f, how) => { hears[k] = f; if (!(how === true || how.capture) && k !== 'blur') throw new Error(k + ' is not heard everywhere on the page'); };
  const w = { ms: 0, front: true, hears, looks: 0, frames: [], starts: name => hears.animationstart({ animationName: name }) };
  const page = { addEventListener: hear, hasFocus: () => w.front, getAnimations: () => { w.looks++; return some; } };
  const Sees = class { constructor(f) { w.writes = (...kinds) => f([{ addedNodes: kinds.map(nodeType => ({ nodeType })) }]); } observe(e, how) { if (e !== page || !how.childList || !how.subtree) throw new Error('not all that is written is seen'); } };
  const marks = { performance: { now: () => w.ms }, setInterval: f => every.push(f), requestAnimationFrame: f => w.frames.push(f), MutationObserver: Sees, CSS: { supports: (what, how) => safari && what === 'font' && how === '-apple-system-body' }, window: { addEventListener: hear }, document: page };
  marks.__text = `'use strict';\n${app.slice(from, to)}`;
  with (worldOf(marks)) { eval(__text); }
  w.then = (wait, does) => { w.ms += wait; if (does) does(); for (const f of every) f(); return moves(some); };
  return w;
}
// (what turns without an end, in the page or in front of or behind a thing of it, goes by the page's own clock from its
// first moment; what ends keeps its own, and so does what is told of by another name)
out.clock = [];
const some = [turns('spin', 1234.5, Infinity), turns('spin', null, Infinity), turns('spin', 1234.5, 1), turns('beat', 1234.5, Infinity, 2400)], had = some.map(a => a.startTime), m = marksIn(false, some);
m.starts('spin');
some.forEach((a, i) => out.clock.push([`${a.animationName} ${a.effect.getTiming().iterations === Infinity ? 'without an end' : 'once'}`, had[i], a.startTime]));
// (twenty of a kind that begin in one frame are gone through once; those of the next frame again)
for (let i = 0; i < 20; i++) m.starts('spin');
if (m.looks !== 1 || m.frames.length !== 1) throw new Error(`gone through ${m.looks} times`);
m.starts('beat');
for (const f of m.frames.splice(0)) f();
m.starts('spin');
if (m.looks !== 3 || m.frames.length !== 1) throw new Error(`gone through ${m.looks} times, a frame later`);
for (const f of m.frames.splice(0)) f();
// (three dots that swell one after another: the later ones with the first, each as much later as it was, and by steps that
// fall on the others')
const dots = [0, 200, 130, -130].map(d => turns('dots', 1234.5, Infinity, 1000, d));
marksIn(false, dots).starts('dots');
out.later = dots.map(a => [a.effect.getTiming().delay, a.startTime, Math.abs((a.startTime + a.effect.getTiming().delay) % 50)]);
// (what is written anew goes by it before it is first shown, whatever its name; words alone that change are no reason to look)
const anew = [turns('spin', 1234.5, Infinity), turns('beat', 1234.5, Infinity, 2400), turns('fade', 1234.5, 1)], n = marksIn(false, anew);
n.writes(3, 3);
out.written = [['words', n.looks, ...anew.map(a => a.startTime)]];
n.writes(3, 1);
out.written.push(['a row', n.looks, ...anew.map(a => a.startTime)]);
// (nobody has touched the page for a while, or another window is in front)
out.calm = [];
const then = (what, wait, does) => { const by = new Set([0, 1, 3].map((l => i => l[i] !== 'linear')(m.then(wait, does)))); if (by.size !== 1) throw new Error(`${what}: some of them by steps`); out.calm.push([what, ...by]); };
then('a moment after it was opened', 1000);
then('left alone', 7500);
out.steps = moves(some);
// (and one that begins then)
const late = [turns('blinkdot', 99, Infinity, 1600), turns('blinkdot', 99, 2, 1600), turns('blinkdot', 99, Infinity, 20)];
some.push(...late);
m.starts('blinkdot');
out.steps.push(...moves(late));
some.length -= late.length;
then('the pointer moved', 60000, () => m.hears.pointermove());
then('left alone again', 8500);
then('a key was pressed', 0, () => m.hears.keydown());
then('another window came to the front', 100, () => { m.front = false; m.hears.blur(); });
then('back to this one', 100, () => { m.front = true; m.hears.focus(); });
then('a page within it has the keys', 100, () => m.hears.blur());
const there = [turns('spin', 7, Infinity), turns('spin', 7, 1)];
out.safari = [...marksIn(true, there).then(20000), ...there.map(a => a.startTime)];
process.stdout.write(JSON.stringify(out));
