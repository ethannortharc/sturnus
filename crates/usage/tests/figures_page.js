// 「统计」 in its three places (web/figures.js) with both plugins that give figures, in the whole page as a browser loads it
// (crates/deck/tests/whole_page.js), for tests/active.rs: the page on the sessions' side, the row on 总览 with what is
// pulled out under it, and the card on the desk.
//
// stdin: {"root": the repository, "phone": bool, "scene": which, "active": what GET /api/usage?active=1 answered, "machine":
//         what GET /api/machine?who=1&line=1 answered, "spend": what GET /api/usage?spend=1 answered}
// stdout: "ok" (JSON), or it ends with what was not so. One page a run
'use strict';

const assert = require('assert');
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const PLUGINS = ['usage', 'usage/active', 'machine'];
const go = async (p, to) => { p.run(`location.hash = ${JSON.stringify(to)}`); p.tell('hashchange', {}); await p.quiet(); };
// (whatever is asked for of the two plugins, answered until nothing more is; what was asked)
async function serve(p) {
  const asked = [];
  for (let n = 0; n < 20; n++) {
    const what = ['/api/machine', '/api/usage'].find(k => p.waiting(k));
    if (!what) break;
    const url = p.urls(what)[0], of = input[what === '/api/machine' ? 'machine' : url.includes('spend=1') ? 'spend' : 'active'];
    asked.push(url.replace('/api/', ''));
    const given = { ...of };
    if (what === '/api/machine') { if (!url.includes('who=1')) delete given.who; if (!url.includes('line=1')) delete given.line; }
    await p.answer(what, given); await p.quiet();
  }
  return asked;
}
const begin = async (at, plugins = PLUGINS) => {
  const p = require('../../deck/tests/whole_page.js')({ root: input.root, plugins })(input.phone, at), page = p.real({ view: '' }, true), { body } = page;
  p.run('build()'); p.state(); p.run('PLUG.known = true; render()'); await p.quiet();
  return { p, page, body, $: s => body.querySelector(s), all: s => body.querySelectorAll(s) };
};
const row = (all, at) => all(`${at} .fg-f`).map(f => [f.dataset.fgF, f.querySelector('b').textContent]);
const shown = (all, at) => all(`${at} [data-plug-part]`).filter(x => /^(active|spend|machine)$/.test(x.dataset.plugPart)).map(x => x.dataset.plugPart);
const OVER = { ok: true, on: true, mode: 'follow', rows: [], now: 1_773_144_000, spend: { steps: 0, asked: 0, answered: 0, per_day: 6, all_per_day: 12 } };
const DESK = { now: 1_773_144_000, cards: [], today: [], asks: [], fresh: [], teams: [], shows: [], decided: [], decided_n: 0, ideas: [] };
const NOW = [['work', '5.3'], ['you', '52'], ['cost', '$4.00'], ['mem', '94%'], ['cpu', '25%'], ['disk', '20 GB']];

