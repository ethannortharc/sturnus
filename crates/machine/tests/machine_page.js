// The plugin's page (crates/machine/web/machine.js) run in node as the browser runs it, with the page's own `esc`, `tt`
// (app.js) and `DKPLUG` (desk.js) and stand-ins for the rest of the frame it uses, for tests/page.rs.
//
// stdin: {"web": the page's folder, "js": the plugin's script, "answer": what GET /api/machine?who=1&line=1 answered}
// stdout: one object: each case's name → what was drawn, asked or running then

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = f => fs.readFileSync(`${input.web}/${f}`, 'utf8');
const line = (src, begins) => { const l = src.split('\n').find(l => l.startsWith(begins)); if (!l) throw new Error('not found in the page: ' + begins); return l; };
const app = read('app.js'), desk = read('desk.js');

// a page of a few elements: enough for what the script draws into, no layout
class El {
  constructor(id = '', tag = 'div') { Object.assign(this, { id, tag, html: '', children: [], dataset: {}, style: {}, attrs: {}, hidden: false, clientWidth: 400, offsetWidth: 80, textContent: '', className: '', title: '', parentNode: null, isConnected: true }); }
  set innerHTML(v) { this.html = v; this.children = [...v.matchAll(/<span><em><\/em>/g)].map(() => { const o = new El(); o.children = [new El(), new El(), new El()]; o.children[1].firstChild = new El(); return o; }); }
  get innerHTML() { return this.html; }
  setAttribute(k, v) { this.attrs[k] = v; }
  querySelector() { return null; }
  appendChild(c) { this.children.push(c); c.parentNode = this; put(c); }
  prepend(c) { this.children.unshift(c); c.parentNode = this; put(c); }
  remove() { delete els[this.id]; this.isConnected = false; if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(x => x !== this); }
  getContext() { return new Proxy({}, { get: (_, k) => (k === 'createLinearGradient' ? () => ({ addColorStop() {} }) : k === 'clearRect' ? () => { env.pictures += 1; } : () => {}), set: () => true }); }
}
const els = {}, put = e => { if (e.id) els[e.id] = e; };
const env = { now: 10_000_000, asked: [], answer: null, pictures: 0, timers: new Map(), n: 0, ticks: [], frames: [], on: {}, still: false, hash: '#/', desk: false, renders: 0, kept: {}, set: 0, plugs: 0, focused: [], lines: [] };
const page = () => { for (const id of ['view', 'mcWho', 'mcFoot', 'mcNow-mem', 'mcNow-cpu', 'mcNow-disk', 'mcPlot-mem', 'mcPlot-cpu', 'mcPlot-disk']) put(new El(id)); };
const body = `
${line(app, 'const esc = ')}
${line(app, 'const tt = ')}
${line(desk, 'const DKPLUG = ')}
let LANG = 'zh';
const S = { sessions: [{ id: 'claude:b', title: 'B <b>', kind: 'claude' }], kept: [{ id: 's-1', live: 'claude:a', kind: 'claude', title: 'A "<img src=x>"' }] };
const sig = {};
let route = { name: 'home' };
const I = { chev: '' };
const store = { get: (k, d) => (k in env.kept ? env.kept[k] : d), set: (k, v) => { env.kept[k] = v; } };
const draw = (k, data, fn) => { const s = JSON.stringify(data); if (sig[k] === s) return false; sig[k] = s; fn(); return true; };
const phone = () => false;
const kTitle = k => k.title, kHref = k => '#/k/' + k.id, titleOf = s => s.title, mark = k => '<mark ' + k + '>';
const dkGet = async p => { env.asked.push(p); return env.answer; };
const plugLoad = () => { env.plugs += 1; };
const dkSurfOn = () => env.desk, dkStill = () => env.still, dkPlugged = () => {}, drawSettings = () => {};
const Date_ = Date;
const performance = { now: () => env.now };
const location = { get hash() { return env.hash; } };
const setInterval = f => { env.ticks.push(f); };
const setTimeout = (f, ms) => { env.timers.set(++env.n, [f, ms]); return env.n; };
const clearTimeout = n => { env.timers.delete(n); };
const requestAnimationFrame = f => { env.frames.push(f); };
const innerWidth = 1440, innerHeight = 900;
const getComputedStyle = () => ({ color: 'rgb(1, 2, 3)', caretColor: 'rgb(9, 8, 7)' });
const window = { devicePixelRatio: 2, parseRoute: () => ({ name: 'home' }), build: () => {}, render: () => { env.renders += 1; if (route.name === 'machine') DKPLUG.pages.machine.draw(); } };
const parseRoute = () => window.parseRoute(), build = () => { if (route.name === 'machine') DKPLUG.pages.machine.build(); }, render = () => window.render();
{ const Date = class extends Date_ { constructor(...a) { super(...(a.length ? a : [env.now + env.set])); } static now() { return env.now + env.set; } };
var api = (() => { ${fs.readFileSync(input.js, 'utf8').replace("'use strict';", '')}
return { MC, SEA, mcPoints }; })(); }
return { ...api, DKPLUG, go: (hash, desk) => { env.hash = hash; env.desk = desk; route = parseRoute(); build(); render(); }, setLang: l => { LANG = l; render(); } };
`;
const document = { hidden: false, activeElement: null, documentElement: {}, addEventListener: (k, f) => { (env.on[k] = env.on[k] || []).push(f); }, createElement: t => new El('', t), querySelector: s => (s === '.dk-cmd' ? (env.desk ? els.cmd : null) : null), querySelectorAll: s => (s === '#mcWho a, #mcWho button' ? env.lines : []) };
const $ = s => els[s.slice(1)] || null;
page(); put(new El('cmd')); put(new El('dkLine')); put(new El('dkSurf')); els.frame = new El('frame'); els.frame.children.push(els.dkLine); els.dkLine.parentNode = els.frame;
const settle = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };
// (seconds pass: the clock's ticks run at each)
const pass = async s => { for (let i = 0; i < s; i++) { env.now += 1000; for (const f of env.ticks) f(); await settle(); } };
// (the animation goes on for N pictures' time)
const run = n => { for (let i = 0; i < n; i++) { env.now += 60; const t = [...env.timers]; env.timers.clear(); for (const [, [f]] of t) f(); for (const f of env.frames.splice(0)) f(); } };
const took = f => { const n = env.asked.length; return Promise.resolve(f()).then(() => env.asked.slice(n)); };
(async () => {
  const out = {};
  env.answer = input.answer;
  // ---- opened in a tab that is not looked at: nothing is asked for until it is
  document.hidden = true; env.hash = '#/machine';
  new Function('env', 'document', '$', 'El', body)(env, document, $, El); await settle(); await pass(10);
  out.born_hidden = env.asked.length; document.hidden = false; env.hash = '#/'; env.ticks = [];
  const w = new Function('env', 'document', '$', 'El', body)(env, document, $, El);
  await settle();
  const chip = () => { const c = w.DKPLUG.chips[0]; return { say: c.say(), dot: c.dot(), href: c.href, at: c.at }; };
  out.chip = chip();
  out.elsewhere = await took(() => pass(125));
  document.hidden = true; out.hidden = await took(() => pass(300)); document.hidden = false;
  // ---- the page
  out.page = await took(async () => { w.go('#/machine', false); await settle(); await pass(31); });
  out.view = els.view.html; out.who = els.mcWho.html; out.foot = els.mcFoot.textContent;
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
  // ---- the desk
  env.answer = input.answer; env.pictures = 0;
  out.desk = await took(async () => { w.go('#/desk', true); await settle(); await pass(21); });
  run(5); out.moving = { pictures: env.pictures, timers: env.timers.size, sea: !!els.mcSea, tide: els.mcTide && els.mcTide.attrs['aria-label'], hot: els.mcTide.children.map(c => c.className) };
  // (built anew between a tick of its clock and the picture asked for: the old one's picture does not start a second round)
  for (let i = 0; i < 4; i++) { env.now += 60; const t = [...env.timers]; env.timers.clear(); for (const [, [f]] of t) f(); els.mcSea.remove(); w.go('#/desk', true); for (const f of env.frames.splice(0)) f(); }
  out.anew = env.timers.size; run(2);
  { const cpu = w.MC.j.cpu; w.MC.j.cpu = { ...cpu, share: null }; w.setLang('zh'); out.first = [els.mcTide.attrs['aria-label'].split('，')[1], els.mcTide.children[1].children[2].textContent]; w.MC.j.cpu = cpu; w.setLang('zh'); }
  document.hidden = true; env.pictures = 0; run(3); out.unseen = env.pictures; document.hidden = false;
  w.go('#/', false); out.left_at_once = env.timers.size; env.pictures = 0; run(3); out.left = { pictures: env.pictures, timers: env.timers.size, tide: !!els.mcTide };
  env.still = true; delete els.mcSea; env.pictures = 0; w.go('#/desk', true); for (let i = 0; i < 9; i++) w.setLang('zh'); run(3); out.still = { pictures: env.pictures, timers: env.timers.size };
  env.still = false; env.kept['deck.sea'] = false; w.go('#/desk', true); env.pictures = 0; run(3); out.off = { pictures: env.pictures, timers: env.timers.size, sea: !!els.mcSea, tide: !!els.mcTide };
  out.row = w.DKPLUG.rows.machine();
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
