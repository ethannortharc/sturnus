// The whole page as a browser loads it, in one shared scope: every script of web/index.html in its order, the other
// built-in plugins' scripts, then this plugin's, over a page that only knows its elements' ids. For tests/frame.rs:
// where the way in to 「统计」 is (the row, the strip, a phone's menu, search) with the plugin, without it (the usage
// plugin's figures are there then) and with neither, a page opened at its address before the deck's first word, the addresses a session's row leads to, the row's ··· menu, and
// what the usage plugin counts at the start.
//
// stdin: {"root": the repository, "plugins": [the other built-in plugins' ids, in their order], "phone": bool, "bare": without
//         this plugin}
// stdout: one object: each case's name → what was there. One page a run: several in one process share what the engine
//         has learned of their globals, and one then does not see what another had not

const input = JSON.parse(require('fs').readFileSync(0, 'utf8')), frame = require('../../deck/tests/whole_page.js')(input), nothing = () => {};

const MINE = 'crates/machine/web/machine.js', out = {};
const SAMPLE = `MC.j = { mem: { total: 1000, used: 250, swap_used: 0, level: 0 }, cpu: { share: .3, cores: 4, load: 1 }, disk: { total: 10000, left: 1000, level: 0 } };
  MC.who = mcWhoOf({ sessions: [{ id: 'claude:a', mem: 100, n: 1, cpu: 30 }], others: [{ name: 'x', mem: 30, n: 1 }] }); render();`;