const SCENES = {
  // The page: the row, then what the tab shows in full, in its order whichever plugin's script came first
  async page() {
    const { p, page, $, all } = await begin('#/figures', PLUGINS.slice().reverse()); p.run('mcLoad()'); const asked = await serve(p);  // (`mcLoad`: its clock's tick, nothing ticks here)
    p.run('render()');
    assert.deepStrictEqual(row(all, '#fgRow'), NOW);
    assert.deepStrictEqual(shown(all, '#fgParts'), ['active', 'spend']);
    assert(!$('.fg-none'));
    assert.strictEqual(asked.filter(a => a.includes('active=1')).length, 1, 'the row and the panel are one answer: ' + asked);
    assert.strictEqual(asked.filter(a => a.includes('spend=1')).length, 1);
    // (its links lead to what stands further down on the same page, or to the other tab)
    const links = all('#fgRow [data-fg-go]').map(b => b.dataset.fgGo);
    assert.deepStrictEqual(links, ['spend', 'machine']);
    const went = []; $('#fgParts [data-plug-part="spend"]').scrollIntoView = () => went.push('spend');
    page.press(all('#fgRow [data-fg-go]')[0]); assert.deepStrictEqual(went, ['spend']);
    // (drawn again with nothing new it is the same row: who stands on a button of it goes on standing there)
    const was = $('#fgRow .fg-row'); p.run('render(); render()'); assert.strictEqual($('#fgRow .fg-row'), was);
    // (the address it had)
    await go(p, '#/tasks'); assert(!$('#fgRow')); await go(p, '#/machine'); p.run('render()');
    assert.deepStrictEqual(row(all, '#fgRow'), NOW); assert.deepStrictEqual(shown(all, '#fgParts'), ['machine']);
  },
  // The two tabs: the agents' figures and the machine's, each at its address, under the same row; a tab asks for what it
  // shows and for the row, and for nothing of the other
  async tabs() {
    const { p, page, $, all } = await begin('#/figures/machine'), first = await serve(p);
    p.run('render()');
    const tabs = () => all('#fgTabs button').map(b => [b.textContent, b.attrs['aria-current'] || '']), at = () => p.run('location.hash');
    assert.deepStrictEqual(tabs(), [['Agent', ''], ['这台机器', 'page']]);
    assert.deepStrictEqual(shown(all, '#fgParts'), ['machine']); assert.deepStrictEqual(row(all, '#fgRow'), NOW);
    assert(first.some(a => a.includes('active=1')) && !first.some(a => a.includes('spend=1')), 'the row is asked for, the cost in detail is not: ' + first);
    const press = async b => { page.press(b); p.tell('hashchange', {}); await p.quiet(); const asked = await serve(p); p.run('render()'); return asked; };
    // (to the other: its own address, its own parts and no other, the row as it was)
    all('#fgTabs button')[0].focus(); const cost = await press(all('#fgTabs button')[0]);
    assert.strictEqual(at(), '#/figures'); assert(cost.some(a => a.includes('spend=1')) && !cost.some(a => a.includes('who=1')), '' + cost);
    assert.deepStrictEqual(shown(all, '#fgParts'), ['active', 'spend']); assert.deepStrictEqual(tabs(), [['Agent', 'page'], ['这台机器', '']]); assert.deepStrictEqual(row(all, '#fgRow'), NOW);
    assert.strictEqual(p.run("document.activeElement.dataset.fgTab"), 'agent', 'the keyboard stays on the tabs');
    // (the row's words 「谁占得多」 lead to the other tab: what they lead to is the first there, and the page is not moved;
    // who went by a key stands on that tab)
    let moved = 0;
    const go_ = all('#fgRow [data-fg-go]').find(b => b.dataset.fgGo === 'machine'); go_.focus(); await press(go_); assert.strictEqual(p.run('document.activeElement.dataset.fgTab'), 'machine');
    assert.strictEqual(at(), '#/figures/machine'); assert.deepStrictEqual(shown(all, '#fgParts'), ['machine']);
    $('#fgParts [data-plug-part="machine"]').scrollIntoView = () => { moved += 1; }; page.press(all('#fgRow [data-fg-go]')[1]); assert.strictEqual(moved, 0);
    // (with one plugin's figures there is nothing to choose between: no tabs, and its figures at either address)
    await go(p, '#/tasks'); p.run("DKPLUG.parts = DKPLUG.parts.filter(x => x.key !== 'machine')"); await go(p, '#/figures/machine'); await serve(p); p.run('render()');
    assert.deepStrictEqual(tabs(), []); assert.deepStrictEqual(shown(all, '#fgParts'), ['active', 'spend']); assert(!$('.fg-none'));
    // (its script still on the way, or not come: that is not "switched off", and the other's figures are not put in its place)
    await go(p, '#/tasks'); p.run("PLUG.list = [{ id: 'machine', on: true }]"); await go(p, '#/figures/machine'); await serve(p); p.run('render()');
    assert.deepStrictEqual(shown(all, '#fgParts'), []); assert.strictEqual($('.fg-none').textContent, '读取中……');
    // (did not come: said, with the one that did in its place, and asked for again at a press)
    p.run("PLUG.failed.add('machine'); render()"); assert.deepStrictEqual(shown(all, '#fgParts'), ['active', 'spend']); assert($('.fg-none').textContent.startsWith('有一部分没加载出来'));
    while (p.waiting('/api/plugins')) { await p.answer('/api/plugins', {}, 0, 500); await p.quiet(); }
    page.press($('.fg-none [data-fg-again]')); await p.quiet(); assert.strictEqual(p.waiting('/api/plugins'), 1);
    p.run("PLUG.failed.clear(); PLUG.whole.add('machine'); render()"); assert(!$('.fg-none'));
    // (which plugins are on not said, as the deck did not answer: said too; and one that is off is not one that did not come)
    p.run("PLUG.known = false; PLUG.missed = true; render()"); assert($('.fg-none [data-fg-again]'));
    p.run("PLUG.known = true; PLUG.missed = false; PLUG.list[0].on = false; PLUG.failed.add('machine'); render()"); assert(!$('.fg-none'));
  },
  // What costs something is asked for where it is in sight; and what comes in does not move what is being read
  async sight() {
    const { p, page, $ } = await begin('#/figures/machine'); await serve(p); p.run('render()'); page.lay('.page', 100, 60); p.run('innerHeight = 700');  // (a low window: who uses the machine is under its edge)
    const m = $('.page'), ask = async () => { p.run('MC.tried = -1e9; mcLoad()'); const url = p.urls('/api/machine')[0]; await serve(p); return url.includes('who=1'); };
    assert.strictEqual(await ask(), false, 'at the head of the page'); m.scrollTop = 1e6; const at = m.scrollTop; assert(at > 1000, 'the page is long: ' + at); assert.strictEqual(await ask(), true);
    for (const part of ['who', 'cpu', 'mem']) {
      input.machine = structuredClone(input.machine); if (part === 'who') input.machine.who.others[0].cpu += .5; else if (part === 'cpu') input.machine.cpu.share += .1; else input.machine.mem.used /= 2;
      const was = $('#fgRow .fg-row'); await ask(); p.run('render()'); assert(part === 'who' || $('#fgRow .fg-row') !== was); assert.strictEqual(m.scrollTop, at, part);
    }
    p.ids.settings.hidden = false; assert.strictEqual(await ask(), false, 'under the settings'); p.ids.settings.hidden = true; assert.strictEqual(await ask(), true);
  },
  // The cost in detail that could not be read again says so; what was asked for before the counts were cleared does not
  // come back; and the span the person went on to is the one that is shown
  async cost() {
    const { p, page, body, $ } = await begin('#/figures'); await serve(p); p.run('drawSettings = () => {}; var shift = 0; { const was = Date.now; Date.now = () => was() + shift; } render()');
    const text = () => $('#fgParts [data-plug-part="spend"]').textContent, urls = () => p.urls('/api/usage').filter(u => u.includes('spend=1')), nth = u => p.urls('/api/usage').indexOf(u);
    const give = async (v, status) => { await p.answer('/api/usage', v, nth(urls()[0]), status); p.run('render()'); };
    // (while the conversations are read for the first time it is asked for every ten seconds, and fails: said at once)
    p.run('SP.j.read = { behind: true, bytes: 1, of: 2 }; shift += 11000; spLoad(false)'); await p.quiet(); await give({}, 500); assert(text().includes('刚才没读到新的') && $('#fgParts [data-sp-again]'), 'at once');
    page.press($('[data-sp-again]')); await p.quiet(); await give(input.spend);
    assert(!text().includes('刚才没读到新的')); p.run('shift += 61000; spLoad(false)'); await p.quiet(); await give({}, 500);
    assert(/刚才没读到新的，这是 \d\d:\d\d 的数字/.test(text()) && text().includes('按项目'), text().slice(0, 200));
    page.press($('[data-sp-again]')); await p.quiet(); await give(input.spend); assert(!text().includes('刚才没读到新的'));
    // (on to thirty days while seven are on their way: what comes of those is nobody's)
    p.run('spLoad(true)'); await p.quiet(); page.press($('[data-sp-days="30"]')); await p.quiet(); assert(urls()[0].endsWith('days=7')); await give({}, 500);
    assert(!text().includes('没读到') && urls()[0].endsWith('days=30'), text().slice(0, 200)); await give(input.spend); assert(text().includes('按项目'));
    // (cleared)
    p.run('spLoad(true)'); await p.quiet(); const before = urls()[0]; p.run('US.sure = Date.now()'); body.insertAdjacentHTML('beforeend', '<button type="button" data-us-clear>x</button>'); page.press($('[data-us-clear]')); await p.quiet();
    await p.answer('clear', { ok: true, msg: 'ok' }); assert.strictEqual(urls().length, 2, 'asked for anew'); await p.answer('/api/usage', input.spend, nth(before)); p.run('render()');
    assert(text().includes('读取中') && !text().includes('按项目'), text().slice(0, 200)); await give(input.spend); assert(text().includes('按项目'));
  },
  // 总览: the same figures over 「活动」; the rest is pulled out one at a time, and asked for only then
  async over() {
    const { p, page, $, all } = await begin('#/over');
    await p.answer('/api/overview', OVER, 0); await p.quiet(); p.run('render()');
    p.run('mcLoad()');  // (its clock's tick: nothing ticks here)
    const first = await serve(p); p.run('render()');
    assert.deepStrictEqual(row(all, '#fgOverRow'), NOW);
    assert.deepStrictEqual(shown(all, '#ov'), ['active']);
    assert(!first.some(a => /spend=1|who=1|line=1/.test(a)), 'nothing that is not shown is asked for: ' + first);
    const buttons = () => all('#fgOverRow [data-fg-open]'), press = k => { page.press(buttons().find(b => b.dataset.fgOpen === k)); }, state = () => [shown(all, '#fgFold'), buttons().map(b => [b.dataset.fgOpen, b.attrs['aria-expanded'], b.textContent])];
    const shut = [[], [['spend', 'false', '费用明细'], ['machine', 'false', '谁占得多']]];
    assert.deepStrictEqual(state(), shut);
    press('spend'); const cost = await serve(p); p.run('render()');
    assert(cost.some(a => a.includes('spend=1')), cost);
    assert.deepStrictEqual(state(), [['spend'], [['spend', 'true', '收起'], ['machine', 'false', '谁占得多']]]);
    assert($('#fgFold [data-plug-part="spend"]').textContent.includes('费用明细'));
    press('machine'); const who = await serve(p); p.run('render()');
    assert(who.some(a => a.includes('who=1')), who);
    assert.deepStrictEqual(state(), [['machine'], [['spend', 'false', '费用明细'], ['machine', 'true', '收起']]]);
    assert($('#mcWho').textContent.includes('别的程序'));
    // (the page drawn anew around it: it is the same one, and goes on)
    const kept = $('#mcWho'); p.run("OV.sig = ''; render()"); assert.strictEqual($('#mcWho'), kept);
    press('machine'); assert.deepStrictEqual(state(), shut);
    // (「怎么算的」 leads to the cost, which is pulled out for it)
    page.press($('[data-ac-do="how"]')); page.press($('.ac-how [data-fg-go="spend"]'));
    assert.deepStrictEqual(state()[0], ['spend']);
    // (left and come back to: as it was, and both sides say the same)
    await go(p, '#/figures'); p.run('render()'); assert.deepStrictEqual(row(all, '#fgRow'), NOW);
  },
  // 总览 opened: the page and its figures stand before any project was read; the lists come with the quick answer, and
  // the whole one, however late, only fills in what it did not know. Neither takes the figures away or moves them
  async opens() {
    const { p, page, $, all } = await begin('#/over'); p.run('mcLoad()'); await serve(p); p.run('render()');
    assert.deepStrictEqual(p.urls('/api/overview'), ['/api/overview?quick=1', '/api/overview']);
    // (the desk's line and news are this page's too; its cards' releases, for which every repository is asked, are not)
    assert.deepStrictEqual(p.urls('/api/desk'), ['/api/desk?said=1']);
    assert.deepStrictEqual(row(all, '#fgOverRow'), NOW); assert.deepStrictEqual(shown(all, '#ov'), ['active']);
    const facts = () => Object.fromEntries(all('.ov-facts [data-ov-filter]').map(b => [b.dataset.ovFilter, [b.querySelector('b').textContent, 'disabled' in b.attrs]]));
    assert(Object.values(facts()).every(([n, off]) => n === '…' && off), JSON.stringify(facts()));
    const kept = [$('#fgOverRow'), $('#ovPlug').firstChild], same = () => $('#fgOverRow') === kept[0] && $('#ovPlug').firstChild === kept[1];
    const now = 1_773_144_000, one = { id: 'm-1', title: 'Made up', kind: 'repo', key: '/w/made-up', folder: true, there: true, sort: 'software', sort_by: 'folder', under: true, st: 'idle', at: now - 60, said_at: now - 60, days: Array(56).fill(1), w7: 7, w30: 30, held: false, has: false, pack: null, files: null, late: false, git: null, soon: true };
    const nth = quick => p.urls('/api/overview').findIndex(u => u.includes('quick=1') === quick);
    await p.answer('/api/overview', { ...OVER, now, rows: [one], soon: true }, nth(true)); await p.quiet();
    const text = () => $('#ov').textContent;
    assert(text().includes('Made up') && text().includes('读取中'), text().slice(0, 300)); assert(same());
    assert.deepStrictEqual(facts().w7, ['1', false]); assert.deepStrictEqual(facts().dirty, ['…', true]);
    // (a second asking on the way does not hold the answer back)
    p.run('OV.again = true'); const git = { there: true, branch: 'main', dirty: 2, upstream: false, ahead: null, gone: false, last: now - 60, tag: '', since_tag: 0, version: '' };
    const { soon, ...whole } = one; await p.answer('/api/overview', { ...OVER, now, rows: [{ ...whole, git }] }, nth(false)); await p.quiet();
    assert.deepStrictEqual(facts().dirty, ['1', false]); assert(!text().includes('读取中'), text().slice(0, 400)); assert(same());
    assert.deepStrictEqual(p.urls('/api/overview'), ['/api/overview'], 'and is asked then');
    // (a quick answer that comes after the whole one is let go)
    await p.answer('/api/overview', { ...OVER, now, rows: [{ ...whole, git }] }, 0); await p.quiet();
    p.run("OV.j = null; OV.sig = ''; ovLoad(true)"); await p.quiet();
    await p.answer('/api/overview', { ...OVER, now, rows: [{ ...whole, git }] }, nth(false)); await p.quiet();
    await p.answer('/api/overview', { ...OVER, now, rows: [one], soon: true }, nth(true)); await p.quiet();
    assert.deepStrictEqual(facts().dirty, ['1', false]);
    // (the whole one fails: what the quick one had from before is not given for how things stand now, whichever of the
    // two comes first; nothing goes on saying that it is being read)
    const old = { ...one, git: { ...git, dirty: 0 } };
    for (const first of [true, false]) {
      p.run("OV.j = null; OV.sig = ''; ovLoad(true)"); await p.quiet();
      for (const quick of [first, !first]) await (quick ? p.answer('/api/overview', { ...OVER, now, rows: [old], soon: true }, nth(true)) : p.answer('/api/overview', {}, nth(false), 500)), await p.quiet();
      assert(text().includes('这次没读到') && /这次没读成，过一会儿会再读。下面是 .+ 读到的，其中 1 个项目的代码和文件没读到/.test(text()) && !/读取中|都收好了/.test(text()), text().slice(0, 500));
    }
    // (read again, and then the next one fails: the last one stands, and says of when it is)
    const next = async (v, code) => { p.run('ovLoad(true)'); await p.quiet(); await p.answer('/api/overview', v, 0, code); await p.quiet(); };
    const good = { ...OVER, now, rows: [{ ...whole, git }] };
    await next(good); assert(!text().includes('这次没读'), text().slice(0, 500));
    await next({}, 500); assert(/下面是 .+ 读到的。/.test(text())); assert.deepStrictEqual(facts().dirty, ['1', false]);
    await next(good); assert(!text().includes('这次没读'), text().slice(0, 500));
    // (something changed by the person while the first two are on their way: the whole one that was asked before it is let go,
    // which is no failure; it is asked again)
    p.run("OV.j = null; OV.sig = ''; ovLoad(true)"); await p.quiet(); await p.answer('/api/overview', { ...OVER, now, rows: [one], soon: true }, nth(true)); await p.quiet();
    p.run('OV.gen++'); await p.answer('/api/overview', good, nth(false)); await p.quiet(); assert(text().includes('读取中') && !text().includes('这次没读'), text().slice(0, 500));
    await p.answer('/api/overview', good, nth(false)); await p.quiet(); assert.deepStrictEqual(facts().dirty, ['1', false]);
    // (and none came at all: said, not "being read")
    p.run("OV.j = null; build(); render()"); await p.quiet(); while (p.waiting('/api/overview')) { await p.answer('/api/overview', {}, 0, 500); await p.quiet(); }
    p.run('render()'); assert(text().includes('这次没读成，过一会儿会再读。') && !text().includes('读取中'), text().slice(0, 300));
    // (from here to another of the desk's pages: the whole of its data is asked for at once)
    while (p.waiting('/api/desk')) { await p.answer('/api/desk', DESK); await p.quiet(); }
    await go(p, '#/said'); assert.deepStrictEqual(p.urls('/api/desk'), ['/api/desk']);
  },
  // From 总览 to the desk's other pages: what it had of the desk was asked for without the releases. 「说过的话」 comes,
  // whichever of its answers is first, or with the one of 总览 still on its way; 「对齐」 does not say that nothing is left to
  // release before that was read
  async leaves() {
    const words = { words: [], ideas: [{ id: 'i-1', at: Date.now() / 1000, text: 'made up thought', state: 'open' }], asks: [], matters: [], work: [] };
    for (const order of [['/api/desk', '/api/words'], ['/api/words', '/api/desk'], null]) {
      const { p, $ } = await begin('#/over');
      if (order) { await p.answer('/api/desk', DESK); await p.quiet(); }
      await go(p, '#/said');
      for (const what of order || ['/api/words']) { await p.answer(what, what === '/api/desk' ? DESK : words); await p.quiet(); }
      assert($('#dkSaid').textContent.includes('made up thought'), order + ': ' + $('#dkSaid').textContent.slice(0, 200));
      assert.strictEqual(p.waiting('/api/desk'), order ? 0 : 1, 'and the whole of the desk is asked for once');
    }
    const card = { id: 'm-1', kind: 'repo', st: 'idle', at: DESK.now, active: true, title: 'Made up', words: 1, said_at: DESK.now, synced: DESK.now, bar: [], ships: false, ahead: 0 };
    const { p, $ } = await begin('#/over'), say = () => $('#dkAlignL').textContent;
    await p.answer('/api/desk', { ...DESK, cards: [card] }); await p.quiet(); await go(p, '#/align');
    assert(say().includes('在看有没有做完了还没发的') && !say().includes('现在没有要你知道的问题'), say());
    await p.answer('/api/desk', {}, 0, 503); await p.quiet(); assert(say().includes('这次没读到') && !say().includes('现在没有要你知道的问题'), say());
    const again = async c => { p.run('DK.at = 0; render()'); await p.quiet(); await p.answer('/api/desk', { ...DESK, cards: [c] }); await p.quiet(); };
    await again({ ...card, ships: true, ahead: 5, bar: [['done', 5]] }); assert(say().includes('做完了，没发') && !say().includes('在看有没有'), say());
    await again(card); assert(say().includes('现在没有要你知道的问题'), say());
  },
  // The desk: the card is put there by the watch, and says the same
  async card() {
    const { p, $, all } = await begin('#/figures/machine'); await serve(p);
    p.run('DK.surf = { piles: [["matters"], ["figures"]], w: [] }; route = { name: "desk" }');
    assert.strictEqual(p.run('dkCardKey("#/figures")'), 'figures');
    assert.strictEqual(p.run('dkCardKey("#/machine")'), 'figures');
    assert.strictEqual(p.run('dkDocks().map(d => d.key).join()'), 'figures');
    const card = () => { p.run("var c = DKC.figures('figures')"); $('#view').innerHTML = p.run('c.html()'); return p.run('[c.title, c.href]'); };
    assert.deepStrictEqual([...card()], ['统计', '#/over']);
    assert.deepStrictEqual(row(all, '#view'), NOW);
    const pulls = () => all('#view [data-dk-th]').map(b => [b.dataset.dkTh, b.attrs['aria-expanded']]);
    assert.deepStrictEqual(pulls(), [['fg:week', 'false'], ['fg:where', 'false'], ['fg:who', 'false']]);
    assert.strictEqual(all('#view .ac-strip').length, 1, "today's strip");
    assert.strictEqual(all('#view .mc-l').length, 3, "the machine's day");
    p.run("DK.th.add('fg:week').add('fg:where').add('fg:who')"); card();
    assert.strictEqual(all('#view .ac-week .ac-strip').length, 7); assert($('#view .mc-top').textContent.includes('GB'));
    // (in its place among the desk's cards: who pulled a line out with the keyboard stands on that line still)
    p.run('DK.th.clear(); DK.surf.on = "figures"'); $('#view').innerHTML = '<div id="dkSurf"></div>'; p.run("delete sig[\"dk-surf\"]; dkDrawSurf()");
    const line = () => all('#dkSurf [data-dk-th]').find(b => b.dataset.dkTh === 'fg:who'), was_ = line();
    was_.focus(); p.run("DK.th.add('fg:who'); dkDrawSurf()");
    assert(line() !== was_ && line().attrs['aria-expanded'] === 'true'); assert.strictEqual(p.run('document.activeElement'), line());
    // (it is drawn anew when a figure changed, and only then)
    assert.strictEqual(p.run('c.sig() === DKC.figures("figures").sig()'), true);
    const was = p.run('c.sig()'); p.run('MC.j.mem.used /= 2'); assert.notStrictEqual(p.run('c.sig()'), was);
  },
};
SCENES[input.scene]().then(() => { process.stdout.write('"ok"'); process.exit(0); }, e => { console.error(e); process.exit(1); });
