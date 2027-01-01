// The plugin's page (crates/machine/web/machine.js) run in node as the browser runs it, with the page's own `esc`, `tt`
// (app.js), `DKPLUG` (desk.js) and what is before the person (figures.js), and stand-ins for the rest of the frame it uses,
// for tests/page.rs.
//
// stdin: {"web": the page's folder, "js": the plugin's script, "answer": what GET /api/machine?who=1&line=1 answered}
// stdout: one object: each case's name → what was drawn, asked or running then

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = f => fs.readFileSync(`${input.web}/${f}`, 'utf8');
const line = (src, begins) => { const l = src.split('\n').find(l => l.startsWith(begins)); if (!l) throw new Error('not found in the page: ' + begins); return l; };
const app = read('app.js'), desk = read('desk.js'), figures = read('figures.js');

// a page of a few elements: enough for what the script draws into, no layout
class El {
  constructor(id = '', tag = 'div') { Object.assign(this, { id, tag, html: '', children: [], dataset: {}, style: {}, attrs: {}, hidden: false, clientWidth: 400, offsetWidth: 80, textContent: '', className: '', title: '', parentNode: null, isConnected: true }); }
  set innerHTML(v) { this.html = v; this.found = {}; this.written = (this.written || 0) + 1; for (const [, id] of v.matchAll(/ id="(mc(?:Who|Foot|Now-\w+|Plot-\w+))"/g)) put(new El(id)); }
  get innerHTML() { return this.html; }
  setAttribute(k, v) { this.attrs[k] = v; }
  // (what is asked for within it, by its last class: there when the markup has that class, and the same one each time)
  querySelector(s) {
    const k = s.split('.').pop(), html = this.markup || this.html;
    if (!new RegExp(`class="([^"]* )?${k}[" ]`).test(html)) return null;
    return (this.found = this.found || {})[s] || (this.found[s] = Object.assign(new El(), { markup: /^\.k-/.test(s) ? html.split(k + '"')[1].split('</g>')[0] : html }));
  }
  getBoundingClientRect() { const [left, top, width, height] = this.box || [0, 0, 0, 0]; return { left, top, width, height, right: left + width, bottom: top + height }; }
  appendChild(c) { this.children.push(c); c.parentNode = this; put(c); }
  prepend(c) { this.children.unshift(c); c.parentNode = this; put(c); }
  remove() { delete els[this.id]; this.isConnected = false; if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(x => x !== this); }
}
const els = {}, put = e => { if (e.id) els[e.id] = e; };
const env = { now: 10_000_000, asked: [], answer: null, timers: new Map(), n: 0, ticks: [], frames: [], watched: null, grown: null, piles: [], on: {}, still: false, hash: '#/', desk: false, renders: 0, kept: {}, set: 0, plugs: 0, focused: [], lines: [] };
// (the place for what the plugin shows in full: another one each time it is come to, and what was in the last is gone)
env.place = () => { for (const id of Object.keys(els)) if (/^mc(Who|Foot|Now|Plot)/.test(id)) delete els[id]; return new El('part'); };
const body = `
${line(app, 'const esc = ')}
${line(app, 'const tt = ')}
${line(desk, 'const DKPLUG = ')}
let LANG = 'zh';
const S = { sessions: [{ id: 'claude:b', title: 'B <b>', kind: 'claude' }], kept: [{ id: 's-1', live: 'claude:a', kind: 'claude', title: 'A "<img src=x>"' }] };
const sig = {};
let route = { name: 'home' }, part = null; const place = env.place;
${['const FG = ', 'const FG_HASH = ', 'const FG_TABS = ', 'const fgTabOf = ', 'const fgTabs = ', 'const fgKnown = ', 'const fgTab = ', 'const fgRowOn = ', 'const fgShows = ', 'const fgCardOn = ', 'const fgPulled = ', 'const FG_OVER = '].map(l => line(figures, l)).join('\n')}
${figures.slice(figures.indexOf('function fgSeen('), figures.indexOf('\n}\n', figures.indexOf('function fgSeen(')) + 2)}
const stayPut = (el, fn) => fn();
const I = { chev: '' };
const store = { get: (k, d) => (k in env.kept ? env.kept[k] : d), set: (k, v) => { env.kept[k] = v; } };
const draw = (k, data, fn) => { const s = JSON.stringify(data); if (sig[k] === s) return false; sig[k] = s; fn(); return true; };
const phone = () => false;
const kTitle = k => k.title, kHref = k => '#/k/' + k.id, titleOf = s => s.title, mark = k => '<mark ' + k + '>';
const dkGet = async p => { env.asked.push(p); return env.answer; };
const plugLoad = () => { env.plugs += 1; };
const dkSurfOn = () => env.desk, dkStill = () => env.still, DK = env.DK = { drag: null, surf: { piles: [] }, th: new Set() }, matchMedia = () => ({ addEventListener() {} }), dkPlugged = () => {}, drawSettings = () => {};
const Date_ = Date;
const performance = { now: () => env.now };
const location = { get hash() { return env.hash; } };
const setInterval = f => { env.ticks.push(f); };
const setTimeout = (f, ms) => { env.timers.set(++env.n, [f, ms]); return env.n; };
const clearTimeout = n => { env.timers.delete(n); };
const requestAnimationFrame = f => { env.frames.push(f); };
const innerWidth = 1440, innerHeight = 900;
const getComputedStyle = () => ({ color: 'rgb(1, 2, 3)', caretColor: 'rgb(9, 8, 7)' });
class ResizeObserver { constructor(f) { env.grown = f; } observe(e) { (env.watched = env.watched || []).push(e.id); } disconnect() { env.watched = null; } }
const window = { devicePixelRatio: 2, ResizeObserver, parseRoute: () => (FG_HASH.test(env.hash) ? { name: 'figures', tab: env.hash.endsWith('/machine') ? 'machine' : 'agent' } : { name: env.hash === '#/over' ? 'over' : 'home' }),
  render: () => { env.renders += 1; if (!fgShows('machine')) { place(); part = null; } else DKPLUG.parts[0].mount(part = part || place()); } };
const parseRoute = () => window.parseRoute(), render = () => window.render();
{ const Date = class extends Date_ { constructor(...a) { super(...(a.length ? a : [env.now + env.set])); } static now() { return env.now + env.set; } };
var api = (() => { ${fs.readFileSync(input.js, 'utf8').replace("'use strict';", '')}
return { MC, DIAL, mcPoints }; })(); }
return { ...api, DKPLUG, FG, DK, go: (hash, desk) => { env.hash = hash; env.desk = desk; route = parseRoute(); part = null; place(); render(); }, render: () => render(), part: () => part, setLang: l => { LANG = l; render(); } };
`;
const document = { hidden: false, activeElement: null, documentElement: {}, addEventListener: (k, f) => { (env.on[k] = env.on[k] || []).push(f); }, createElement: t => new El('', t), querySelector: () => null, querySelectorAll: s => (s === '#mcWho a, #mcWho button' ? env.lines : s.split(', ').flatMap(x => (x === '#dkSurf' ? [els.dkSurf] : x === '#dkDock' ? [els.dkDock] : x === '#dkSurf > .dk-pile' || x === '#dkSurf > .dk-pile:not(.drop)' ? env.piles : []))) };
const $ = s => els[s.slice(1)] || null;
put(new El('dkLine')); put(new El('dkSurf')); put(new El('dkDock')); els.frame = new El('frame'); els.frame.children.push(new El('dkBody'), els.dkLine); els.dkLine.parentNode = els.frame; els.frame.children[0].box = [12, 60, 1704, 912];
// (the desk in a window of 1728 by 1050: the line at its foot, the dock over it, and a pile of cards at the left, 260 high)
els.frame.box = [0, 0, 1728, 1050]; els.frame.clientWidth = 1728; els.dkLine.box = [476, 984, 776, 54]; els.dkDock.box = [388, 944, 952, 28];
const pile = high => { const p = new El('pile'); p.box = [14, 170, 560, high]; env.piles = [p]; };
const settle = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };
// (seconds pass: the clock's ticks run at each)
const pass = async s => { for (let i = 0; i < s; i++) { env.now += 1000; for (const f of env.ticks) f(); await settle(); } };
const took = f => { const n = env.asked.length; return Promise.resolve(f()).then(() => env.asked.slice(n)); };
(async () => {
  const out = {};
  env.answer = input.answer;
  // ---- opened in a tab that is not looked at: nothing is asked for until it is
  document.hidden = true; env.hash = '#/figures/machine';
  new Function('env', 'document', '$', 'El', body)(env, document, $, El); await settle(); await pass(10);
  out.born_hidden = env.asked.length; document.hidden = false; env.hash = '#/'; env.ticks = [];
  const w = new Function('env', 'document', '$', 'El', body)(env, document, $, El);
  await settle();
  const fig = w.DKPLUG.figs[0];
  out.fig = { part: fig.part, say: fig.say(), lv: fig.lv(), note: fig.note(), list: fig.list() };
  out.elsewhere = await took(() => pass(125));
  document.hidden = true; out.hidden = await took(() => pass(300)); document.hidden = false;
  // ---- the page
  out.page = await took(async () => { w.go('#/figures/machine', false); await settle(); await pass(31); });
  out.view = w.part().html; out.who = els.mcWho.html; out.foot = els.mcFoot.textContent;
  for (const k of ['mem', 'cpu', 'disk']) { out[k] = els['mcNow-' + k].html; out['plot_' + k] = els['mcPlot-' + k].html; }
  w.setLang('en'); out.who_en = els.mcWho.html;
  // (written anew under who stands on a line of it with the keyboard: on the same line; one gone, on the first)
  const at = (href, more) => ({ dataset: more ? { mcMore: more } : {}, getAttribute: () => href, closest: s => s === '#mcWho', focus() { env.focused.push(href || more); } });
  env.lines = [at('#/k/s-1'), at('#/s/claude%3Ab'), at(null, 'oth')];
  for (const held of [at('#/s/claude%3Ab'), at(null, 'oth'), at('#/k/gone')]) { document.activeElement = held; w.setLang('zh'); w.setLang('en'); }
  out.stands = env.focused.splice(0); document.activeElement = null; w.setLang('zh');
  // ---- the machine's clock set back an hour: asked for as before
  env.set = -3600_000; out.set_back = await took(() => pass(31)); env.set = 0;
  // ---- an answer that is none keeps what was drawn; one in another shape draws nothing of what is wrong
  env.plugs = 0; env.answer = null; await pass(6); out.plugs = env.plugs; out.kept = els.mcWho.html === out.who && els['mcNow-mem'].html === out.mem;
  env.answer = { ok: true, mem: { total: '<b>', used: -5, level: 9 }, cpu: { share: '<b>', cores: null, load: '<b>' }, disk: { total: 1e999, left: null }, who: { sessions: [{ id: { toString: null }, mem: 1, n: 1 }], others: [{ name: { toString: null }, mem: '<i>', cpu: '<i>', n: 1 }, 7, null], more: '<b>', self: 3 }, line: { points: [[1e6, .1, .2, 5, { toString: null }], [1e6 + 30, '<b>', null, '<b>', 7, '<b>'], '<b>', [1]] } };
  w.MC.lineAt = 0; let threw = ''; try { await pass(6); } catch (e) { threw = e.message; }
  out.odd = { threw, html: ['mcNow-mem', 'mcNow-cpu', 'mcNow-disk', 'mcWho', 'mcPlot-mem', 'mcPlot-cpu', 'mcPlot-disk'].map(k => els[k].html).join('') };
  // (two looks with a night between them: two dots, and no line drawn through the hours nothing was read in)
  env.answer = { ...input.answer, line: { points: [[1e6, .1, .1, 5, 5], [1e6 + 28800, null, null, 5, 5, 1], [1e6 + 28830, .1, .1, 5, 5]] } }; w.MC.lineAt = 0; await pass(6); out.night = els['mcPlot-mem'].html; out.night_cpu = els['mcPlot-cpu'].html;
  // (nothing but sessions in one shared service: no sum of what each uses)
  env.answer = { ...input.answer, who: { ...input.answer.who, sessions: ['codex:s', 'codex:t'].map(id => ({ id, mem: 0, cpu: 0, n: 0 })) } }; await pass(6); out.all_shared = els.mcWho.html;
  // (two readings said to be of one moment)
  env.answer = { ...input.answer, line: { points: [[1e6, .1, .1, 5, 5], [1e6, .1, .1, 5, 5]] } }; w.MC.lineAt = 0; await pass(6); out.one_moment = els['mcPlot-mem'].html;
  // ---- who uses the machine far below what is in sight, or under the settings: the processes are not gone through
  env.answer = input.answer; w.go('#/', false); w.go('#/figures/machine', false); await settle(); await pass(3);
  els.mcWho.box = [0, 2600, 800, 600]; await pass(10); out.below = await took(() => pass(31));
  els.mcWho.box = [0, 1200, 800, 600]; out.near = await took(() => pass(2)); put(new El('settings')); await pass(6); out.settings = await took(() => pass(31)); els.settings.hidden = true; delete els.settings;
  // (an answer without them: they are not asked for in a hurry)
  { const { who, line: _, ...rest } = input.answer; env.answer = rest; await pass(6); out.lacking = await took(() => pass(30)); env.answer = input.answer; }
  // ---- on 总览: the figures alone, until what is shown in full is pulled out
  env.answer = input.answer;
  out.overview = await took(async () => { w.go('#/over', false); await settle(); await pass(31); }); out.over_part = !!els.mcWho;
  out.over_open = await took(async () => { w.FG.open = 'machine'; w.render(); await settle(); await pass(11); }); out.over_who = els.mcWho.html === out.who; w.FG.open = '';
  // ---- on the desk's card: the day's lines with the figures; who uses the machine once that thread is pulled
  env.DK.surf.piles = [['matters'], ['said', 'figures']];
  out.card = await took(async () => { w.go('#/desk', true); await settle(); await pass(21); });
  out.card_figs = fig.list().map(f => [f.k, f.lv, (f.pic().match(/M/g) || []).length]);
  out.card_who = await took(async () => { w.DK.th.add('fg:who'); put(new El('mcTop')); w.render(); await settle(); await pass(11); });
  { const t = fig.threads()[0]; out.thread = [t.key, t.body()]; }
  // (the desk's cards moved along until this one is past their edge, in a window that is wider than they are)
  els.dkSurf.box = [340, 0, 1000, 800]; els.mcTop.box = [1400, 100, 560, 300]; await pass(6); out.card_past = await took(() => pass(21)); els.mcTop.box = [1300, 100, 560, 300]; out.card_back = await took(() => pass(3)); els.dkSurf.box = [0, 0, 0, 0]; els.mcTop.box = [0, 0, 0, 0];
  // (under another card of its pile it is not before the person)
  env.DK.surf.piles = [['matters'], ['figures', 'said']]; await pass(10); out.under = await took(() => pass(21));
  env.DK.surf.piles = []; w.DK.th.clear(); w.go('#/', false);
  // ---- the desk
  pile(260);
  out.desk = await took(async () => { w.go('#/desk', true); await settle(); await pass(21); });
  const dial = () => els.mcDial, turn = k => +dial().querySelector(`.hands .${k}`).style.transform.match(/-?[\d.]+/)[0], cls = k => dial().querySelector('.k-' + k).attrs.class;
  const how = () => (dial() ? [w.DIAL.d, dial().className, dial().style.width, /class="hands"/.test(dial().html)] : null);
  out.dial = { how: how(), card: dial().dataset.dkCard, tag: dial().tag, say: dial().attrs['aria-label'], of: ['mem', 'cpu', 'disk'].map(cls), mem: dial().querySelector('.k-mem').querySelector('.n').textContent, memTurn: dial().querySelector('.k-mem').querySelector('.nd').style.transform, watched: env.watched };
  // (the second hand goes on by one a second, whatever the clock's beat; nothing else is drawn, and no picture is asked for)
  { const n = dial().written, at = []; for (let i = 0; i < 5; i++) { env.now += i % 2 ? 1400 : 600; for (const f of env.ticks) f(); at.push(turn('s')); } await settle(); out.hands = { steps: at.slice(1).map((x, i) => (x - at[i] + 360) % 360), written: dial().written - n, timers: env.timers.size, frames: env.frames.length, hour: turn('h'), minute: turn('m') }; const d = new Date(env.now); out.hands.right = [d.getHours() % 12 * 30 + d.getMinutes() / 2, d.getMinutes() * 6]; }
  // (out of sight it stands; looked at again, it is right at once)
  { document.hidden = true; const was = turn('s'); await pass(17); out.unseen = turn('s') - was; document.hidden = false; await pass(1); out.seen = turn('s') - Math.floor(env.now / 1000) % 60 * 6; }
  // (a card that grows: smaller, then the three alone; and back, as large as before)
  out.room = [260, 262, 520, 700, 520, 260].map(h => { pile(h); env.grown(); return how(); });
  pile(700); env.DK.drag = 'x'; env.grown(); out.held = how(); env.DK.drag = null; pile(260); env.grown();
  // (the dock wider; an answer that opens over the line; the window low)
  const again = () => { env.grown(); return w.DIAL.d; }, dock = els.dkDock.box;
  els.dkDock.box = [250, 944, 1228, 28]; out.dock = again(); els.dkDock.box = dock; again();
  { const a = new El('dkAns'); a.box = [300, 560, 1128, 360]; els.frame.children.splice(1, 0, a); out.over = again(); els.frame.children.splice(1, 1); again(); }
  { const f = els.frame.box, l = els.dkLine.box; els.frame.box = [0, 0, 1728, 400]; els.dkLine.box = [476, 334, 776, 54]; els.dkDock.box = [388, 294, 952, 28]; const p = env.piles; env.piles = []; out.low = again(); env.piles = p; els.frame.box = f; els.dkLine.box = l; els.dkDock.box = dock; again(); }
  // (a reading that passes from one whole figure to the next is told at once, on the watch and to who has it read out)
  out.round = [.254, .256, 1.4, -1].map(v => { w.MC.j.cpu = { ...w.MC.j.cpu, share: v }; w.setLang('zh'); return [dial().querySelector('.k-cpu').querySelector('.n').textContent, dial().attrs['aria-label'].split('，')[1]]; }); w.MC.j.cpu = { ...w.MC.j.cpu, share: .25 }; w.setLang('zh');
  // (drawn anew at the beginning of a second, and the clock comes near its end: right within a third of a second from then on)
  { const at = (s, f) => { env.now = Math.ceil(env.now / 60000) * 60000 + s * 1000; f(); }, tick = () => { for (const f of env.ticks) f(); }, now = () => [turn('s') / 6, turn('m')];
    env.kept['deck.dial'] = false; w.setLang('zh'); delete env.kept['deck.dial']; at(58.1, () => w.setLang('zh')); const minute = new Date(env.now).getMinutes(); out.late = [now()]; for (const t of [.7, 1, 1]) { env.now += t * 1000; tick(); out.late.push(now()); } out.late_right = [[58, minute * 6], [59, minute * 6], [0, (minute + 1) % 60 * 6], [1, (minute + 1) % 60 * 6]]; await settle(); }
  { const cpu = w.MC.j.cpu; w.MC.j.cpu = { ...cpu, share: null }; w.setLang('zh'); out.first = [dial().attrs['aria-label'].split('，')[1], dial().querySelector('.k-cpu').querySelector('.n').textContent, cls('cpu')]; w.MC.j.cpu = cpu; w.setLang('zh'); }
  w.go('#/', false); out.left = { dial: !!els.mcDial, watched: env.watched };
  // (the first reading comes while a card is in the hand)
  { const j = w.MC.j; w.MC.j = null; env.DK.drag = 'x'; w.go('#/desk', true); w.MC.j = j; w.setLang('zh'); out.first_held = how(); env.DK.drag = null; w.go('#/', false); }
  env.still = true; w.go('#/desk', true); out.still = [how(), /class="s"/.test(dial().html)]; env.still = false; w.setLang('zh'); out.moving = /class="s"/.test(dial().html);
  env.kept['deck.dial'] = false; w.setLang('zh'); out.off = [how(), /class="hands"/.test(dial().html), ['mem', 'cpu', 'disk'].map(cls)]; await pass(3);
  out.row = w.DKPLUG.rows.machine();
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