const search = p => { const of = q => p.run(`kPalPages(${JSON.stringify(q)}).map(x => x.href)`); return { zh: of('统计'), en: of('figures') }; };
const mobile = input.phone, o = out;
// ---- without the plugin: with the usage plugin's figures the page is there without this machine; with neither there is no
// way in anywhere, and the page itself says what is off
function without() {
  const bare = frame(mobile, '#/');
  bare.state();
  const shown = p => { p.run("location.hash = '#/figures'"); p.tell('hashchange', {}); return p.run('DKPLUG.figs.map(g => g.key)'); };
  Object.assign(o, { search: search(bare), route: bare.run("location.hash = '#/machine'; parseRoute().name"), menu: mobile ? (bare.run('openMenu()'), bare.ids.menuBody.html.includes('#/figures')) : bare.ids.ks.html.includes('#/figures'), docks: bare.run('dkDocks().map(d => d.key)').includes('figures'), page: shown(bare) });
}
function withIt() {
  // ---- opened at its address: the plugin's script comes, then the deck's first word
  const p = frame(mobile, '#/figures/machine');
  o.counted_before = p.run('[...US.out.keys()]');
  p.load(MINE); p.state();
  o.cold = p.run(`[route.name, !!$('#mcWho')]`);
  // (the scripts are in, and the person goes on at once: what was opened is counted, before the first beat)
  const counted = p => p.run('[...US.out.values()].map(e => [e.n, e.d, e.o])');
  p.run('plugSay(false)'); o.counted = counted(p);
  p.run("location.hash = '#/agents'"); p.tell('hashchange', {}); o.counted_next = counted(p);
  p.run("location.hash = '#/machine'"); p.tell('hashchange', {}); o.counted_old = counted(p);  // (the address it had)
  // (an address that means nothing: the first page, once the deck has said which plugins are on)
  { const n = frame(mobile, '#/no-such-page'); n.state(); n.run('plugSay(false)'); const early = counted(n); n.run('plugSay(true)'); o.nowhere = [early, counted(n)]; }
  // (the new-session page for a project is the first page, and says so itself)
  if (!mobile) { const n = frame(mobile, '#/new/one'); o.new_here = counted(n); }
  p.run(SAMPLE);
  const href = p.ids.mcWho.html.match(/<a href="([^"]+)"/)[1];
  o.row = [href, p.run(`location.hash = ${JSON.stringify(href)}; parseRoute().name`)];
  p.run("location.hash = '#/figures'");
  o.search = search(p); p.run("LANG = 'en'"); o.search_en = search(p); p.run("LANG = 'zh'");
  if (mobile) { p.run('openMenu()'); o.menu = p.ids.menuBody.html.includes('#/figures'); return; }
  o.menu = p.ids.ks.html.includes('#/figures');
  p.run('sideOff = true; kDrawSide()'); o.strip = p.ids.ks.html.includes('#/figures'); p.run('sideOff = false; kDrawSide()');
  // ---- the row's ···: shut by going elsewhere, by Escape and by a click beside it; with the keyboard the focus goes along
  const open = () => p.run('[KV.places, $("#ks").innerHTML.includes("ks-menu")]');
  const click = (sel, detail) => p.tell('click', { target: { closest: s => (s === sel ? { dataset: {} } : null), dataset: {} }, detail, preventDefault: nothing, stopPropagation: nothing });
  const escape = () => { p.document.activeElement = p.body; p.tell('keydown', { key: 'Escape', target: p.body, preventDefault: nothing, stopImmediatePropagation: nothing, stopPropagation: nothing }); };
  const did = f => { p.focused.length = 0; f(); return [open(), [...p.focused]]; };
  o.places = { mouse: did(() => click('[data-kplaces]', 1)), beside: did(() => click('nothing', 1)), keys: did(() => click('[data-kplaces]', 0)), escape: did(escape) };
  click('[data-kplaces]', 1); p.run("location.hash = '#/agents'");
  o.places.elsewhere = did(() => p.tell('hashchange', {}));
  p.run("location.hash = '#/figures'"); p.tell('hashchange', {});
  // (gone to the desk with a small menu open: none is left open behind it, where Escape is the desk's)
  o.desk = ['[data-kplaces]', '[data-karr]', '[data-kmenu]'].map(b => {
    p.run("location.hash = '#/k/s-1'"); p.tell('hashchange', {}); click(b, 1);
    const up = () => p.run('[KV.places, KV.arr, KV.menu].filter(Boolean).length'), was = up();
    p.run("location.hash = '#/desk'"); p.tell('hashchange', {}); return [p.run('route.name'), was, up()];
  });
  // ---- a session's head: what stands beside its title, for each page of it
  o.head = {};
  p.run("location.hash = '#/k/s-1'"); p.tell('hashchange', {});
  // (its ··· menu, with the keyboard and with the mouse)
  const menu = () => p.run('KV.menu'), used = f => { p.focused.length = 0; f(); return [menu(), [...p.focused]]; };
  o.menu_k = { keys: used(() => click('[data-kmenu]', 0)), escape: used(escape), mouse: used(() => click('[data-kmenu]', 1)) }; escape();
  p.run('delete sig.khead');
  for (const [k, up, past, tab] of [['chat', 1, 0, 'chat'], ['term', 1, 0, 'term'], ['overview', 1, 0, 'overview'], ['msgs', 1, 0, 'msgs'], ['past', 0, 1, 'chat'], ['past overview', 0, 1, 'overview'], ['nothing', 0, 0, 'chat']]) {
    p.run(`S.reports = ${past ? "{ 'claude:a': {} }" : '{}'}; kDrawHead(S.kept[0], ${up ? 'S.sessions[0]' : 'null'}, '${tab}')`);
    const nav = (p.ids.kpHead.html.match(/<nav class="seg ktabs">(.*?)<\/nav>/s) || ['', ''])[1];
    o.head[k] = [...nav.matchAll(/<a href="[^"]*" class="([^"]*)">([^<]+)<\/a>/g)].map(m => (m[1] ? '*' : '') + m[2]);
  }
}
// ---- the row over the list, with both plugins that have a place in it and a great many things waiting: each name of it with
// its address, every word it shows, its dots; whether the side leads to the briefings anywhere, wide and folded; and the
// briefings in the desk's bar: with a report not looked at yet, and once it was
function theRow() {
  const p = frame(false, '#/tasks');
  for (const f of [MINE, 'crates/tools/web/tools.js']) p.load(f);
  p.state();
  p.run("S.tasks = Array.from({ length: 128 }, (_, i) => ({ id: 't-' + i, shown: 'needs', orphan: false })); S.boards = { a: { calls: 140 } }; S.review = { new: 5 }; sideOff = false; kDrawSide()");
  const wide = p.ids.ks.html, nav = wide.match(/<nav class="ks-nav">.*?<\/nav>/s)[0], words = html => html.replace(/<svg.*?<\/svg>/gs, '').replace(/<[^>]*>/g, '').replace(/\s+/g, '');
  p.run('sideOff = true; kDrawSide()');
  const strip = p.ids.ks.html;
  const bar = () => (p.run('dkTabs()').match(/<a href="(#\/review[^"]*)"[^>]*>(.*?)<\/a>/) || ['', '', '']).slice(1).map(x => x.replace(/ title="[^"]*"/, ''));
  p.run("location.hash = '#/desk'; route = parseRoute()");
  // (the dot leads to the report it is for: the one written last, the week's for what was found outside since)
  const WRITTEN = "{ day: { key: '2026-12-23', made: 5 }, week: { key: '2026-W51', made: 3 }, month: { key: '2026-11' }, new: 5 }";
  p.run(`S.review = ${WRITTEN}`);
  const fresh = bar();
  p.run('S.review.new = 6');
  const found = bar();
  p.run('S.review.new = 0');
  o.places_row = { names: [...nav.matchAll(/<a class="ks-chip[^"]*"[^>]*href="([^"]+)"[^>]*>.*?<span>([^<]*)<\/span>/gs)].map(m => [m[1], m[2]]), words: words(nav), dots: nav.split('class="ks-dot').length - 1,
    briefings: [wide.includes('#/review'), strip.includes('#/review')], tasks: (strip.match(/<a href="#\/tasks"[^>]*>(.*?)<\/a>/s) || ['', '?'])[1].replace(/<svg.*?<\/svg>/gs, ''), desk: [fresh, found, bar()] };
  // (what is read out of a way in begins with the name it is seen under, in both languages, whatever there is to say)
  p.run('MC.j = { mem: { total: 1000, used: 990, swap_used: 0, level: 2 }, cpu: { share: .3, cores: 4, load: 1 }, disk: { total: 10000, left: 9000, level: 0 } }; sideOff = false');
  const heard = lang => { p.run(`LANG = '${lang}'; kDrawSide()`); const h = p.ids.ks.html.match(/<nav class="ks-nav">.*?<\/nav>/s)[0];
    return [...h.matchAll(/<a class="ks-chip[^>]*aria-label="([^"]*)"[^>]*>.*?<span>([^<]*)<\/span>/gs)].map(m => [m[2], m[1].startsWith(m[2])]).concat([['···', /data-kplaces[^>]*aria-label="(更多|More)/.test(h)]]); };
  o.read_out = [...heard('en'), ...heard('zh')];
  p.run("LANG = 'zh'");
}
// ---- a press takes a moment: what is drawn over something already there waits until the button is up, and is drawn then
function pressed() {
  const p = frame(false, '#/tasks'), press = more => p.tell('pointerdown', { pointerType: 'mouse', button: 0, target: p.body, ...more }), up = () => p.tell('pointerup', { target: p.body });
  p.state();
  p.run("var now = 5000, drawn = [], put = n => { draw('here', n, () => drawn.push(n)); return drawn.splice(0); }; performance = { now: () => now }; put(0)");
  p.world.setTimeout = f => f(); p.world.render = () => p.run("drawn.push('anew')");
  const put = n => p.run(`put(${n})`), o = out.pressed = {};
  press(); o.held = put(1); o.first = p.run("draw('there', 1, () => drawn.push('first')); drawn.splice(0)");
  up(); o.up = p.run('drawn.splice(0)'); o.after = put(1);
  press(); up(); o.nothing = p.run('drawn.splice(0)');  // (nothing waited: nothing more is drawn)
  press({ pointerType: 'touch' }); o.touch = put(2);
  press({ button: 2 }); o.right = put(3);
  press(); p.run('now += 2500'); o.long = put(4);  // (its coming up was never told)
}
// ---- nothing to show: until the deck has said which plugins are on it may be on its way, then what is off is said
function saysOff() {
  const p = frame(mobile, '#/figures');
  p.state(); const before = p.run('fgOff()'); p.run('PLUG.known = true');
  o.said = [before.includes('读取中'), p.run('fgOff()').includes('本机统计')];
}
// ---- the plugin switched off, in a browser that has no room for the new list: what it remembered of the old one is gone
// before the page is loaded anew, or the page would be loaded anew again and again
async function switchedOff() {
  const p = frame(mobile, '#/figures'), kept = { 'deck.plugins': JSON.stringify([{ id: 'machine', on: true }]) };
  let again = 0;
  p.world.fetch = async () => ({ ok: true, status: 200, headers: { get: () => null }, json: async () => ({ ok: true, plugins: [{ id: 'machine', on: false, name: 'x' }] }) });
  p.world.localStorage.removeItem = k => { delete kept[k]; };
  p.world.localStorage.setItem = () => { throw new Error('no room'); };
  p.world.location.reload = () => { again += 1; };
  await p.run("PLUG.loaded.add('machine'); plugLoad()");
  o.off = [again > 0, Object.keys(kept)];
}
// ---- the script does not come at first: it is asked for again, once, and its part of the page is there then. The page is
// the deck's own: it is there, and counted, from the first
async function comesLate() {
  const p = frame(mobile, '#/figures'), said = [], asks = [];
  let down = true;
  p.document.addEventListener('plugs', e => said.push(e.detail));
  p.world.fetch = async () => ({ ok: true, status: 200, headers: { get: () => null }, json: async () => ({ ok: true, plugins: [{ id: 'machine', on: true, name: 'x', styles: [], scripts: ['/plug/machine/machine.js'] }] }) });
  p.body.appendChild = s => { if (!s.src) return; asks.push(s.src); Promise.resolve().then(() => { if (down) return s.onerror(); p.load(MINE); s.onload(); }); };
  p.state();
  const now = () => [p.run('route.name'), p.run('DKPLUG.figs.length'), asks.length, p.run('[...US.out.values()].map(e => [e.n, e.o])')];
  await p.run('plugLine'); o.late = [now()];
  down = false; await Promise.all([p.run('plugLoad()'), p.run('plugLoad()')]);
  o.late.push(now(), [...said]);
}
// ---- the plugin remembered from the last time, and the deck slow to say which are on: the page is counted as soon as the
// scripts have run, before any beat of the counting
async function remembered() {
  const list = JSON.stringify([{ id: 'machine', on: true, scripts: ['/plug/machine/machine.js'] }]);
  const p = frame(mobile, '#/figures', { kept: { 'deck.plugins': list }, append: s => { if (s.src) Promise.resolve().then(() => { p.load(MINE); s.onload(); }); } });
  p.state(); await new Promise(r => setImmediate(r));
  o.remembered = [p.run('route.name'), p.run('[...US.out.values()].map(e => [e.n, e.o])')];
}
if (input.bare) without(); else { withIt(); if (!mobile) { theRow(); pressed(); } }
(input.bare && !input.plugins.includes('usage') ? Promise.resolve(saysOff()) : input.bare ? switchedOff().then(comesLate).then(remembered) : Promise.resolve()).then(() => process.stdout.write(JSON.stringify(out)));
