// The plugin's page (crates/tools/web/tools.js) run in node as the browser runs it, with the page's own `esc`, `tt`, `md`
// (app.js) and `DKPLUG`, `dkGet`'s place (desk.js) and stand-ins for the rest of the frame it uses, for tests/page.rs.
//
// stdin: {"web": the page's folder, "js": the plugin's script, "list": what GET /api/tools answered, "one": … ?id=…,
//         "wires": by a connection's id … ?id=… of it, "reach": … ?links=1}
// stdout: one object: each case's name → what was drawn or asked then

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = f => fs.readFileSync(`${input.web}/${f}`, 'utf8');
const line = (src, begins) => { const l = src.split('\n').find(l => l.startsWith(begins)); if (!l) throw new Error('not found in the page: ' + begins); return l; };
const app = read('app.js'), desk = read('desk.js');
const from = app.indexOf('function mdInline'), upto = app.indexOf('function md(src)');
if (from < 0 || upto < from) throw new Error('md is not where it was in app.js');

const env = { now: 1e6, asked: [], posted: [], list: input.list, one: input.one, wires: input.wires, reach: input.reach, hash: '#/', els: {}, on: [], renders: 0, plugs: 0, toasts: [], address: '', on_desk: new Set() };
// (what is drawn has the nodes that can be found again by their key, each with a place it is scrolled to: made anew at
// every drawing, as in a browser, where the old ones and the focus on them are lost)
const El = class {
  constructor() { this.html = ''; this.nodes = []; }
  set innerHTML(v) {
    if (this.nodes.includes(document.activeElement)) document.activeElement = null;
    this.html = v;
    this.nodes = [...v.matchAll(/<[a-z]+ [^>]*data-tls-key="([^"]*)"[^>]*>/g)].map(m => {
      const of = /data-of="([^"]*)"/.exec(m[0]), n = { dataset: { tlsKey: m[1], ...(of ? { of: of[1] } : {}) }, doc: m[0].includes('class="tls-doc"'), scrollTop: 0, closest: () => n, focus: () => { document.activeElement = n; } };
      return n;
    });
  }
  get innerHTML() { return this.html; }
  querySelector(s) { return (s === '.tls-doc' && this.nodes.find(n => n.doc)) || null; }
  querySelectorAll(s) { return s === '[data-tls-key]' ? this.nodes : []; }
  contains(n) { return this.nodes.includes(n); }
};
const document = { hidden: false, activeElement: null, addEventListener: (k, f) => env.on.push(f) };
const body = `
${line(app, 'const esc = ')}
${line(app, 'const tt = ')}
${line(desk, 'const DKPLUG = ')}
${line(desk, 'const DKX = ')}
let LANG = 'zh';
const md = s => '<div class="md">' + esc(s) + '</div>';
const S = { sessions: [], kept: [{ id: 's-1', live: 'claude:a', kind: 'claude', title: 'A "<img src=x>"' }] };
const sig = {}, DKC = {}, DK = { th: env.th = new Set(), surf: { piles: [], pins: [] } };
let route = { name: 'home' }, routedAt = '#/';
const I = { chev: '' }, $ = s => env.els[s.slice(1)] || null;
const draw = (k, data, fn) => { const s = JSON.stringify(data); if (sig[k] === s) return false; sig[k] = s; fn(); return true; };
const kTitle = k => k.title, dkK = id => '#/k/' + id, mark = k => '<mark ' + k + '>', agoT = at => 'ago' + Math.round(at), dkDur = s => 'dur', dkSurfHas = k => env.on_desk.has(k);
const dkThread = (key, head, b) => '<th ' + esc(key) + '>' + head + (DK.th.has(key) ? b() : '');
const dkPlugged = () => { env.plugged = true; };
const dkGet = async p => { env.asked.push(p); const a = p.includes('?links=') ? env.reach : p.includes('?id=connector') ? env.wires[decodeURIComponent(p.split('id=')[1])] : p.includes('?id=') ? env.one : env.list; if (env.hold) await env.hold; return a; };
const plugLoad = () => { env.plugs += 1; }, toast = t => env.toasts.push(t), post = async (what, b) => { env.posted.push([what, b]); return 'answer' in env ? env.answer : { ok: true }; };
const performance = { now: () => env.now }, location = { get hash() { return env.hash; } }, history = { replaceState: (a, b, h) => { env.hash = h; } };
const window = { parseRoute: () => ({ name: 'home' }), dkCardKey: h => 'other:' + h };
const parseRoute = () => window.parseRoute();
const build = () => { if (route.name === 'tools') { env.els.view = new El(); DKPLUG.pages.tools.build(); env.els.tlList = new El(); } };
const render = () => { env.renders += 1; if (route.name === 'tools') DKPLUG.pages.tools.draw(); };
${fs.readFileSync(input.js, 'utf8').replace("'use strict';", '')}
return { TL, TLR, DKPLUG, DKC, DKX, bare: (here, known) => { const was = TL.links; TL.links = { here, known, apart: [] }; const h = tlLinkGroup([], ""); TL.links = was; return h; }, key: h => window.dkCardKey(h), go: h => { env.hash = h; route = parseRoute(); build(); render(); }, link: h => { env.hash = h; if (h === routedAt) return; routedAt = h; route = parseRoute(); build(); render(); }, render, lang: l => { LANG = l; render(); }, drop: () => { S.kept = []; render(); }, known: k => DKPLUG.cards.some(r => r.test(k)) };
`;
const settle = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };
const press = async data => { const k = Object.keys(data)[0], el = { dataset: data }; for (const f of env.on) f({ target: { closest: s => (s === '[data-' + k.replace(/[A-Z]/g, c => '-' + c.toLowerCase()) + ']' ? el : null) } }); await settle(); return el; };
const took = async f => { const n = env.asked.length; await f(); await settle(); return env.asked.slice(n); };
(async () => {
  const out = {}, w = new Function('env', 'document', 'El', body)(env, document, El), html = () => env.els.tlList.html;
  await settle();
  out.elsewhere = env.asked.length; out.plugged = env.plugged;
  const chip = w.DKPLUG.chips[0]; out.chip = [chip.key, chip.href, chip.zh, chip.at]; out.docks = w.DKPLUG.docks;
  // ---- the page: asked for once, then no sooner than half a minute, and never out of sight
  out.first = await took(async () => { w.go('#/tools'); await settle(); w.render(); w.render(); });
  out.folded = html();
  out.soon = await took(() => { env.now += 20_000; w.render(); });
  document.hidden = true; out.hidden = await took(() => { env.now += 90_000; w.render(); }); document.hidden = false;
  out.later = await took(() => w.render());
  await press({ tlsGroup: 'skills' }); await press({ tlsGroup: 'plugins' }); out.unfolded = html();
  // ---- the connections: one opened, with what it can do there; the list read again since does not lose that
  await press({ tls: 'connector:google-drive' }); out.link = html(); await press({ tlsAll: 'connector:google-drive' });
  env.now += 40_000; w.render(); await settle(); env.now += 100; w.TL.one['connector:google-drive'].came = 0; w.TL.open.add('x'); w.render(); w.TL.open.delete('x'); out.link_all = html();
  await press({ tls: 'connector:onenote' }); out.link_none = html(); await press({ tls: 'connector:onenote' });
  // ---- nothing in the list: which agent has none, and of which that is not known
  out.link_bare = [[], ['claude'], ['claude', 'codex']].map(known => w.bare(['claude', 'codex'], known).replace(/<[^>]*>/g, '')); out.link_bare.push(w.bare(['codex'], ['codex']).replace(/<[^>]*>/g, ''), w.bare([], []));
  // ---- while Claude Code is being asked the list is read again soon; asked for by a press; and why it did not answer
  const calm = env.list, asking = JSON.parse(JSON.stringify(calm)), say = h => (/<span class="tls-ask">.*?<\/span>/.exec(h) || [''])[0];
  asking.links.asked = { at: null, busy: true, why: '' }; env.list = asking; out.look = [say(html())];
  // (a press that did not get there: the button is free again, and it is said; nothing is asked for on that account)
  env.answer = { ok: false }; const drawn = html(), toasted = env.toasts.length; let look; out.look_lost = [await took(async () => { look = await press({ tlsLook: '' }); }), look.disabled, env.toasts.slice(toasted), html() === drawn];
  env.answer = { ok: false, msg: 'x' }; look = await press({ tlsLook: '' }); env.answer = undefined; out.look_lost.push(look.disabled, (await press({ tlsLook: '' })).disabled, env.toasts.splice(toasted).length); delete env.answer; env.posted.splice(0);
  out.looked = await took(() => press({ tlsLook: '' })); out.look.push(say(html())); out.look_posted = env.posted.splice(0);
  out.look_soon = await took(() => { env.now += 2_000; w.render(); }); out.look_again = await took(() => { env.now += 600; w.render(); });
  env.list = JSON.parse(JSON.stringify(calm)); env.list.links.asked = { at: 1_700_000_000, busy: false, why: 'no <b>network' }; env.now += 2_600; w.render(); await settle(); out.look.push(say(html()));
  env.list = calm; env.now += 40_000; w.render(); await settle();
  // ---- what a project's page is told of the services its material lies with
  const reaches = async k => (await took(async () => { w.DKX.reach(k, 1); await settle(); })).filter(p => p.includes('links='));
  out.reach_first = w.DKX.reach('onenote', 1); await settle();
  out.reach_asked = [await reaches('onenote'), (env.now += 50_000, await reaches('onenote')), (env.now += 11_000, await reaches('onenote'))];
  // (one the last answer had nothing of: asked for sooner, and not for ever)
  out.reach_missed = []; for (let i = 0; i < 6; i++) { env.now += 2_000; out.reach_missed.push((await reaches('linear')).length); }
  out.reach = ['onenote', 'google drive', 'notion', 'figma', 'slack', 'constructor', 'nobody'].map(k => w.DKX.reach(k, 2));
  w.TLR.v = { figma: { id: 'connector:figma', name: 'Figma', claude: 'sign', codex: 'none' }, slack: { id: 'connector:slack', name: 'Slack', claude: 'bad' }, linear: { id: 'connector:li"near', name: 'x', claude: 'none' }, github: { id: 'connector:github', name: 'GitHub', claude: '', codex: 'none' } };
  out.reach_odd = ['figma', 'slack', 'linear', 'github'].map(k => w.DKX.reach(k, 1));
  // ---- one opened: the address says which, and it is drawn once it has come
  out.opened = await took(() => press({ tls: 'skill:ship' })); out.address = env.hash; out.open = html();
  await press({ tlsDoc: 'skill:ship' }); out.doc = html();
  // ---- drawn anew, what is being read stays where it is, and the focus on it; so does a link's
  const node = k => env.els.tlList.nodes.find(n => n.dataset.tlsKey === k), again = () => { w.TL.all.has('x') ? w.TL.all.delete('x') : w.TL.all.add('x'); w.render(); };
  const doc = node('text:skill:ship'); doc.scrollTop = 120; doc.focus(); again();
  out.held = [node('text:skill:ship') !== doc, node('text:skill:ship').scrollTop, document.activeElement === node('text:skill:ship')];
  node('s:s-1').focus(); again(); out.held.push(document.activeElement === node('s:s-1')); document.activeElement = null;
  // ---- the chip over the list, pressed while one is open: the list alone
  w.link('#/tools'); await settle(); out.back = [w.TL.at, html().includes('tls-o')]; await press({ tls: 'skill:ship' });
  out.toggled = env.renders; await press({ tls: 'skill:ship' }); out.closed = [env.hash, html().includes('tls-o')];
  // ---- its session gone: still by its name
  await press({ tls: 'skill:ship' }); w.drop(); out.gone = html();
  // ---- whose it is, set by the person
  await press({ tlsOwn: '1', id: 'skill:listed' }); out.posted = env.posted.slice(); out.toasts = env.toasts.slice();
  w.lang('en'); out.en = html(); w.lang('zh');
  // ---- opened at an address: the group it stands in is unfolded; one that is no tool's opens nothing
  w.TL.open.clear(); w.go('#/tools/' + encodeURIComponent('skill:listed')); await settle(); out.at = [w.TL.at, html().includes('data-tls="skill:listed"')];
  // ---- its group folded over it: closed with it, and no longer asked for
  await press({ tlsGroup: 'skills' }); env.now += 40_000; out.over = [w.TL.at, env.hash, await took(() => w.render())];
  // ---- whose it is, answered once the page was left: nothing is asked for out of sight
  await press({ tlsGroup: 'skills' }); const late = press({ tlsOwn: '0', id: 'skill:listed' }); w.go('#/'); out.late = await took(() => late);
  w.go('#/tools/%E0%A4%A'); out.odd_address = w.TL.at; w.go('#/tools/' + encodeURIComponent('skill:<b>')); out.bad_id = w.TL.at;
  // ---- the desk
  out.keys = ['#/tools', '#/tools/skill%3Aship', '#/k/s-1'].map(w.key);
  out.known = ['tools', 'tool:skill:ship', 'tool:plugin:browser@shop', 'tool:skill:<b>', 'tool:x:y'].map(w.known);
  const card = w.DKC.tools(); out.card = [card.title, card.n, card.href, card.html()];
  const one = () => w.DKC.tool('skill:ship'); out.one = [one().title, one().href, one().html()];
  for (const x of ['who', 'keys', 'acts', 'how']) env.th.add(`tl:${x}:skill:ship`); out.one_open = one().html();
  out.none = w.DKC.tool('skill:nobody').html();
  // ---- the card of a connection
  const wire = () => w.DKC.tool('connector:google-drive'); wire().load(); await settle(); out.wire = wire().html(); for (const x of ['ways', 'can']) env.th.add(`tl:${x}:connector:google-drive`); out.wire_open = wire().html();
  // (its names shown at a press: so what is drawn says that it is to be drawn anew)
  w.TL.all.delete('connector:google-drive'); const face = () => [JSON.stringify(wire().sig()), wire().html().includes('share_file')], folded = face(); await press({ tlsAll: 'connector:google-drive' }); const shown = face(); await press({ tlsAll: 'connector:google-drive' });
  out.wire_names = [folded[1], shown[1], folded[0] !== shown[0], face()[0] === folded[0]];
  // ---- a card of a tool: read again and not come, what was there stays; gone, nothing of it does
  const load = async () => { env.now += 40_000; w.DKC.tool('skill:ship').load(); await settle(); return w.DKC.tool('skill:ship').html(); };
  const had = env.one; env.one = null; out.lost = await load(); env.one = { ok: true, tool: null }; out.deleted = await load(); env.one = had; out.again = await load();
  // ---- the list says something newer of a tool than its details, which did not come: the newer is shown, and that the rest is from before
  const copy = v => JSON.parse(JSON.stringify(v)), list = env.list, row = (l, id) => l.tools.find(t => t.id === id), ship = copy(list);
  Object.assign(row(ship, 'skill:ship'), { text: 'Newer words.', keys: [{ name: 'Another key', at: '~/other' }] });
  env.list = ship; env.one = null; out.stale = await load(); w.go('#/tools/skill%3Aship'); await settle(); out.stale_page = html(); env.list = list; env.one = had;
  // ---- the list did not come: what was there is said to be from before, on the page and on the desk; so is a tool's card, folded, and nothing is said there of how its last uses ended
  const wrong = copy(had); wrong.tool.who = [{ kept: 's-9', n: 3, looked: 3, bad: 1, last: 100, what: [] }];
  const threads = [...env.th]; env.th.clear(); env.one = wrong; const errs = await load(); env.one = null; env.list = null; const unsure = await load(); w.go('#/tools'); await settle();
  out.before = { page: html(), all: w.DKC.tools().html(), one: unsure, errs: [errs, unsure].map(x => x.includes('有报错')) };
  env.one = had; env.list = list; await load(); w.go('#/tools'); await settle(); out.anew = [html(), w.DKC.tools().html(), w.DKC.tool('skill:ship').html()]; threads.forEach(x => env.th.add(x));
  // ---- one whose file was not read: it is not said to say nothing
  const dark = copy(list), none = copy(had); for (const t of [row(dark, 'skill:plain'), Object.assign(none.tool, { id: 'skill:plain', name: 'plain', who: [] })]) Object.assign(t, { unread: true, text: '', keys: [], acts: [] });
  env.list = dark; env.one = none; env.now += 40_000; w.go('#/tools/skill%3Aplain'); await settle(); env.now += 40_000; w.DKC.tool('skill:plain').load(); await settle(); out.unread = [html(), w.DKC.tool('skill:plain').html()];
  // ---- not read for the list, and read before for its details: those stand
  env.list = list; env.one = had; await load(); Object.assign(row(dark, 'skill:ship'), { unread: true, text: '', keys: [], acts: [] }); env.list = dark; env.one = null; out.read_before = await load();
  env.list = list; env.one = had; env.now += 40_000; w.go('#/tools'); await settle();
  // ---- opened at a tool that was installed since the list was read: found in the next one, with its group unfolded; at one that is nowhere: nothing
  const later = copy(list); later.tools.push({ ...row(list, 'skill:listed'), id: 'skill:late', name: 'late' });
  w.TL.open.clear(); env.list = later; env.now += 5_000; w.go('#/tools/skill%3Alate'); await settle(); const at_first = html().includes('data-tls="skill:late"');
  env.now += 40_000; w.render(); await settle(); out.late_tool = [at_first, html().includes('data-tls="skill:late"'), w.TL.sought];
  w.TL.open.clear(); env.now += 40_000; w.go('#/tools/skill%3Anowhere'); await settle(); out.nowhere = [w.TL.sought, w.TL.open.size]; env.list = list;
  // ---- whose a tool is, said while a list is under way: that one, which may not know of it, is let go, and it is asked for again
  env.now += 40_000; w.go('#/tools'); await settle(); const own = () => w.TL.rows.find(t => t.id === 'skill:ship').own;
  let go; env.hold = new Promise(r => { go = r; }); env.now += 40_000; w.render(); const under = env.asked.length; await press({ tlsOwn: '0', id: 'skill:ship' });
  const said = own(), knows = copy(list); row(knows, 'skill:ship').own = false; env.list = knows; env.hold = null; go(); await settle();
  out.race = [said, own(), env.asked.slice(under)]; env.list = list; env.now += 40_000; w.render(); await settle();
  // ---- when it was last used, by Claude Code's own count: no session is named for it
  const counted = copy(list), ls = l => (/tls-c-ls"[^>]*>/.exec(l.slice(l.indexOf('data-tls="skill:ship"'))) || [''])[0], by = ls(html());
  row(counted, 'skill:ship').count = { n: 9, last: row(list, 'skill:ship').uses.last + 60 }; env.list = counted; env.now += 40_000; w.render(); await settle(); out.last = [by, ls(html())]; env.list = list;
  // ---- how uses ended: of how many that is known, and what went wrong
  const ends = copy(had), end = (n, looked, bad, i) => ({ kept: 's-' + (i + 3), n, looked, bad, last: 100, what: [] });
  ends.tool.who = [[1, 1, 1], [1, 1, 0], [1, 0, 0], [9, 4, 2], [9, 3, 0], [2, 2, 0]].map((a, i) => end(...a, i)); env.one = ends; env.now += 40_000; w.go('#/tools/skill%3Aship'); await settle();
  const ended = h => h.split('<li>').slice(1).map(x => x.split('</li>')[0]).filter(x => /class="n"/.test(x)).map(x => (/<em [^>]*>([^<]*)</.exec(x) || ['', ''])[1]);
  out.ends = [ended(html()), ended(w.DKC.tool('skill:ship').html())]; env.one = had;
  // ---- an answer that is none keeps what was drawn, and asks whether the plugin is on; one out of shape draws nothing wrong
  w.go('#/tools'); await settle(); const was = html(), plugs = env.plugs; env.list = null; env.now += 40_000; w.render(); await settle(); out.kept = html() !== was && html().endsWith(was); out.plugs = env.plugs - plugs;
  let threw = '';
  try {
    env.list = { ok: true, tools: [null, 5, { id: 'x' }, { id: 'skill:odd', name: { a: 1 }, text: 7, own: true, agents: 'claude', keys: [null, { name: 3 }], acts: 'x', uses: { n: '<b>', last: -1, by: {} }, count: [] }], names: [1] };
    env.one = { ok: true, tool: { id: 'skill:odd', own: true, places: [null], files: [1], who: [null, { what: [1] }], inside: 'x', doc: {} } };
    env.now += 40_000; w.render(); await settle(); await press({ tls: 'skill:odd' }); env.now += 40_000; w.render(); await settle(); w.DKC.tools().html(); w.DKC.tool('skill:odd').html();
  } catch (e) { threw = e.stack; }
  out.odd = { threw, html: html() };
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e.stack); process.exit(1); });
