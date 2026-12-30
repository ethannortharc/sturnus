// What a conversation holds that is more than words, as the page draws it (web/show.js, kinds.js, steps.js, graph.js,
// frame.js; docs/design/briefs/75), over the whole page as a browser loads it (whole_page.js). For tests/show.rs and
// tests/kept.rs, one scene a run.
//
// stdin: {"root": the repository, "scene": which, "phone": on a phone; for the scene of a conversation: "kept": the
//         session's row as the deck's state has it, "answers": what the deck answered so far (show_world.js)}
'use strict';

const assert = require('assert');
const { t, asks, turn, open, say, has, placeOf, frames, framed, run } = require('./show_world.js');

const MARK = '"><xss onx="1">&', json = v => ({ body: Buffer.from(JSON.stringify(v)) }), within = (ms, wait, what) => Promise.race([wait, new Promise((_, no) => setTimeout(() => no(new Error(`${what}: nothing after ${ms} ms`)), ms))]);
// (a session of the record, and what is said in it, as the deck gives them)
const ROW = { id: 's-1', kind: 'claude', title: 'A talk', folder: '/w', show: 'w', conv: 'c-1', convs: ['c-1'], state: 'stopped', live: null, at: 1700000400 }, TALK = '/api/transcript?kept=s-1&page=1', STEP = n => `/api/step?kept=s-1&seg=1&n=${n}`, FILE = (n, path, more = '') => `/api/shown?kept=s-1&seg=1&n=${n}&path=${path}${more}`;
const line = (n, who, text, more) => ({ n, seg: 1, at: 1700000000 + n, who, text, kind: 'claude', ...more });
// (its page, open; `goes` draws it with other lines, as when the deck has answered anew; `poll` has the deck asked)
async function talks(items, more = {}) {
  const o = open('#/k/s-1/chat'), { p } = o, at = p.run('kPage("s-1")');
  o.answers[TALK] = json({ items, sig: 'v0', more: false, ...more.first });
  let n = 0;
  Object.assign(o, { at, go: async to => { p.world.location.hash = to; p.tell('hashchange', {}); await o.quiet(); },
    goes: async items => { p.run('kMergeHistory')(at, { items, sig: `v${++n}` }, false); p.run('kChatPaint(kOf(route.kept))'); await o.quiet(); },
    poll: async items => { o.answers[`${TALK}&have=${at.sig}`] = json({ items, sig: `v${++n}`, more: false, ...more.first }); await p.run('KV.chatAt = 0; kDrawChat(kOf(route.kept), null)'); await o.quiet(); } });
  if (more.before) more.before(o);
  p.state({ kept: [{ ...ROW, ...more.row }, { ...ROW, id: 's-2', title: 'Another', conv: 'c-2', convs: ['c-2'] }], sessions: more.sessions || [] });
  await o.quiet();
  return o;
}
const one = (el, s) => { const l = el.querySelectorAll(s); assert.strictEqual(l.length, 1, `${l.length} of ${s} in ${say(el).slice(0, 200)}`); return l[0]; }; const texts = (el, s) => el.querySelectorAll(s).map(say);

// The places a page has: one in the conversation, which leaves it as much ROOM as AT says, and the panel beside it, the two
// having so much of the window (VIEW). The page as `framed` has it, and what became of its place
function places(o) {
  const { p, page, body } = o, at = { room: 744, view: 1146 }, set = (wide, high = 1000) => () => ({ wide, high });
  const html = way => (way === 'html' ? '<!doctype html><html><head></head><body>a page</body></html>' : '<p>a page</p>'), up = async all => { while (!all().length) await turn(); return all()[0]; };
  p.world.getComputedStyle = () => ({ getPropertyValue: k => (k === '--kc-room' ? `${at.room}px` : '') });
  p.run('x => $("#view").getBoundingClientRect = x')(() => ({ left: 0, top: 0, right: at.view, width: at.view, height: 888 }));
  return { at, set,
    talk: async (plan, way = 'codex', more) => {
      const box = page.make('div'); body.appendChild(box); box.className = 'sh-box'; box.innerHTML = '<div class="sh-b"></div>';
      const done = p.run('shPage')(one(box, '.sh-b'), html(way), { way, title: 'a', ...more }), f = await up(() => box.querySelectorAll('iframe'));
      Object.defineProperty(f, 'clientWidth', { configurable: true, get: () => (box.classList.contains('wide') ? Math.min(1024, Math.max(at.room, 744)) : Math.min(at.room, 744)) });
      const a = framed(o, f, plan); a.pass(); await done;
      return { ...a, f, wide: () => box.classList.contains('wide'), high: () => f.style.height };
    },
    panel: async plan => {
      p.run('shShut()'); p.run('shOpen')(p.run('x => new ShThing(x)')({ raw: html('codex'), name: 'a.html' }));
      const el = one(body, '#shv'), f = await up(() => el.querySelectorAll('iframe'));
      Object.defineProperty(f, 'clientWidth', { get: () => parseInt(el.style.width, 10) - 2 });
      const a = framed(o, f, plan); a.pass(); await o.quiet();
      return { ...a, f, el, width: () => parseInt(el.style.width, 10), says: () => say(one(el, '#shvQ')) };
    } };
}
const SCENES = {
  // A whole conversation: read, its steps opened, everything in it drawn
  async talk() {
    const o = open(`#/k/${t.kept.id}/chat`, { kept: [t.kept, { ...t.kept, id: 's-other', conv: 'other', convs: [t.check === 'codex' ? 'conv-t' : 'none'] }], sessions: [] }), { p, body } = o;
    await o.quiet();
    if (asks.some(([u]) => u.startsWith('/api/transcript'))) return;
    for (const b of o.all('[data-kstep]')) p.run(`kPage(${JSON.stringify(t.kept.id)}).steps.add(${JSON.stringify(b.dataset.kstep)})`);
    p.run('sig.kc = null; render()');
    await o.quiet();
    o.clean();
    if (asks.length) return;
    await CHECK[t.check](o);
  },
  // What is being read stays where it is on the screen, whatever is drawn late above it; a conversation the page put at its
  // end stays at its end; one left and come back to stands where it stood (kept.js, kAim). A frame of the browser (`paint`):
  // the page is told first that it was moved, and then how high it has become
  async stays() {
    const VIEW = 100, at = `#/k/${t.kept.id}/chat`, o = open(at, { kept: [t.kept, { ...t.kept, id: 's-other', conv: 'other', convs: ['none'] }], sessions: [] }), { p, page, body } = o, held = [];
    page.lay('#sess', VIEW, 20, '.sh-wait');
    o.hold = url => (/^\/api\/(shown|step)\b/.test(url) ? new Promise(f => held.push(f)) : null);
    const url = Object.keys(t.answers).find(u => u.startsWith('/api/transcript')), talk = JSON.parse(Buffer.from(t.answers[url].body, 'base64')), news = v => { o.answers[`${url}&have=${talk.sig}`] = { body: Buffer.from(JSON.stringify(v)) }; };
    news({ same: true, sig: talk.sig, more: talk.more });
    const sess = () => one(body, '#sess'), convo = () => one(body, '#convo'), y = el => el.getBoundingClientRect().top - sess().getBoundingClientRect().top, below = () => sess().scrollHeight - sess().scrollTop - VIEW;
    let told = 0, high = 0;
    const paint = () => { if (sess().scrollTop !== told) { told = sess().scrollTop; page.fire('scroll', sess()); } const h = convo().offsetHeight; if (h !== high) { high = h; p.grew(convo()); } };
    const hand = to => { sess().scrollTop = Math.round(to); paint(); };
    // (the next of what waits for its answer gets it; the places drawn with it, those that began in sight above LINE)
    const next = async l => { const all = o.all('#convo x-show:not([data-on])').map(x => [x, y(x)]); held.shift()(); await o.quiet(); return l && all.some(([x, top]) => x.dataset.on && top >= 0 && top < y(l)); };
    // (the lines of words that are in nothing that is still to be drawn, and the first of them that is wholly in sight)
    const lines = () => [...convo().inside()].filter(e => !e.kids.length && e.textContent.trim() && !e.closest('x-show') && !e.closest('details:not([open])') && !e.closest('.kmore')), first = () => lines().find(e => y(e) >= 0 && y(e) + 20 <= VIEW);
    // (all that is folded is opened first, by the person)
    await o.quiet(); paint(); paint();
    for (const b of o.all('[data-kstep]')) p.run(`kPage(${JSON.stringify(t.kept.id)}).steps.add(${JSON.stringify(b.dataset.kstep)})`);
    for (const d of o.all('#convo details')) { d.open = true; page.fire('toggle', d); }
    p.run('sig.kc = null; render()'); await o.quiet(); paint();
    assert(held.length > 5 && below() === 0 && sess().scrollTop > 0, `${held.length} wait, ${below()} below`);
    for (let i = 0; i < 3; i++) { await next(); paint(); assert.strictEqual(below(), 0, `at its end, ${i}`); }
    // by hand to another line each time, the end among them
    const read = part => { const all = lines(), l = all[Math.floor((all.length - 1) * part)]; hand(sess().scrollTop + y(l) - 25); return first(); };
    let kept = 0;
    for (let i = 0; held.length; i++) {
      const l = read([.5, .15, .85, 1, .3, .95, .7, .05][i % 8]), was = y(l), pushed = await next(l);
      paint();
      if (pushed) continue;  // (what begins in sight above it pushes it down, as it should)
      kept++;
      assert.strictEqual(y(l), was, `${i}: ${l.textContent.slice(0, 60)}`);
    }
    assert(kept > 2, `${kept} looked at`);
    // another session and back, with everything yet to be drawn again (a phone's page begins at its end)
    const go = async to => { p.world.location.hash = to; p.tell('hashchange', {}); await o.quiet(); };
    const l = read(.6), nth = lines().indexOf(l), was = y(l), many = lines().length;
    await go('#/k/s-other/chat'); await go(at); told = high = 0;
    assert(held.length > 5 && lines().length === many);
    for (paint(); ; paint()) {
      if (t.phone) assert.strictEqual(below(), 0); else if (below() > 0 || !held.length) assert.strictEqual(y(lines()[nth]), was, `back again, ${held.length} to come: ${l.textContent.slice(0, 60)}`);
      if (!held.length) break;
      await next();
    }
    // (a little above its end when what stands below grew: it was not left at its end. The browser tells of no move then)
    if (!t.phone) {
      const up = [15, 25, 35, 45, 55, 65, 75].find(up => { hand(1e9); hand(sess().scrollTop - up); return first(); }), l = first(), nth = lines().indexOf(l), was = y(l);
      convo().lastElementChild.insertAdjacentHTML('beforeend', '<div><p>one</p><p>two</p><p>three</p><p>four</p></div>'); paint();
      assert.deepStrictEqual([y(l), below()], [was, up + 80]);
      await go('#/k/s-other/chat'); await go(at); told = high = 0;
      for (paint(); held.length; paint()) await next();
      assert.strictEqual(y(lines()[nth]), was, `left above its end: ${l.textContent.slice(0, 60)}`);
    }
    // one message more: who is at the end goes along with it, who reads further up does not
    const reads = async v => { const now = { ...talk, sig: talk.sig + 'x', ...v }; news(now); Object.assign(talk, now); p.run(`KV.chatAt = 0; kDrawChat(kOf(route.kept), null, ${!!t.phone})`); await o.quiet(); };
    const more = async () => {
      const last = talk.items[talk.items.length - 1];
      await reads({ items: [...talk.items, { ...last, who: 'user', n: last.n + 1, text: `Message ${last.n + 1}` }] });
      assert(say(convo()).includes(`Message ${last.n + 1}`));
    };
    const still = async l => { const top = y(l), nth = lines().indexOf(l); await more(); assert.strictEqual(y(lines()[nth]), top); paint(); assert.strictEqual(y(lines()[nth]), top); assert(below() > 0); };
    hand(1e9); await more(); paint(); assert.strictEqual(below(), 0);
    sess().scrollTop -= 45; await still(first());  // (moved up, and written anew before the browser has told of it)
    await still(read(.4));
    // the first of it is not given at once: asked for by a press at its top, it comes in above what stands there
    const all = talk.items, at4 = all[4];
    await reads({ items: all.slice(4), more: true }); hand(0);
    const above = y(lines()[0]), rest = lines().length;
    o.answers[`${url}&before=${at4.seg}:${at4.n}`] = { body: Buffer.from(JSON.stringify({ ...talk, items: all.slice(0, 4), more: false })) };
    await o.press('[data-kearlier]');
    for (paint(); ; paint()) {
      const now = lines();
      assert(now.length > rest, 'nothing came in above');
      assert.strictEqual(y(now[now.length - rest]), above, `earlier words, ${held.length} to come`);
      if (!held.length) break;
      await next();
    }
    asks.length = 0;
  },
  // The conversation goes on, and one goes from it to another: what was asked for before is not written over what is there
  // now, what was not done yet is asked for again, and what is not there any more is not kept
  async turns() {
    // (an answer that comes late, when another conversation is on the page)
    for (const [way, first] of [['chat', '/api/transcript?id=claude%3Aa'], ['sub/abcdef', '/api/transcript?id=claude%3Aa&sub=abcdef']]) {
      const o = open(`#/s/claude%3Aa/${way}`), { p } = o;
      let let_go, asked = 0;
      const late = new Promise(f => (let_go = f));
      o.hold = url => (url === first ? (asked++, late) : null);
      o.answers[first] = json({ items: [line(1, 'assistant', 'an old answer')], more: false });
      o.answers[TALK] = json({ items: [line(1, 'assistant', `the one that is open ${MARK}`)], sig: 'v', more: false }); o.answers[`${TALK}&have=v`] = json({ same: true, sig: 'v', more: false });
      p.state({ kept: [ROW], sessions: [{ id: 'claude:a', name: 'one', title: 'One', kind: 'claude', state: 'idle', cwd: '/a', subs: [{ id: 'abcdef', state: 'idle', type: 'review', task: 'check' }] }] });
      await o.quiet(); assert.strictEqual(asked, 1, way);
      p.world.location.hash = '#/k/s-1/chat'; p.tell('hashchange', {}); await o.quiet();
      const is = () => { has(say(o.one('#convo')), `the one that is open ${MARK}`); assert(!say(o.one('#convo')).includes('an old answer'), way); };
      is(); let_go(); await o.quiet(); is();
      // (and one of the same conversation, left and come back to: the answer to the later question came first)
      const back = open(`#/s/claude%3Aa/${way}`), held = [], says = items => { back.answers[first] = json({ items, more: false }); }, go = async to => { back.p.world.location.hash = to; back.p.tell('hashchange', {}); await back.quiet(); };
      back.hold = url => (url === first ? new Promise(f => held.push(f)) : null);
      back.answers[TALK] = json({ items: [], sig: 'v', more: false }); back.answers[`${TALK}&have=v`] = json({ same: true, sig: 'v', more: false });
      back.p.state({ kept: [ROW], sessions: [{ id: 'claude:a', name: 'one', title: 'One', kind: 'claude', state: 'idle', cwd: '/a', subs: [{ id: 'abcdef', state: 'idle', type: 'review', task: 'check' }] }] });
      await back.quiet(); await go('#/k/s-1/chat'); await go(`#/s/claude%3Aa/${way}`);
      assert.strictEqual(held.length, 2, way);
      const all = [line(1, 'assistant', 'a question'), line(2, 'assistant', 'the latest')];
      says(all); held[1](); await back.quiet();
      has(say(back.one('#convo')), 'a question', 'the latest');
      says(all.slice(0, 1)); held[0](); await back.quiet();
      has(say(back.one('#convo')), 'a question', 'the latest');
      // (and where the answer to the earlier one comes first: what is told late in the same words is seen, too)
      const long = 'The build of the whole of it is under way, as was asked for: ';
      await go('#/k/s-1/chat'); await go(`#/s/claude%3Aa/${way}`); await go('#/k/s-1/chat'); await go(`#/s/claude%3Aa/${way}`);
      assert.strictEqual(held.length, 4, way);
      says([line(1, 'assistant', `${long}running`)]); held[2](); await back.quiet();
      says([line(1, 'assistant', `${long}failed!`)]); held[3](); await back.quiet();
      assert.deepStrictEqual(back.all('#convo .bub').map(say).map(x => x.slice(0, 68)), [`${long}failed!`], way);
      back.p.run('chatTimer = subTimer = null; sig.main = null; render()'); await back.quiet();
      assert.strictEqual(held.length, 5, way);
      says([line(1, 'assistant', `${long}mended!`)]); held[4](); await back.quiet();
      assert.deepStrictEqual(back.all('#convo .bub').map(say).map(x => x.slice(0, 68)), [`${long}mended!`], way);
    }
    // (a step that nothing had come of when it was opened)
    const items = [line(1, 'user', 'Build it'), line(2, 'tool', 'Bash(make)')];
    let steps = 0;
    const doing = await talks(items, { before: o => { o.hold = url => { if (url === STEP(2)) steps++; }; o.answers[STEP(2)] = json({ ok: true, name: 'Bash', given: { command: 'make' }, text: null }); } });
    const fold = doing.one('details.ktools'); fold.open = true; doing.page.fire('toggle', fold);
    await doing.press('[data-kstep]');
    const step = doing.one('#convo x-show[kind="step"]');
    assert.deepStrictEqual([say(one(step, '.hint')), steps], ['还没有结果。', 1]);
    await doing.goes([...items, line(3, 'assistant', 'Still at it')]);
    assert.deepStrictEqual([say(one(step, '.hint')), steps], ['还没有结果。', 2]);
    doing.answers[STEP(2)] = json({ ok: true, name: 'Bash', given: { command: 'make' }, text: `no rule ${MARK}`, bad: true, code: 2 });
    await doing.goes([...items, line(3, 'assistant', 'Still at it'), line(4, 'assistant', 'Look at this')]);
    assert.deepStrictEqual([say(one(step, '.st-out.bad')), say(one(step, '.st-end')), step.isConnected, steps], [`no rule ${MARK}`, '退出码 2', true, 3]);
    await doing.goes([...items, line(3, 'assistant', 'Still at it'), line(4, 'assistant', 'Look at this'), line(5, 'user', 'I see')]);
    assert.strictEqual(steps, 3, 'one that is done is done');
    // (the record read anew: in the place of that step stands another, with the same words)
    doing.answers[STEP(2)] = json({ ok: true, name: 'Bash', given: { command: 'make' }, text: `made ${MARK}`, code: 0 });
    await doing.goes([items[0], line(2, 'tool', 'Bash(make)', { at: 1700000100 }), line(3, 'user', 'I see')]);
    const other = doing.one('#convo x-show[kind="step"]');
    assert.deepStrictEqual([say(one(other, '.st-out')), other.querySelectorAll('.bad').length, steps], [`made ${MARK}`, 0, 4]);
    // (the same with a page that holds what somebody wrote into it: another's page in its place does not begin with that, and
    // the first one, seen again, does)
    for (const [kind, text, name] of [['claude', 'mcp__visualize__show_widget()'], ['codex', '\ue200visualize\ue202{"path":"cost.html"}\ue201']]) {
      const row = (at, more) => [line(1, 'user', 'Show it'), line(2, kind === 'claude' ? 'tool' : 'assistant', text, { at: 1700000000 + at, kind, ...more })], html = '<p>Budget</p>';
      const o = await talks(row(2), { row: { kind }, before: o => { o.answers[STEP(2)] = json({ ok: true, name: 'mcp__visualize__show_widget', given: { title: 'cost', widget_code: html }, text: 'shown' }); o.answers[`${FILE(2, 'cost.html')} bytes=0-4194303`] = { body: Buffer.from(html) }; } });
      const state = () => JSON.parse(/window\.__shown=(\{.*?\});window\.__shown\.plain=/.exec(frames(o, o.one('#convo iframe'), ''))[1]).state;
      const was = [state()];
      o.tells(o.one('#convo iframe'), { shown: 'state', state: JSON.stringify({ widgetState: 'mine' }) });
      for (const at of [7, 2]) { await o.goes(row(at)); was.push(state()); }
      assert.deepStrictEqual(JSON.parse(JSON.stringify(was)), [null, null, { widgetState: 'mine' }], kind);
    }
    // (a picture changed in its place; rows that are no longer among those shown)
    const pic = h => [line(1, 'user', 'a picture', { pics: [{ h, w: 100, ht: 100 }] })], looked = await talks(pic('one'));
    const shown = () => looked.one('#convo .pic img').attrs.src;
    has(shown(), 'h=one'); await looked.goes(pic('two')); has(shown(), 'h=two');
    for (let i = 0; i < 900; i += 100) await looked.goes(Array.from({ length: 200 }, (_, n) => line(i + n, 'user', `Line ${i + n}`)));
    assert(looked.at.html.size < 420, `${looked.at.html.size} kept for ${looked.at.items.length}`);
    // (a page an agent made stands outside of the way to the answer, however it is named; it is held as long as it is shown)
    for (const named of ['\ue200visualize\ue202{"path":"cost.html"}\ue201', ':codex-inline-vis{path="cost.html"}']) {
      const o = await talks([line(1, 'user', 'report'), line(2, 'tool', 'exec_command(build)'), line(3, 'assistant', named), line(4, 'assistant', 'done')].map(x => ({ ...x, kind: 'codex' })), { row: { kind: 'codex' }, before: o => { o.answers[`${FILE(3, 'cost.html')} bytes=0-4194303`] = { body: Buffer.from('<h1>Report</h1>') }; } });
      assert.strictEqual(o.one('#convo iframe').closest('details.kturn'), null, named);
      assert.strictEqual(o.p.run('SHF.all.size'), 1);
      await o.goes([line(9, 'user', 'something else')]);
      assert.deepStrictEqual([o.all('#convo iframe').length, o.p.run('SHF.all.size')], [0, 0]);
    }
    // (a step whose own record is gone keeps the line it had, and can be asked for again)
    const archived = await talks([line(1, 'user', 'a page'), line(2, 'tool', `Artifact(/reports/${MARK}.html)`), line(3, 'assistant', 'there')], { before: o => { o.answers[STEP(2)] = { status: 404, ...json({ ok: false, msg: '没有找到这一步' }) }; } });
    const out = archived.one('#convo .kout');
    assert.strictEqual(say(one(out, '.bub.tool')), `Artifact(/reports/${MARK}.html)`); has(say(one(out, '.sh-bad')), '没有找到这一步');
    archived.answers[STEP(2)] = json({ ok: true, name: 'Artifact', given: { file_path: `/reports/${MARK}.html` }, text: 'published' });
    await archived.press(one(out, '[data-sh="again"]'));
    assert.deepStrictEqual([out.querySelectorAll('.sh-bad').length, out.querySelectorAll('.bub.tool').length, say(one(out, '.sh-card b'))], [0, 0, `${MARK}.html`]);
    archived.clean();
    // (what plays goes on playing when its turn is folded: it is never off the page)
    const film = await talks([line(1, 'user', 'a trailer'), line(2, 'tool', 'Bash(make)')], { row: { live: 'claude:a' }, sessions: [{ id: 'claude:a', name: 'one', title: 'One', kind: 'claude', state: 'working', cwd: '/w' }], before: o => { o.answers[FILE(4, 'film.mp4')] = { body: Buffer.from('film') }; } });
    const lines = [line(1, 'user', 'a trailer'), line(2, 'tool', 'Bash(make)'), line(4, 'assistant', '![film](film.mp4)')];
    await film.goes(lines);
    const video = film.one('#convo video'), El = Object.getPrototypeOf(video), gone = El.remove, was = [];
    let moves = false;  // (a browser that can moves it without taking it off: small_page.js takes it off to put it elsewhere)
    El.remove = function () { if (!moves && this.isConnected && this.contains(video)) was.push(this.className); return gone.call(this); };
    El.moveBefore = function (el, at) { moves = true; El.insertBefore.call(this, el, at); moves = false; };
    film.p.run("S.sessions[0].state = 'idle'"); await film.goes(lines);
    El.remove = gone; delete El.moveBefore;
    assert.deepStrictEqual([film.one('#convo video') === video, video.closest('details.kturn'), was], [true, null, []]);
  },
  // What is drawn while its step is still at work: something that came of it leaves it as it is, and where that is that it
  // failed, it says so. One that is just being drawn while the conversation goes on is looked at once more, and only then
  async waits() {
    const given = { 2: ['mcp__easel__chart', { title: 'Herons', data: [['day', 'n'], ['Mon', 3], ['Tue', 5]] }], 3: ['mcp__visualize__show_widget', { title: 'cost', widget_code: '<p>Budget</p>' }], 4: ['Artifact', { file_path: '/w/report.html' }] };
    const items = [line(1, 'user', 'Show me'), ...Object.entries(given).map(([n, [name]]) => line(+n, 'tool', `${name}(/w/report.html)`))], and = n => [...items, ...Array.from({ length: n }, (_, i) => line(5 + i, 'assistant', `And ${i}`))];
    const asked = {}, came = (o, x) => { for (const [n, [name, given_]] of Object.entries(given)) o.answers[STEP(n)] = json({ ok: true, name, given: given_, ...x }); }, count = o => { o.hold = url => { asked[url] = (asked[url] || 0) + 1; }; }, times = () => [2, 3, 4].map(n => asked[STEP(n)] || 0);
    const drawn = o => [one(o.one('#convo'), '.shc-in'), one(o.one('#convo'), 'iframe'), one(o.one('#convo'), '.sh-card')];
    const start = async x => { for (const k of Object.keys(asked)) delete asked[k]; const o = await talks(items, { before: o => { came(o, x); count(o); } }); return o; };
    let o = await start({ text: null });
    const was = drawn(o);
    assert.deepStrictEqual(times(), [1, 1, 1]);
    await o.goes(and(1)); assert.deepStrictEqual(times(), [2, 2, 2], 'nothing had come of them');
    came(o, { text: 'shown' }); await o.goes(and(2)); await o.goes(and(3));
    assert.deepStrictEqual([times(), drawn(o).slice(0, 2).map((x, i) => x === was[i])], [[3, 3, 3], [true, true]]);
    o = await start({ text: null }); drawn(o);
    came(o, { text: `Error: not drawn ${MARK}`, bad: true }); await o.goes(and(1));
    assert.deepStrictEqual([o.all('#convo .st-out.bad').map(say), o.all('#convo .shc-in, #convo iframe, #convo .sh-card').length], [[2, 3, 4].map(() => `Error: not drawn ${MARK}`), 0]);
    o.clean();
    // (the conversation goes on twice while each is being read: one look at a time, and one more when it is there)
    for (const x of [{ text: null }, { text: 'shown' }]) {
      const held = [];
      for (const k of Object.keys(asked)) delete asked[k];
      o = await talks(items, { before: o => { came(o, x); o.hold = url => { asked[url] = (asked[url] || 0) + 1; return url.startsWith('/api/step') ? new Promise(f => held.push(f)) : null; }; } });
      await o.goes(and(1)); await o.goes(and(2));
      assert.deepStrictEqual([times(), o.all('#convo iframe').length], [[1, 1, 1], 0]);
      for (const f of held.splice(0)) f();
      await o.quiet();
      drawn(o); assert.deepStrictEqual(times(), x.text ? [1, 1, 1] : [2, 2, 2]);
      came(o, { text: 'done', bad: true });
      for (const f of held.splice(0)) f();
      await o.quiet();
      assert.strictEqual(o.all('#convo .st-out.bad').length, x.text ? 0 : 3);
    }
    // (the last there is may come without a word more of the conversation, which is then as it was: it is looked for by itself,
    // after some seconds, then after twice as long each time; not while nobody looks, and not once it is there)
    o = await start({ text: null }); drawn(o);
    assert.deepStrictEqual([await o.later(), times()], [[4000, 4000, 4000], [2, 2, 2]]);
    assert.deepStrictEqual([await o.later(), times()], [[8000, 8000, 8000], [3, 3, 3]]);
    o.p.document.hidden = true;
    assert.deepStrictEqual([await o.later(), await o.later(), times()], [[16000, 16000, 16000], [16000, 16000, 16000], [3, 3, 3]]);
    o.p.document.hidden = false;
    came(o, { text: `Error: not drawn ${MARK}`, bad: true });
    assert.deepStrictEqual([await o.later(), o.all('#convo .st-out.bad').map(say), o.all('#convo .shc-in, #convo iframe, #convo .sh-card').length], [[16000, 16000, 16000], [2, 3, 4].map(() => `Error: not drawn ${MARK}`), 0]);
    assert.deepStrictEqual([await o.later(), times()], [[], [4, 4, 4]], 'what is there is there');
    // (one of them open beside the conversation says so there too; another that is open does not change)
    for (const [i, name] of [[0, '.shc-in'], [1, 'iframe']]) {
      o = await start({ text: null });
      await o.press(o.all('#convo [data-sh="open"]')[i]);
      assert.strictEqual(o.all(`#shv ${name}`).length, 1);
      const [step, given_] = given[3 - i]; o.answers[STEP(3 - i)] = json({ ok: true, name: step, given: given_, text: 'Error: another', bad: true }); await o.later();
      assert.deepStrictEqual([o.all(`#shv ${name}`).length, o.all('#shv .st-out').length], [1, 0]);
      came(o, { text: `Error: not drawn ${MARK}`, bad: true }); await o.later();
      assert.deepStrictEqual([o.all(`#shv ${name}`).length, say(o.one('#shv .st-out.bad'))], [0, `Error: not drawn ${MARK}`]);
      o.clean();
    }
    // (the service was away when it was looked at again: what is drawn stays as it is, for nothing else is known of it. Once it
    // answers it is asked, once, whatever is said meanwhile)
    let away = false, wait = false;
    const held = [], back = () => { o.p.run('lastOk = SHOW.lost + 1; shBack()'); return o.quiet(); }, two = n => [...items.slice(0, 3), ...and(n).slice(items.length)], stands = () => [o.all('#convo iframe')[0] === page, o.all('#convo .shc-in').length, o.all('#convo .sh-bad').length];
    for (const k of Object.keys(asked)) delete asked[k];
    o = await talks(two(0), { before: o => { came(o, { text: null }); o.hold = url => { if (!url.startsWith('/api/step')) return null; asked[url] = (asked[url] || 0) + 1; if (away) throw new TypeError('Failed to fetch'); return wait ? new Promise(f => held.push(f)) : null; }; } });
    const page = o.one('#convo iframe');
    away = true; await o.goes(two(1)); assert.deepStrictEqual([stands(), times()], [[true, 1, 0], [2, 2, 0]]);
    await o.goes(two(2)); assert.deepStrictEqual([await o.later(4000), times()], [[4000, 4000], [2, 2, 0]], 'nobody is asked who is away');
    away = false; wait = true; await back(); await o.goes(two(3)); await o.later(4000);
    assert.deepStrictEqual([held.length, times()], [2, [3, 3, 0]], 'one look at a time');
    wait = false; for (const f of held.splice(0)) f();
    await o.quiet(); assert.deepStrictEqual([stands(), times()], [[true, 1, 0], [4, 4, 0]]);
    // (it is there and does not give these: that is said after the sixth time, and from then on it is the person's to ask)
    away = true;
    for (let i = 4; i < 9; i++) { await o.goes(two(i)); assert.deepStrictEqual([stands(), times()], [[true, 1, 0], [i + 1, i + 1, 0]]); await back(); }
    assert.deepStrictEqual([stands(), times()], [[true, 1, 2], [10, 10, 0]]); has(say(o.all('#convo .sh-bad')[1]), '没连上服务');
    for (let i = 9; i < 12; i++) { await o.goes(two(i)); await back(); await o.later(); }
    assert.deepStrictEqual(times(), [10, 10, 0]);
    away = false; await o.press(o.all('#convo .sh-bad [data-sh="again"]')[1]);
    assert.deepStrictEqual([times(), stands()], [[10, 11, 0], [false, 1, 1]]);
    // (asked for anew by hand it is drawn anew, whether something came of it or not)
    for (const x of [{ text: null }, { text: 'shown' }]) {
      const was = o.one('#convo iframe'); came(o, x);
      await o.press(o.one('#convo [data-sh="again"][title]'));
      assert(o.one('#convo iframe') !== was, JSON.stringify(x));
    }
  },
  // Where one stands in it: a little way up is up, and a conversation that was left holds nothing of its page
  async stands() {
    const all = Array.from({ length: 200 }, (_, i) => line(i + 1, 'user', `Line ${i + 1}`)), o = await talks(all, { before: o => o.page.lay('#sess', 100, 20, '.sh-wait'), first: { more: true } }), { page } = o, sess = () => o.one('#sess');
    const hand = y => { sess().scrollTop = y; page.fire('scroll', sess()); }, y = el => el.getBoundingClientRect().top - sess().getBoundingClientRect().top, first = () => o.all('#convo .bub').find(e => y(e) + e.offsetHeight > 1), below = () => sess().scrollHeight - sess().scrollTop - 100;
    const grown = () => { page.fire('scroll', sess()); o.p.grew(o.one('#convo')); };
    grown(); assert.strictEqual(below(), 0, 'it begins at its end');
    // (a page in it that was drawn smaller for want of room is told that there is more)
    const got = [], css = o.p.world.getComputedStyle, small = { need: 1000, o: {}, el: { clientWidth: 700, closest: () => ({ classList: { contains: () => false, add: k => got.push(k) } }) } };
    o.p.world.getComputedStyle = () => ({ getPropertyValue: () => '1000px' }); o.run('x => SHF.all.add(x)')(small); sess().clientWidth = 1100; o.p.grew(o.one('#convo')); await o.quiet();
    assert.strictEqual(got[0], 'wide'); o.run('x => SHF.all.delete(x)')(small); o.p.world.getComputedStyle = css;
    await o.poll([...all.slice(1), line(201, 'user', 'Line 201')]); grown(); assert.strictEqual(below(), 0, 'and goes with it');
    // (moved up by hand, the browser having told of it, before more is said: 40 px is less than the 80 that would be its end)
    hand(sess().scrollTop - 40);
    const el = first(), at = y(el), words = say(el);
    await o.poll([...all.slice(2), line(201, 'user', 'Line 201'), line(202, 'user', 'Line 202')]); grown();
    assert.deepStrictEqual([say(first()), y(first())], [words, at]); assert(below() > 40, `${below()} below`);
    hand(1e9); await o.poll([...all.slice(3), ...[201, 202, 203].map(n => line(n, 'user', `Line ${n}`))]); grown();
    assert.strictEqual(below(), 0, 'at its end again, it goes with it again');
    // (left further up, for another: where it stood is kept, and none of what stood there)
    hand(560); const left = say(first()), there = y(first());
    o.answers['/api/transcript?kept=s-2&page=1'] = json({ items: [line(1, 'user', 'Another')], sig: 'a', more: false });
    await o.go('#/k/s-2/chat');
    const held = eye => (eye && eye.way ? eye.way.filter(x => x.el).length : 0);
    assert.deepStrictEqual([held(o.at.eye), held(o.at.aim), !!o.at.eye], [0, 0, true]);
    o.answers[`${TALK}&have=${o.at.sig}`] = json({ same: true, sig: o.at.sig, more: true });
    await o.go('#/k/s-1/chat'); grown();
    assert.deepStrictEqual([say(first()), y(first())], [left, there]);
  },
  // The table of kinds: every row is whole, a name belongs to one row alone, and each thing comes to its kind
  async kinds() {
    const o = open('#/'), { p, page, body } = o, rows = p.run('SHOW.rows'), row = (by, name) => { const r = p.run('shRow')(by, name); return r ? r.id : null; }, ext = p.run('shExt');
    assert.strictEqual(new Set(rows.map(r => r.id)).size, rows.length);
    for (const r of rows) {
      assert(r.id && r.name.length === 2 && r.name.every(Boolean) && (typeof r.draw === 'function'), r.id);
      for (const by of ['fence', 'mark', 'dir', 'tool', 'ext']) for (const n of r[by] || []) if (typeof n === 'string') assert.strictEqual(row(by, n), r.id, `${by} ${n}`);
    }
    for (const [id, ...names] of [
      ['code', 'a.rs', 'dir.d/b.PY', 'Makefile', '.gitignore', 'c.json', 'd.yaml', 'e.log'], ['diff', 'a.diff', 'b.patch'], ['table', 'a.csv', 'b.TSV'], ['pdf', 'a.pdf'], ['book', 'a.xlsx', 'b.xls'], ['word', 'a.docx'], ['slides', 'a.pptx'], ['notebook', 'a.ipynb'], ['pack', 'a.zip', 'b.tar.gz', 'c.tgz', 'd.tar'],
      ['image', 'a.PNG', 'b.jpeg', 'c.webp', 'd.gif'], ['svg', 'a.svg'], ['film', 'a.mp4', 'b.mov'], ['sound', 'a.mp3', 'b.wav'], ['page', 'a.html', 'b.htm'], ['doc', 'README.md'], ['mermaid', 'a.mmd'], [null, 'a.unheard', 'b.bin'],
    ]) for (const n of names) assert.strictEqual(row('ext', ext(n)), id, n);
    for (const [id, ...names] of [['widget', 'mcp__visualize__show_widget', 'mcp__elsewhere__show_widget', 'show_widget'], ['chart', 'mcp__easel__chart', 'mcp__my-easel-plugin__chart'], ['artifact', 'Artifact'], [null, 'Bash', 'my_show_widget_no', 'mcp__notes__chart']]) for (const n of names) assert.strictEqual(row('tool', n), id, n);
    // words as an agent writes them, to the kind of what stands in them, and the address it is read from
    const el = page.make('div'), of = p.run('shOf'), md = p.run('md');
    body.appendChild(el);
    el.dataset.from = 'said:s-1:1:4';
    for (const [words, id, url] of [
      ['```js\nlet a\n```', 'code'], ['```\nplain\n```', 'code'], ['```unheard\nx\n```', 'code'], ['```csv\na,b\n1,2\n```', 'table'], ['```patch\n-a\n```', 'diff'], ['```mermaid\ngraph TD\n```', 'mermaid'], ['```svg\n<svg></svg>\n```', 'svg'], ['```math\nx\n```', 'math'], ['$$\nx^2\n$$', 'math'],
      ['![p](a/b.png)', 'image', '/api/shown?kept=s-1&seg=1&n=4&path=a%2Fb.png'], ['![p](</w/my clip.mp4>)', 'film', '/api/shown?kept=s-1&seg=1&n=4&path=%2Fw%2Fmy%20clip.mp4'], ['![p](v.wav)', 'sound'], ['![p](d.svg)', 'svg'], ['![p](t.xlsx)', 'book'], ['![p](x.unheard)', 'file'], ['![p](https://far.example/a.png)', 'far', ''],
      ['\ue200visualize\ue202{"path":"/w/a.html"}\ue201', 'visualize'], ['Said \ue200cite\ue202turn0search1\ue201.', 'cite'], ['::git-push{cwd="/w"}', 'gitdid'], [':codex-followup[Go]{prompt="x"}', 'offer'],
    ]) {
      el.innerHTML = md(words);
      const all = el.querySelectorAll('x-show');
      assert.strictEqual(all.length, 1, words);
      const [r, it] = of(all[0]);
      assert.deepStrictEqual([r && r.id, url === undefined ? undefined : it.url()], [id, url], words);
    }
    el.innerHTML = md('::unheard-of{a="b"}');
    assert.deepStrictEqual([el.querySelectorAll('x-show').length, say(el)], [0, '::unheard-of{a="b"}'], 'a directive nobody knows stays words');
    // a kind that a plugin brings: at once for what comes after, and for what stood there and waited
    el.innerHTML = md('\ue200tune\ue202la la\ue201');
    await o.quiet();
    const place = one(el, 'x-show');
    assert.deepStrictEqual([place.shRow, say(place)], [null, 'tune la la'], 'its source, as long as there is no kind for it');
    p.run(`shKind({ id: 'tune', name: ['曲谱', 'Tune'], mark: ['tune'], fence: ['abc'], draw(el, it) { el.textContent = 'played: ' + it.raw; } })`);
    await o.quiet();
    assert.deepStrictEqual([place.dataset.on, say(place)], ['tune', 'played: tune la la']);
    el.innerHTML = md('```abc\nC D E\n```');
    await o.quiet();
    assert.strictEqual(say(el), 'played: C D E');
  },
  // What cannot be drawn says why, under its source, and is drawn once it can be; of two drawings the later stands
  async fails() {
    const o = open('#/'), { p, page, body } = o, w = p.world, el = page.make('div'), draw = p.run('shDraw');
    Object.assign(w, { HOSTILE: MARK, steps: [], well: false });
    p.run(`shKind({ id: 'once', name: ['甲', 'A'], fence: ['once'], draw(el) { if (!well) throw new Error('no ' + HOSTILE); el.textContent = 'here it is'; } });
      shKind({ id: 'late', name: ['乙', 'B'], fence: ['late'], async draw(el) { el.textContent = 'half of it'; await 0; if (!well) throw new Error('not now'); } });
      shKind({ id: 'slow', name: ['丙', 'C'], fence: ['slow'], draw(el) { const n = steps.length + 1; return new Promise(ok => steps.push(() => { el.textContent = 'turn ' + n; ok(); })); } })`);
    body.appendChild(el);
    el.innerHTML = p.run('md')('```once\nfirst source\n```\n\n```late\nsecond source\n```\n\n```slow\nthird source\n```');
    await o.quiet();
    const [once, late, slow] = el.querySelectorAll('x-show');
    assert.deepStrictEqual([once, late].map(x => [say(x), x.dataset.on, x.querySelectorAll('.sh-bad').length]), [[`first source甲没有显示出来：no ${MARK} 再试一次`, undefined, 1], ['second source乙没有显示出来：not now 再试一次', undefined, 1]]);
    draw(late); await o.quiet();
    assert.strictEqual(late.querySelectorAll('.sh-bad').length, 1, 'said once, however often it is tried');
    w.well = true;
    for (const x of [once, late]) await o.press(one(x, '[data-sh="again"]'));
    assert.deepStrictEqual([[say(once), once.dataset.on], [say(late), late.dataset.on]], [['here it is', 'once'], ['half of it', 'late']]);
    assert.strictEqual(say(slow), 'third source', 'its source, until it is there');
    draw(slow); await o.quiet();
    assert.strictEqual(w.steps.length, 2);
    w.steps[1](); await o.quiet(); w.steps[0](); await o.quiet();
    assert.deepStrictEqual([say(slow), slow.querySelectorAll('.sh').length], ['turn 2', 1]);
    // (what failed because the service was not there is asked for again once it answers; not for ever)
    Object.assign(w, { here: false, asked: 0 });
    p.run(`shKind({ id: 'away', name: ['丁', 'D'], fence: ['away'], draw(el) { asked++; if (!here) throw Object.assign(new Error('no way'), { status: 0 }); el.textContent = 'it came'; } })`);
    const begin = async () => { w.asked = 0; el.innerHTML = p.run('md')('```away\nfourth source\n```'); await o.quiet(); return one(el, 'x-show'); }, back = async more => { p.run(`lastOk = SHOW.lost + ${more}; shBack()`); await o.quiet(); };
    let away = await begin();
    assert.deepStrictEqual([say(away), w.asked], ['fourth source丁没有显示出来：no way 再试一次', 1]);
    await back(-1); assert.strictEqual(w.asked, 1, 'nothing was heard of it since');
    await back(1); assert.strictEqual(w.asked, 2);
    w.here = true; await back(1);
    assert.deepStrictEqual([say(away), w.asked, p.run('SHOW.lost')], ['it came', 3, 0]);
    w.here = false; away = await begin();
    for (let i = 0; i < 12; i++) await back(1);
    assert.deepStrictEqual([w.asked, away.querySelectorAll('[data-sh="again"]').length], [6, 1], 'then it is the person\'s to ask');
    o.clean();
  },
  // What came of a step, as it was told: that it failed, what a program made of what it ran, the person's own words
  async steps() {
    const o = open('#/'), { p, page, body } = o, draw = s => { const el = page.make('div'); el.innerHTML = p.run('shStepHtml')(s); body.appendChild(el); o.clean(); return el; };
    // (a command by its code, told apart from its words: in red where it failed; a search that found nothing did not)
    let el = draw({ name: 'exec_command', given: { cmd: 'false' }, text: 'Exit code 1\n', code: 1, bad: true, headed: true });
    assert.deepStrictEqual([say(one(el, '.st-end .bad')), el.querySelectorAll('.st-out').length], ['退出码 1', 0]);
    // (a log that begins with such a line is what the command said, and not how it ended)
    el = draw({ name: 'Bash', given: { command: 'cat build.log' }, text: 'Exit code 1\nlast night', code: 0 });
    assert.deepStrictEqual([one(el, '.st-out').textContent, el.querySelectorAll('.st-end').length], ['Exit code 1\nlast night', 0]);
    el = draw({ name: 'Bash', given: { command: 'rg heron' }, text: '', code: 1, bad: false });
    assert.deepStrictEqual([say(one(el, '.st-end')), el.querySelectorAll('.bad').length], ['退出码 1', 0]);
    // (a plan that was not taken is no plan)
    for (const [name, given] of [['TodoWrite', { todos: [{ content: `release ${MARK}`, status: 'completed' }] }], ['update_plan', { plan: [{ step: `release ${MARK}`, status: 'completed' }] }]]) {
      el = draw({ name, given, text: 'Request failed', bad: true });
      assert.deepStrictEqual([say(one(el, '.st-asked .st-plan')), say(one(el, '.st-out.bad')), say(one(el, '.st-end'))], [`release ${MARK}`, 'Request failed', '失败'], name);
    }
    // (more than one picked, and words of one's own beside them, also with a comma in what was offered)
    const ask = a => { const x = draw({ name: 'AskUserQuestion', given: { questions: [{ question: 'Which?', options: [{ label: 'a' }, { label: 'b, c' }, { label: 'd' }] }] }, more: { answers: { 'Which?': a } }, text: 'answered' }); return [texts(x, 'li.on'), texts(x, '.st-ask p')]; };
    assert.deepStrictEqual([ask(`a, my own ${MARK}`), ask('b, c, a'), ask('something else'), ask(['d', 'mine'])], [[['a'], [`my own ${MARK}`]], [['a', 'b, c'], []], [[], ['something else']], [['d'], ['mine']]]);
    // (what was offered may begin as another does: the one that was picked is the one; and where only one can be, no part of
    // the person's own words is another)
    const sure = (a, more) => { const x = draw({ name: 'AskUserQuestion', given: { questions: [{ question: 'Now?', options: ['Yes', 'Yes, after tests', 'No'].map(label => ({ label })), ...more }] }, more: { answers: { 'Now?': a } }, text: 'answered' }); return [texts(x, 'li.on'), texts(x, '.st-ask p')]; };
    assert.deepStrictEqual([sure('Yes, after tests'), sure('Yes, after tests, No', { multiSelect: true }), sure('Yes, tomorrow', { multiSelect: false }), sure('Yes', { multiSelect: false })], [[['Yes, after tests'], []], [['Yes, after tests', 'No'], []], [[], ['Yes, tomorrow']], [['Yes'], []]]);
    // (Codex's program: what it gave back where that is not just what its commands said)
    const ran = (text, out = 'the total is 2') => draw({ name: 'exec', given: 'const n = await read(); text(n + 4)', text, more: { items: [{ type: 'CommandExecution', command: ['cat', 'n.txt'], aggregated_output: out, exit_code: 0 }] } });
    assert.strictEqual(say(one(ran(`6 ${MARK}`), '.st-gave')), `程序返回的6 ${MARK}`);
    for (const text of ['the total is 2', 'Script completed\nWall time 0.1 seconds\nOutput:\nthe total is 2\n', JSON.stringify({ chunk_id: 'x', output: 'the total is 2\n' }), '']) assert.strictEqual(ran(text).querySelectorAll('.st-gave').length, 0, text);
    // (a count stands in a year by chance: it is what the program made; and a long piece of what a command said was seen)
    const words = Array.from({ length: 40 }, (_, i) => `${i} herons in 2026`).join('\n');
    assert.deepStrictEqual([say(one(ran('2', words), '.st-gave')), ran(words.slice(100, 300), words).querySelectorAll('.st-gave').length, ran(`${words.slice(0, 200)}…90 tokens truncated…${words.slice(-60)}`, words).querySelectorAll('.st-gave').length], ['程序返回的2', 0, 0]);
    // (a command it waited for: how that ended, where no other line says so; or that it goes on)
    const waited = (j, code = 0) => { const x = draw({ name: 'exec', given: 'text(await wait(7))', text: `Script completed\nWall time 0.1 seconds\nOutput:\n${JSON.stringify({ chunk_id: 'x', wall_time_seconds: 1, ...j })}`, more: { items: [{ type: 'CommandExecution', command: ['make'], aggregated_output: 'at work', exit_code: code }] } }); return x.querySelectorAll('.st-gave').map(e => [say(e), e.querySelectorAll('.bad').length]); };
    assert.deepStrictEqual([waited({ output: '', exit_code: 3 }), waited({ output: `it broke ${MARK}`, exit_code: 3 }), waited({ output: 'at work', exit_code: 3 }, 3), waited({ output: 'at work', exit_code: 0 }), waited({ output: '', session_id: 7 })], [[['程序返回的退出码 3', 1]], [[`程序返回的it broke ${MARK}`, 0], ['退出码 3', 1]], [], [], [['程序返回的命令还在跑', 0]]]);
    // (one that was begun before it, and ended as a command of its own did, by chance: it is said all the same)
    el = draw({ name: 'exec', given: "await tools.exec_command({cmd: 'grep heron a'}); text(await tools.write_stdin({session_id: 7, chars: ''}))", text: `Script completed\nWall time 0.1 seconds\nOutput:\n${JSON.stringify({ chunk_id: 'b', wall_time_seconds: 1, exit_code: 1, output: '' })}`, more: { items: [{ type: 'CommandExecution', command: ['grep', 'heron', 'a'], aggregated_output: '', exit_code: 1 }] } });
    assert.deepStrictEqual([say(one(el, '.st-gave')), one(el, '.st-gave').querySelectorAll('.bad').length], ['程序返回的退出码 1', 1]);
    // (its own account in the same words, but with more in it, is shown whole; so is one whose code or name is none of a command's)
    has(say(one(ran(JSON.stringify({ output: 'the total is 2', exit_code: 0, herons: 9 })), '.st-gave')), '"herons"');
    for (const j of [{ exit_code: '0', output: 'the total is 2' }, { session_id: '2026-Q1', output: 'the total is 2' }]) { el = one(ran(JSON.stringify(j)), '.st-gave'); assert.deepStrictEqual([JSON.parse(el.querySelector('pre').textContent), el.querySelectorAll('.bad').length, /退出码|还在跑/.test(say(el))], [j, 0, false]); }
    // (a line that goes on and on, with nothing in it that is written over: read once)
    const long = JSON.stringify(Array.from({ length: 9000 }, (_, i) => ({ id: i, name: 'file' + i }))), began = Date.now();
    has(draw({ name: 'Bash', given: { command: 'cat index.json' }, text: long }).textContent, '"file8999"');
    assert(Date.now() - began < 2500, `${long.length} characters took ${Date.now() - began} ms`);
    assert.strictEqual(one(draw({ name: 'Bash', given: { command: 'make' }, text: '1%\r50%\r100%\r\nready' }), '.st-out').textContent, '100%\nready');
    // (a picture an agent drew, and a chart, that nobody was shown: what it was given, and why)
    el = page.make('div'); body.appendChild(el);
    el.dataset.from = 'said:s-1:1:4'; o.answers[STEP(4)] = json({ ok: true, name: 'show_widget', bad: true, given: { title: 'cost', widget_code: '<p>estimate</p>' }, text: `Error: not drawn ${MARK}` });
    el.innerHTML = '<x-show kind="step" data-name="show_widget"></x-show>'; await o.quiet();
    has(say(el), `Error: not drawn ${MARK}`, '失败'); assert.strictEqual(el.querySelectorAll('iframe').length, 0);
    el.dataset.from = 'said:s-1:1:5'; o.answers[STEP(5)] = json({ ok: true, name: 'mcp__easel__chart', bad: true, given: { title: 'Attempts', data: [['case', 'count'], ['First', 3], ['Last', 4]] }, text: `Error: no such data ${MARK}` });
    el.innerHTML = '<x-show kind="step" data-name="mcp__easel__chart"></x-show>'; await o.quiet();
    has(say(el), `Error: no such data ${MARK}`, '失败'); assert.strictEqual(el.querySelectorAll('.shc-in').length, 0);
    o.clean();
  },
  // A file asked for in parts, as much of it as is wanted; and words in the ways they are written here
  async things() {
    const o = open('#/'), { p } = o, thing = x => p.run('x => new ShThing(x)')({ from: 'said:s-1:2:7', ...x }), at = '/api/shown?kept=s-1&seg=2&n=7&path=', all = Buffer.from('0123456789abcdefghijklmno');
    const give = (path, range, status, headers, body) => { o.answers[`${at}${path} bytes=${range}`] = { status, headers, body: Buffer.from(body).toString('base64') }; }, some = (path, most, a, b) => give(path, `${a}-${most - 1}`, 206, { 'Content-Range': `bytes ${a}-${b}/${all.length}` }, all.subarray(a, b + 1));
    some('a%20b%25.bin', 100, 0, 9); some('a%20b%25.bin', 100, 10, 19); some('a%20b%25.bin', 100, 20, 24); some('a%20b%25.bin', 5, 0, 4);
    let it = thing({ path: 'a b%.bin' });
    let r = await it.part(5);
    assert.deepStrictEqual([Buffer.from(r.bytes).toString(), r.size, r.cut], ['01234', 25, true]);
    r = await it.part(100);
    assert.deepStrictEqual([Buffer.from(r.bytes).toString(), r.size, r.cut, it.size], [all.toString(), 25, false, 25]);
    o.answers = {};
    assert.deepStrictEqual([Buffer.from((await it.part(100)).bytes).toString(), (await it.part(3)).cut], [all.toString(), true], 'what is had whole is not asked for again');
    give('none.txt', '0-99', 416, {}, ''); give('gone.txt', '0-99', 404, { 'Content-Type': 'application/json' }, JSON.stringify({ ok: false, why: 'gone', msg: `not there ${MARK}` })); give('odd.txt', '0-99', 502, {}, '<html>'); give('whole.txt', '0-99', 200, {}, 'all of it'); give('large.txt', '0-99', 206, { 'Content-Range': 'bytes 0-99/300000000' }, 'x'.repeat(100));
    assert.deepStrictEqual([(await thing({ path: 'none.txt' }).part(100)).size, Buffer.from((await thing({ path: 'whole.txt' }).part(100)).bytes).toString()], [0, 'all of it']);
    await assert.rejects(() => thing({ path: 'gone.txt' }).part(100), e => e.why === 'gone' && e.status === 404 && e.message === `not there ${MARK}`);
    await assert.rejects(() => thing({ path: 'odd.txt' }).part(100), e => e.status === 502 && e.message === '读不到这个文件');
    await assert.rejects(() => thing({ path: 'large.txt' }).bytes(100), /太大/);
    await assert.rejects(() => thing({ from: '', path: 'x' }).part(9), /不知道它在哪/);
    assert.deepStrictEqual([thing({ path: 'x', beside: '/w/p.html', ok: true }).url(), thing({ path: '/w/a%20b.txt' }).name, thing({ raw: 'as it is' }).there, thing({ from: 'unheard:1', path: 'x' }).there], [`${at}x&ok=1&beside=%2Fw%2Fp.html`, 'a b.txt', true, false]);
    // (a file that is written anew while its parts are read is read anew, whole: two halves of two files are none. One that
    // changes each time is said to; and one that breaks off in the middle was not reached, and may be there the next time)
    const of = (tag, a, z, all) => new Response(Buffer.from(all.slice(a, z)), { status: 206, headers: { ETag: `"${tag}"`, 'Content-Range': `bytes ${a}-${z - 1}/${all.length}` } }), first = async (url, x) => +/bytes=(\d+)-/.exec(x.headers.Range)[1];
    let asked = 0;
    o.p.world.fetch = async (url, x) => { asked++; const at = await first(url, x), v = asked === 1 ? 'one' : 'two'; return of(v, at, at + 4, (v === 'one' ? 'x1,x1,' : 'x2,x2,')); };
    assert.deepStrictEqual([Buffer.from((await thing({ path: 'sales.csv' }).part(100)).bytes).toString(), asked], ['x2,x2,', 4]);
    o.p.world.fetch = async (url, x) => { asked++; const at = await first(url, x); return of(`v${asked}`, at, at + 4, 'x1,x1,'); };
    asked = 0;
    await assert.rejects(() => thing({ path: 'sales.csv' }).part(100), e => e.status === 0 && /正在改写/.test(e.message));
    assert.strictEqual(asked, 8);
    o.p.world.fetch = async () => new Response(new ReadableStream({ start(c) { c.enqueue(new Uint8Array([49])); }, pull(c) { c.error(new Error('gone')); } }), { status: 200 });
    await assert.rejects(() => thing({ path: 'sales.csv' }).part(100), e => e.status === 0 && e.message === '没连上服务');
    // (an address of bytes of one's own is given back once what shows them has been off the page for a while, and not before)
    const el = o.page.make('div'), given = [], back = p.run('shBlobs'), ago = n => { for (const b of p.run('SHB')) if (b[2]) b[2] -= n; };
    o.body.appendChild(el); p.world.URL.createObjectURL = () => 'blob:a'; p.world.URL.revokeObjectURL = u => given.push(u);
    p.run('shBlob')(el, new Uint8Array(4), 'image/png');
    back(); ago(90000); back(); assert.deepStrictEqual([given.length, p.run('SHB.length')], [0, 1]);
    el.remove(); back(); assert.strictEqual(given.length, 0); ago(90000); back();
    assert.deepStrictEqual([given, p.run('SHB.length')], [['blob:a'], 0]);
    const text = p.run('shText'), b = (...x) => new Uint8Array(x);
    assert.deepStrictEqual([text(new Uint8Array(Buffer.from('鹤 a'))), text(b(0xff, 0xfe, 0x64, 0x9e, 0x20, 0)), text(b(0xfe, 0xff, 0x9e, 0x64)), text(b(0xba, 0xd7)), text(new Uint8Array(Buffer.from('鹤')).subarray(0, 2)), text(b(0xef, 0xbb, 0xbf, 0x61))], ['鹤 a', '鹤 ', '鹤', '鹤', '', 'a']);
    assert.deepStrictEqual([b(97, 10, 9), b(97, 0, 98), b(0xff, 0xfe, 97, 0), b(1, 2)].map(p.run('shIsWords')), [true, false, true, false]);
  },
  // The panel: a file opened from one that is open, back again, its source, and shut with the keyboard where it was
  async panel() {
    const o = open('#/'), { p, page, body } = o, el = page.make('div'), at = '/api/shown?kept=s-1&seg=2&n=7&path=', give = (path, text) => { o.answers[`${at}${path} bytes=0-${(/\.(?:md|html)/.test(path) ? 4 : 2) * 1048576 - 1}`] = { body: Buffer.from(text).toString('base64') }; };
    body.appendChild(el);
    el.dataset.from = 'said:s-1:2:7';
    el.innerHTML = p.run('md')('[the notes](docs/notes.md) and [words](docs/plain.txt:3)');
    give('docs%2Fnotes.md', `---\nkey: 1\n---\n# Notes ${MARK}\n\n[next](more/next.md) ![p](pic.png) [up](../top.md)`);
    give('docs%2Fmore%2Fnext.md&beside=docs%2Fnotes.md', 'the next one'); give('docs%2Fplain.txt', `one\ntwo\nthree ${MARK}\nfour`);
    o.answers[`${at}docs%2Fpic.png&beside=docs%2Fnotes.md`] = { body: '' };
    const panel = () => one(body, '#shv'), title = () => say(one(panel(), '.shv-n b')), link = el.querySelectorAll('a.mf')[0];
    link.focus();
    await o.press(link);
    assert.deepStrictEqual([title(), say(one(panel(), '.md .h1')), panel().querySelectorAll('[data-shv="back"]').length, page.active.id], ['notes.md', `Notes ${MARK}`, 0, 'shvB']);
    assert.strictEqual(one(panel(), 'img').src, `${at}docs%2Fpic.png&beside=docs%2Fnotes.md`, 'a picture within a file, by leave of that file');
    await o.press(one(panel(), '[data-shv="words"]'));
    has(one(panel(), '#shvB pre').textContent, 'key: 1', `# Notes ${MARK}`);
    await o.press(one(panel(), '[data-shv="look"]'));
    await o.press(panel().querySelectorAll('.md a.mf')[0]);
    assert.deepStrictEqual([title(), say(one(panel(), '.md'))], ['next.md', 'the next one']);
    await o.press(one(panel(), '[data-shv="back"]'));
    assert.deepStrictEqual([title(), panel().querySelectorAll('[data-shv="back"]').length], ['notes.md', 0]);
    await o.press(panel().querySelectorAll('.md a.mf')[0]);
    page.fire('keydown', panel(), { key: 'Escape' }); await o.quiet();
    assert.strictEqual(title(), 'notes.md', 'Escape goes back first');
    const field = page.make('textarea');
    body.appendChild(field); field.focus();
    page.fire('keydown', field, { key: 'Escape' });
    assert.strictEqual(body.querySelectorAll('#shv').length, 1, 'Escape in a field is the field\'s');
    page.active = panel();
    page.fire('keydown', panel(), { key: 'Escape' });
    assert.deepStrictEqual([body.querySelectorAll('#shv').length, page.active === link], [0, true]);
    // (a file of words, at its line, with the lines' numbers; opened without one, its long lines are broken at the edge)
    await o.press(el.querySelectorAll('a.mf')[1]);
    assert.deepStrictEqual([title(), one(panel(), '.sh-at').textContent.includes('three') || one(panel(), '#shvB pre').textContent.includes('three'), one(panel(), '.sh-nums').textContent], ['plain.txt', true, '1\n2\n3\n4']);
    p.run('shOpen')(p.run('x => new ShThing(x)')({ raw: 'a letter', name: 'letter.txt' })); await o.quiet();
    assert.deepStrictEqual([panel().querySelectorAll('.sh-lines.wrap').length, panel().querySelectorAll('.sh-nums').length], [1, 0]);
    p.run('shOpen')(p.run('x => new ShThing(x)')({ raw: 'fn main() {}', name: 'main.rs' })); await o.quiet();
    assert.deepStrictEqual([panel().querySelectorAll('.sh-lines.wrap').length, panel().querySelectorAll('.sh-nums').length], [0, 1]);
    // (the language changed while it is open: its buttons are in the other one, and what is looked at is not begun anew)
    await o.press(link);
    const read = one(panel(), '.md'), lang = async to => { p.run(`store.set('deck.lang', '${to}'); applyLang(); buildAnew()`); await o.quiet(); };
    await lang('en');
    assert.deepStrictEqual([say(one(panel(), '.shv-way')), panel().attrs['aria-label'], one(panel(), '[data-shv="save"]').attrs.title, one(panel(), '.md') === read, title()], ['PreviewSource', 'Viewer', 'Download', true, 'notes.md']);
    await lang('zh');
    // (a page: held no longer than it is shown; saved under the name of its file, as what it is)
    const page_ = p.run('x => new ShThing(x)')({ from: 'said:s-1:2:7', path: 'docs/cost.html', row: p.run('shRow')('mark', 'visualize') }), saved = [], make = p.document.createElement;
    page_.name = `Cost ${MARK}`; give('docs%2Fcost.html', '<p>one</p>');
    p.run('shOpen')(page_); await o.quiet();
    assert.deepStrictEqual([title(), panel().querySelectorAll('iframe').length, p.run('SHF.all.size')], [`Cost ${MARK}`, 1, 1]);
    p.world.URL.createObjectURL = b => `blob:${b.type}`; p.world.URL.revokeObjectURL = () => {};
    p.document.createElement = tag => { const e = make(tag); if (tag === 'a') e.click = () => saved.push([e.download, e.href]); return e; };
    await o.press(one(panel(), '[data-shv="save"]'));
    p.document.createElement = make;
    assert.deepStrictEqual(saved, [['cost.html', 'blob:text/html']]);
    p.run('shShut()');
    assert.strictEqual(p.run('SHF.all.size'), 0);
    // (shut while what a page needs is still on its way: it does not come into being behind one's back)
    const parts = [], whole = p.world.fetch;
    p.run('SHF.parts = null'); p.world.fetch = (url, x) => (/^frame-in/.test(url) ? new Promise(f => parts.push(() => f(whole(url, x)))) : whole(url, x));
    p.run('shOpen')(p.run('x => new ShThing(x)')({ raw: '<p>late</p>', name: 'late.html' })); await o.quiet();
    assert.strictEqual(parts.length, 2); p.run('shShut()'); for (const f of parts) f(); await o.quiet();
    assert.deepStrictEqual([p.run('SHF.all.size'), body.querySelectorAll('iframe').filter(f => f.isConnected && f.closest('#shv')).length], [0, 0]);
    p.world.fetch = whole;
    const named = p.run('shSaved');
    assert.deepStrictEqual([{ name: 'bird: flow', ext: 'html' }, { name: 'notes.md', ext: 'md' }, { ext: 'python' }, { path: '/w/my%20cost.xlsx', ext: 'xlsx', name: 'x' }].map(x => named(x, { id: 'page' }).name), ['bird flow.html', 'notes.md', 'page.py', 'my cost.xlsx']);
    p.run('shOpen')(p.run('x => new ShThing(x)')({ data: new Uint8Array([0, 1, 2, 3]), name: `odd ${MARK}.bin` })); await o.quiet();
    has(say(one(panel(), '.shv-no')), `odd ${MARK}.bin`, '没法在这里显示');
    // (a drawing: at its own size where its words could not be read fitted in; a press fits it in, one more brings what was
    // pressed under the pointer at its own size. One that is all there is not a thing to press)
    const El = Object.getPrototypeOf(el), place = El.getBoundingClientRect, looks = async wide => { p.run('shOpen')(p.run('x => new ShThing(x)')({ raw: `<svg viewBox="0 0 ${wide} 300"></svg>`, ext: 'svg', name: 'a.svg' })); await o.quiet(); return one(panel(), 'img.sh-svg'); };
    El.getBoundingClientRect = function () { return this.tagName !== 'IMG' ? place.call(this) : this.up.classList.contains('own') ? { left: 10, top: 10, width: parseFloat(this.style.width), height: 300 } : { left: 10, top: 10, width: 300, height: 100 }; };
    let img = await looks(900);
    const box = one(panel(), '#shvB'), own = () => img.up.classList.contains('own');
    assert.deepStrictEqual([own(), img.attrs.role], [true, 'button']);
    await o.press(img); assert.strictEqual(own(), false);
    box.scrollLeft = 0; page.fire('click', img, { clientX: 160, clientY: 60 });
    assert.deepStrictEqual([own(), box.scrollLeft, box.scrollTop], [true, 300, 100]);
    page.fire('keydown', img, { key: 'Enter' }); assert.strictEqual(own(), false);
    El.getBoundingClientRect = function () { return this.tagName !== 'IMG' ? place.call(this) : { left: 10, top: 10, width: 480, height: 300 }; };
    img = await looks(480); await o.press(img);
    assert.deepStrictEqual([own(), img.attrs.role, img.classList.contains('can')], [false, undefined, false]);
    El.getBoundingClientRect = place;
    o.clean();
    p.run('shShut()');
  },
  // A page in its frame: what it left to be remembered is given back to it, and what would be fetched past the rules is out
  async pages() {
    const o = open('#/'), { p, page, body } = o, put = async (html, more) => { const el = page.make('div'); body.appendChild(el); const done = p.run('shPage')(el, html, { way: 'codex', title: `T ${MARK}`, ...more }); await o.quiet(); await done; const f = one(el, 'iframe'); return { el, f, inner: frames(o, f, '') }; }, state = x => JSON.parse(/window\.__shown=(\{.*?\});window\.__shown\.plain=/.exec(x.inner)[1]).state;
    let a = await put('<p>one</p>', { key: 'said:s-1:1:4:/w/a.html' });
    assert.strictEqual(state(a), null);
    has(a.inner, 'id="shown-theme"', '<p>one</p>'); assert.strictEqual(a.f.title, `T ${MARK}`);
    o.tells(a.f, { shown: 'state', state: JSON.stringify({ widgetState: { n: 2, s: '</script>' } }) });
    o.tells(a.f, { shown: 'state', state: 'x'.repeat(20000) }); o.tells(a.f, { shown: 'state', state: '{not whole' });
    a = await put('<p>one</p>', { key: 'said:s-1:1:4:/w/a.html' });
    assert.deepStrictEqual(JSON.parse(JSON.stringify(state(a))), { widgetState: { n: 2, s: '</script>' } });
    assert.strictEqual(state(await put('<p>two</p>', { key: 'said:s-1:1:4:/w/b.html' })), null, 'each its own');
    // (`prerender` and its like: out of a piece of HTML, out of a whole page, and out of a template in either)
    const ahead = '<link rel="stylesheet" href="https://cdn.jsdelivr.net/a.css"><link rel="prerender" href="https://out.example/1"><link rel="x Preconnect" href="https://out.example/2"><template><link rel="dns-prefetch" href="https://out.example/3"></template><link rel="prefetch" href="https://out.example/4">';
    for (const html of [`<p>a</p>${ahead}`, `<!doctype html><html><head>${ahead}</head><body><p>a</p></body></html>`]) {
      const x = await put(html);
      assert(!x.inner.includes('out.example'), x.inner.slice(-900));
      has(x.inner, 'https://cdn.jsdelivr.net/a.css', '<p>a</p>');
    }
    // (a whole page is as its writer made it: of ours it has only the lines by which it says how high it is)
    const whole = await put('<!doctype html><html lang="x"><head><title>w</title></head><body>w</body></html>');
    assert(whole.inner.startsWith('<!doctype html><html lang="x"><head><script>window.__shown='), whole.inner.slice(0, 200));
    assert(!whole.inner.includes('<style'));
    // (what every such page needs was lost on its way: asked for again with it, once the service answers)
    const lost = open('#/'), was = lost.p.world.fetch, box = lost.page.make('div');
    let away = true;
    lost.p.world.fetch = async (url, x) => { if (away && /^frame-in/.test(url)) throw new TypeError('Failed to fetch'); return was(url, x); };
    lost.body.appendChild(box); box.dataset.from = 'said:s-1:1:2'; lost.answers[`${FILE(2, 'cost.html')} bytes=0-4194303`] = { body: Buffer.from('<p>Budget</p>') };
    box.innerHTML = lost.p.run('md')('\ue200visualize\ue202{"path":"cost.html"}\ue201'); await lost.quiet();
    has(say(one(box, '.sh-bad')), '没连上服务'); assert.strictEqual(box.querySelectorAll('iframe').length, 0);
    away = false; lost.p.run('lastOk = SHOW.lost + 1; shBack()'); await lost.quiet();
    assert.deepStrictEqual([box.querySelectorAll('iframe').length, box.querySelectorAll('.sh-bad').length], [1, 0]);
  },
  // As wide as Codex shows it: the panel beside a conversation, and a page that needs more than its place has, in all three
  // that stand in one another
  async widths() {
    const o = open('#/'), { p, page } = o, opens = p.run('shvOpens'), { at, talk, panel, set } = places(o);
    assert.deepStrictEqual([[986, 788], [1146, 888], [1434, 1105], [1626, 1068], [2266, 1428], [900, 700]].map(([w, h]) => opens(w, h, 0)), [634, 646, 934, 1126, 1440, 548]);
    // (a page that would be drawn at less than eight tenths gets more, and the conversation keeps its 352)
    assert.deepStrictEqual([700, 900, 3000].map(x => opens(1146, 888, x)), [646, 720, 794]);
    // in the conversation: as wide as its place, with no bar; as high as it is
    let a = await talk(w => ({ wide: w, high: w < 744 ? 900 : 600 }));
    assert.deepStrictEqual([a.high(), a.size(), a.marks(), a.fits, a.wide()], ['600px', 744, '', [], false]);
    // (one of a set width: the room there is, and what is missing it is drawn smaller by)
    at.room = 1300; a = await talk(set(1080, 1440));
    assert.deepStrictEqual([a.wide(), a.size(), a.fits, a.high(), a.marks()], [true, 1080, [1080], `${Math.ceil(1440 * 1024 / 1080)}px`, '']);
    at.room = 744; a = await talk(set(1080, 1440), 'html');
    assert.deepStrictEqual([a.wide(), a.size(), a.fits, a.high(), a.marks()], [false, 1080, [1080], `${Math.ceil(1440 * 744 / 1080)}px`, '']);
    // (its place changes: it is drawn as large as there is room for, at its own size once there is, and with a bar where it would be too small)
    at.room = 600; a.pass(); assert.deepStrictEqual([a.size(), a.high()], [1080, `${Math.ceil(1440 * 600 / 1080)}px`]);
    at.room = 500; a.pass(); assert.deepStrictEqual([a.size(), a.high(), a.marks()], [500, '1455px', 'still x']);
    at.room = 700; a.pass(); assert.deepStrictEqual([a.size(), a.high(), a.marks()], [1080, `${Math.ceil(1440 * 700 / 1080)}px`, '']);
    // (the panel beside it is closed, say: it gets the room there is now)
    at.room = 1300; p.run('shfRoom()'); a.pass(); assert.deepStrictEqual([a.wide(), a.size(), a.high()], [true, 1080, `${Math.ceil(1440 * 1024 / 1080)}px`]);
    Object.defineProperty(a.f, 'clientWidth', { get: () => 1200 }); a.pass(); assert.deepStrictEqual([a.size(), a.high()], [1200, '1440px']);
    at.room = 744;
    // (one that stands in the middle: a wider room moves it on by half of what was added)
    a = await talk(w => ({ wide: 1108 + Math.max(0, w - 1080) / 2, high: 1000 }));
    assert(a.size() >= 1108 + (a.size() - 1080) / 2 - 4 && a.fits.length <= 6 && a.fits.every((x, i) => !i || x > a.fits[i - 1]) && a.marks() === 'cut', `${a.size()} ${a.fits}`);
    // (one that is always a tenth wider than its place, and one that would not be read any more: at their size, with a bar to move them by)
    a = await talk(w => ({ wide: w * 1.1, high: 500 }));
    assert.deepStrictEqual([a.size(), a.fits.length, a.fits.pop(), a.marks(), a.high()], [744, 3, 0, 'still x', '515px']);
    a = await talk(set(3000, 500)); assert.deepStrictEqual([a.size(), a.fits, a.marks(), a.high()], [744, [0], 'still x', '515px']);
    // (one that gets so much wider with what it is given that it would not be read: tried once, and let be)
    for (const plan of [w => ({ wide: w + 400, high: 500 }), w => ({ wide: w < 1000 ? 1200 : 1600, high: 500 })]) {
      a = await talk(plan); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [744, [plan(744).wide, 0], 'still x']);
      at.room = 760; a.pass(); assert.deepStrictEqual([a.size(), a.fits.length], [744, 2]); at.room = 744;
    }
    // (one that has enough at first each time, and wants more a while later, is let be as well)
    let since = 0, was = 0; a = await talk((w, now) => { if (w !== was) { was = w; since = now; } return { wide: now - since < 400 ? w : w < 1000 ? 1200 : 1600, high: 500 }; });
    assert(a.size() === 744 && a.fits.length === 6 && a.marks() === 'still x', `${a.size()} ${a.fits} ${a.marks()}`);
    // (what comes late counts, however often; what is gone again before it was sure does not; what it cuts off itself is let be)
    a = await talk((w, now) => ({ wide: now < 600 ? 820 : 1000, high: 500 })); assert.deepStrictEqual([a.size(), a.fits], [1000, [820, 1000]]);
    a = await talk((w, now) => ({ wide: now < 600 ? 800 : now < 900 ? 900 : now < 1100 ? 1050 : 1200, high: 500 })); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [1200, [800, 900, 1050, 1200], '']);
    a = await talk((w, now) => ({ wide: now < 200 ? 1400 : w, high: 500 })); assert.deepStrictEqual([a.size(), a.fits], [744, []]);
    a = await talk(() => ({ wide: 1080, high: 500, cut: 'hidden' })); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [744, [], '']);
    // (a few pixels, or a margin with nothing on it, are no width to have; what can be read there is)
    a = await talk(w => ({ wide: w + 3, high: 500 })); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [744, [], 'cut']);
    a = await talk(w => ({ wide: w + 18, high: 500, seen: [w, 500] })); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [744, [], 'cut']);
    for (const pic of [false, true]) { a = await talk(w => ({ wide: w + 18, high: 500, pic })); assert.deepStrictEqual([a.size(), a.fits.pop(), a.marks()], [744, 0, 'still x']); }
    // (words that a rule of its styles puts there are in none of its elements: the number at the end of the longest bar)
    a = await talk(w => ({ wide: Math.max(w, 764), high: 500, seen: [700, 500], ends: [w, 500], made: '"42"' })); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [764, [764], '']);
    // (a mere ground that is put there so is no width to have, and no bar either, but it can be moved to)
    a = await talk(w => ({ wide: w + 20, high: 500, seen: [700, 500], ends: [w, 500], made: '""' })); assert.deepStrictEqual([a.size(), a.fits, a.marks(), a.moves(20, 0)[0]], [744, [], '', 20]);
    // (what wanted the width is put away by a press: at its size again. Not where only a script changed something, and where it
    // was not so after all, not a second time)
    let wide = 1200; a = await talk(w => ({ wide: Math.max(w, wide), high: 500 }));
    wide = 0; a.pass(); assert.deepStrictEqual([a.size(), a.fits], [1200, [1200]]);
    a.hand('click'); a.pass(); assert.deepStrictEqual([a.size(), a.fits, a.high()], [744, [1200, 0], '500px']);
    wide = 1200; a.pass(); assert.deepStrictEqual([a.size(), a.fits], [1200, [1200, 0, 1200]]);
    a = await talk((w, now, high, tried) => ({ wide: tried ? w : Math.max(w, 1200), high: 500 }));
    for (let i = 0; i < 3; i++) { a.hand('click'); a.pass(); } assert.deepStrictEqual([a.size(), a.fits], [1200, [1200, 0, 1200]]);
    // (drawn smaller in the larger place, and too small for that in the smaller one: it has its bar there each time)
    const two = w => ({ wide: w < 1000 ? Math.max(w, 1200) : Math.max(w, 1400), high: 500 }), its = []; at.room = 650; a = await talk(two);
    for (const x of [650, 744, 650, 744, 650]) { at.room = x; a.pass(); its.push([a.size(), a.marks()].join(' ')); } assert.deepStrictEqual(its, ['650 still x', '1400 ', '650 still x', '1400 ', '650 still x']); at.room = 744;
    // (a body that moves by itself, in a root that would cut it off)
    a = await talk(w => ({ wide: Math.max(w, 1200), high: 500, own: 500 })); assert.deepStrictEqual([a.size(), a.fits], [1200, [1200]]);
    a = await talk(() => ({ wide: 3000, high: 500, own: 500 })); assert(/x/.test(a.marks()), a.marks());
    // (put away slowly: at its own size once it has come to its end; and again and again, for the person may well want it twice)
    let far = 1200, went = 0; const T = () => o.clock.now(); a = await talk(w => ({ wide: Math.max(w, far - Math.min(900, Math.max(0, went ? T() - went : 0) * 1.5)), high: 500, mute: true }));
    went = T(); a.hand('click'); a.go(600); a.hand('transitionend'); a.pass(); assert.deepStrictEqual([a.size(), a.fits], [744, [1200, 0]]);
    wide = 1200; a = await talk(w => ({ wide: Math.max(w, wide), high: 500 }));
    for (const x of [0, 1200, 0, 1200, 0]) { wide = x; a.hand('click'); a.go(1500); } a.pass(); assert.deepStrictEqual([a.size(), a.fits], [744, [1200, 0, 1200, 0, 1200, 0]]);
    wide = 1200; a.pass(); for (const x of [0, 1200, 0]) { wide = x; a.hand('click'); a.go(x ? 1500 : 250); } a.pass(); assert.strictEqual(a.size(), 744);
    // (a press in one that was made smaller this moment is a press; and what is no number is none)
    const put = []; p.run('x => { shfPut = x; }')(x => put.push(x));
    wide = 1080; a = await talk(w => ({ wide, high: 500 })); wide = 1300; for (let i = 0; i < 40 && a.fits.length < 2; i++) a.go(50); assert.deepStrictEqual(a.fits, [1080, 1300]);
    o.tells(a.f, { shown: 'ask', text: 'go on', pressed: true }); assert.deepStrictEqual(put, ['go on']);
    a.tells({ shown: 'high', high: 10n, wide: 10n }); a.tells({ shown: 'high', high: '90', wide: '744' }); a.pass(); assert.strictEqual(a.high(), `${Math.ceil(500 * 744 / 1300)}px`);
    // in the panel: its bars are the browser's; it is made wider, then the page is drawn smaller, and its head says so
    a = await panel(w => ({ wide: w, high: 700 })); assert.deepStrictEqual([a.width(), a.fits, a.marks(), a.says()], [646, [], '', '']);
    a = await panel(w => ({ wide: w + 3, high: 700 })); assert.deepStrictEqual([a.width(), a.fits, a.marks()], [646, [], 'cut']);
    // (as wide as the window, which is wider than its place by the bar at its side: no second bar for that)
    a = await panel(w => ({ wide: w, high: 3000, seen: [w - 20, 3000] })); assert.deepStrictEqual([a.width(), a.fits, a.marks()], [646, [], 'cut']);
    // (with words up to its edge it has one: no width would be enough. One in it of a set width gets that, and one that only
    // happens to be as wide as what it was given gets what it needs)
    a = await panel(w => ({ wide: w, high: 3000 })); assert.deepStrictEqual([a.width(), a.fits, a.marks()], [646, [], '']);
    a = await panel(w => ({ wide: Math.max(w, 1000), high: 3000 })); assert.deepStrictEqual([a.width(), a.fits, a.marks()], [794, [1015, 1030], '']);
    a = await panel((w, now, high, tried, bar) => ({ wide: 1000, high: now < 900 ? 500 : 3000 })); assert.deepStrictEqual([a.fits, a.marks()], [[1000, 1015], '']);
    a = await panel(w => ({ wide: 1108 + (w - 1080) / 2, high: 3000 })); assert(a.size() - 15 >= 1108 + (a.size() - 1080) / 2 - 4 && a.fits.length < 9, `${a.fits}`);
    a = await panel(set(780, 700)); assert.deepStrictEqual([a.width(), a.fits, a.says()], [646, [780], '缩到 83%']);
    a = await panel(set(1200, 700)); assert.deepStrictEqual([a.width(), a.fits, a.size(), a.says()], [794, [1200], 1200, '缩到 66%']);
    a = await panel(w => ({ wide: w < 1000 ? 1200 : 1700, high: 700 })); assert.deepStrictEqual([a.fits, a.size(), a.says()], [[1200, 0], a.width() - 2, '']);
    // (what is opened in it wants more than what was there before: it gets that too)
    wide = 850; a = await panel(w => ({ wide, high: 700 })); assert.strictEqual(a.width(), 680); wide = 1500; a.pass(); assert.deepStrictEqual([a.width(), a.says()], [794, '缩到 53%']);
    // (as wide as the window, then one that is a thousand wide, and later higher than its place: that one gets what its bar takes)
    a = await panel((w, now) => (now < 1400 ? { wide: w, high: 3000 } : { wide: Math.max(w, 1000), high: now < 3200 ? 500 : 3000 })); assert.deepStrictEqual([a.size(), a.fits, a.marks()], [1015, [1000, 1015], '']);
    // (the person draws it wider, then puts the wide thing away: it would do with the place it has by now)
    at.view = 1400; p.run('shvPlace(700)'); wide = 1200; a = await panel(w => ({ wide: Math.max(w, wide), high: 700 })); p.run('shvPlace(950)'); a.pass();
    wide = 850; a.hand('click'); a.pass(); assert.deepStrictEqual([a.size(), a.fits], [948, [1200, 0]]); at.view = 1146;
    // (as wide as the person drew it, and no wider for a page; pressed twice, as if they never had)
    p.run('shvPlace(700)'); a = await panel(set(1200, 700)); assert.deepStrictEqual([a.width(), a.fits, a.says()], [700, [1200], '缩到 58%']);
    page.fire('dblclick', a.el.querySelector('.shv-edge')); a.pass();
    const now = () => [a.width(), p.run('store.get("deck.shvW", 0)'), a.says()];
    assert.deepStrictEqual(now(), [794, 0, '缩到 66%']);
    // (how much smaller it is drawn is for the frame between to say, and no page's own word)
    a.tells({ shown: 'fit', fit: .1 }); a.pass(); assert.deepStrictEqual(now(), [794, 0, '缩到 66%']);
    // (the menu at the left is brought back, which leaves the window as it is: the conversation keeps its part)
    at.view = 986; p.grew(p.ids.view); a.pass(); assert.deepStrictEqual(now(), [634, 0, '缩到 53%']);
    // (a phone, turned: one may be drawn smaller there)
    at.view = 550; p.grew(p.ids.view); a = await panel(set(1080, 700)); assert.deepStrictEqual([a.size(), a.says()], [1080, '缩到 51%']);
    at.view = 390; p.grew(p.ids.view); p.turn(true); a.pass(); assert.deepStrictEqual([a.size(), a.fits], [1080, [1080, 1080]]);
  },
  // As high as it is in the conversation, whatever its height comes from, and nothing of it out of reach
  async heights() {
    const o = open('#/'), { at, talk, set } = places(o);
    let more = 0, mute = false, a = await talk((w, now, high) => ({ high: Math.max(high, more), box: high, mute }), 'html');
    // (one that has the height of its window, in which something is opened: by a script, and so that nothing tells of it but a wheel turned over it)
    assert.deepStrictEqual([a.high(), a.marks()], ['480px', '']);
    more = 1660; a.pass(); assert.deepStrictEqual([a.high(), a.marks()], ['1660px', '']);
    mute = true; more = 2000; a.pass(); assert.strictEqual(a.high(), '1660px'); a.hand('wheel'); a.pass(); assert.deepStrictEqual([a.high(), a.marks()], ['2000px', '']);
    // (one whose height goes with its window's stays as high as it was before that: the rest is margin, or can be moved to)
    for (const [plan, high, marks] of [
      [high => [Math.max(high, 300) + 48, 134], '480px', 'still'], [high => [Math.max(high, 1500) + 48, 1462], '1548px', 'still'], [high => [high + 36, high + 36], '480px', 'y'],
      [high => [1.1 * high + 16, 38], '480px', 'still'], [high => [.9 * high + 16, 300], '480px', ''], [high => [.6 * high + 80, 300], '480px', ''],
    ]) {
      const c = (w, now, high) => ({ high: plan(high)[0], seen: [w, plan(high)[1]] });
      a = await talk(c, 'html'); assert.deepStrictEqual([a.high(), a.marks()], [high, marks], `${plan}`);
      at.room = 700; a.pass(); assert.deepStrictEqual([a.high(), a.marks()], [high, marks], `${plan}, in another width`); at.room = 744;
    }
    // (one as wide as the window, with words up to its edge, which are behind the bar at its side: no width would do for that, and the
    // bar that it gets below is no height; one that needs another line beside its bar)
    a = await talk((w, now, high) => ({ wide: w, high: high + 36 }), 'html'); assert.deepStrictEqual([a.highs, a.size(), a.fits, a.marks()], [['480px', '516px', '552px', '480px'], 744, [], 'x y']);
    a = await talk((w, now, high) => ({ wide: w, high: 14000 }), 'html'); assert.deepStrictEqual([a.high(), a.size(), a.fits, a.marks()], ['10000px', 744, [], 'x y']);
    a = await talk((w, now, high, tried, bar) => ({ high: high + (bar ? 56 : 36) }), 'html'); assert.deepStrictEqual([a.high(), a.marks()], ['480px', 'y']);
    // (what is in it grows: it grows with that, and has the same margin as before)
    more = 300; a = await talk((w, now, high) => ({ high: Math.max(high, more) + 48, seen: [w, more] }), 'html');
    more = 900; a.pass(); assert.deepStrictEqual([a.high(), a.marks()], ['948px', 'still']);
    a = await talk((w, now, high) => ({ high: .5 * high + 400 }), 'html'); assert(Math.abs(parseInt(a.high(), 10) - 800) <= 4 && a.marks() === 'still', `${a.high()} ${a.marks()}`);
    // (moved to its end, or to its right edge, and something pressed there: there is still the way back)
    for (const c of [(w, now, high) => ({ high: high + 60 + more }), (w, now, high) => ({ wide: 3000 + more, high: 500 })]) {
      more = 0; a = await talk(c, 'html'); assert(Math.max(...a.moves(1e9, 1e9)) >= 60); more = 2; a.hand('click'); a.pass(); assert(/x|y/.test(a.marks()) && Math.max(...a.moves(1e9, 1e9)) >= 60 && !Math.max(...a.moves(0, 0)), a.marks());
    }
    // (a field at its end that gets the keyboard moves it, though nothing is to be seen there: it goes back)
    a = await talk((w, now, high) => ({ high: high + 60, seen: [w, 200] }), 'html'); assert.strictEqual(a.marks(), 'still'); a.to(0, 60); assert.deepStrictEqual(a.off(), [0, 0]);
    // (a box in it that moves by itself has the words that go on below: beyond the edge is only what the margin round it takes, and
    // for so little there is no second bar beside its own, but it can be moved; or it is more)
    for (const [more, is] of [[8, ''], [28, 'y']]) { a = await talk((w, now, high) => ({ high: high + 8 + more, seen: [w, 3000], within: high + more }), 'html'); assert.deepStrictEqual([a.high(), a.marks()], ['480px', is]); }
    a = await talk(w => ({ wide: w + 10, high: 500, seen: [3000, 200], within: 300, aside: w + 10 })); assert.deepStrictEqual([a.fits[0], a.marks()], [754, 'still x']);
    // (no words there, and something with a ground of its own; but the ground of the whole page that goes on there is nothing new)
    a = await talk((w, now, high) => ({ high: high + 60, seen: [w, 200], ground: [0, high, w, high + 60] }), 'html'); assert.strictEqual(a.marks(), 'y');
    a = await talk((w, now, high) => ({ high: high + 60, seen: [w, 200], ground: [0, 60, w, high + 60] }), 'html'); assert.strictEqual(a.marks(), 'still');
    for (const [made, is] of [['"seconds"', 'y'], ['""', ''], ['', 'still']]) { a = await talk((w, now, high) => ({ high: high + 24, seen: [w, 200], ends: [w, high], made }), 'html'); assert.strictEqual(a.marks(), is); }
    // (what is there no more leaves nothing to go to, and nothing that it was moved by)
    more = 60; a = await talk((w, now, high) => ({ high: high + 60, seen: [w, more ? high + 60 : 200] }), 'html'); a.moves(0, 60); more = 0; a.hand('click'); a.pass(); assert.strictEqual(a.marks(), 'still');
    // (something opened, and moved to in the same moment: the hold that was right until then is none for that)
    more = 0; a = await talk((w, now, high) => ({ high: high + 40 + more, seen: [w, more ? high + 40 + more : 200] }), 'html'); assert.strictEqual(a.marks(), 'still');
    more = 15000; a.to(0, 14000); a.pass(); assert(a.marks() === 'y' && a.off()[1] > 5000, `${a.marks()} ${a.off()}`);
    // (what comes up in a margin by a rule of its own styles, so that no script tells of it)
    more = 0; a = await talk(w => ({ wide: w + 16, high: 500, seen: [w + more, 500], mute: true })); assert.strictEqual(a.marks(), 'cut'); more = 16; a.hand('click'); a.pass(); assert.strictEqual(a.marks(), 'still x');
    // (its last line would be behind the bar below)
    a = await talk((w, now, high) => ({ wide: 2600, high }), 'html'); assert.deepStrictEqual([a.high(), a.marks()], ['480px', 'x y']);
    // (what stood in none of its boxes is put away)
    more = 1800; a = await talk(() => ({ high: 160, far: more, seen: [9, more || 160] })); assert.strictEqual(a.high(), '1800px'); more = 0; a.pass(); assert.deepStrictEqual([a.high(), a.marks()], ['160px', '']);
    // (again and again; and where it goes further than its last element does, which it is asked for by: once is enough to know that)
    for (const x of [1800, 0, 1800, 0]) { more = x; a.hand('click'); a.pass(); assert.strictEqual(a.high(), `${x || 160}px`); }
    more = 1800; a = await talk(() => ({ high: 160, far: more, ends: [9, more ? more - 20 : 160], seen: [9, more || 160] })); a.hand('click'); a.pass(); assert.strictEqual(a.high(), '1800px');
    let had = a.highs.length; a.hand('click'); a.pass(); assert.deepStrictEqual([a.high(), a.highs.length], ['1800px', had]); more = 0; a.hand('click'); a.pass(); assert.strictEqual(a.high(), '160px');
    // (one that has only its boxes is not gone through for that)
    a = await talk(set(700, 1400)); had = a.went(); for (let i = 0; i < 5; i++) { a.hand('click'); a.go(500); } assert.strictEqual(a.went(), had);
    // (a picture as wide as the page, higher than its place may get only without the bar that it has then: the bar stays)
    for (const [most, by] of [[900, 11 / 9], [10000, 13.6]]) { a = await talk((w, now, high, tried, bar) => ({ high: Math.round((w - (bar ? 15 : 0)) * by) }), 'html', { most }); assert.strictEqual(a.marks(), 'y'); }
    // (laid out by the height it has, a moment after it got it, and higher where that is small: it stays where all of it is seen; until
    // a person is at it, and as one that grows)
    let then = [0, 0], is = 600; more = 0; a = await talk((w, now, high) => { if (high !== then[0]) then = [high, now]; if (now - then[1] >= 150) is = high < 500 ? 600 : 400; return { high: is + more }; }, 'html');
    assert.deepStrictEqual([a.high(), a.marks()], ['600px', '']); more = 300; a.pass(); assert.strictEqual(a.high(), '700px');
    // (by however little it goes up and down, there is an end to it; and once a person was at it, it is as high as it is, though it says nothing new)
    for (const by of [4, 1]) {
      let last = 0, since = 0, laid = 600, now160 = 0; a = await talk((w, now, high) => { if (high !== last) { last = high; since = now; } if (now - since >= 150) laid = high > 600 ? 600 : 600 + by; return { high: now160 || laid }; }, 'html');
      assert(a.high() === `${600 + by}px` && a.highs.length < 20, `${a.highs}`); now160 = 160; a.pass(); assert.strictEqual(a.high(), `${600 + by}px`); a.hand('click'); a.pass(); assert.strictEqual(a.high(), '160px');
    }
    // (and as long as it is the same to and fro, a press begins it no more)
    { let last = 0, since = 0, laid = 600; a = await talk((w, now, high) => { if (high !== last) { last = high; since = now; } if (now - since >= 150) laid = high < 500 ? 600 : 400; return { high: laid }; }, 'html'); const had = a.highs.length; a.hand('click'); a.pass(); assert.deepStrictEqual([a.high(), a.highs.length], ['600px', had]); }
    // (one that changes by itself, and is as low as before in between, is followed)
    a = await talk((w, now) => ({ high: [320, 640, 320, 960, 320, 160][Math.min(5, Math.floor(now / 1500))] }), 'html'); assert.strictEqual(a.high(), '160px');
    // (what opens or closes slowly is followed to its end, however many steps that takes)
    for (const long of [300, 1600, 3000]) {
      a = await talk((w, now) => ({ high: 50 + 1500 * Math.min(1, Math.max(0, now - 500) / long) })); assert.deepStrictEqual([a.high(), a.marks()], ['1550px', ''], `${long}`);
      a = await talk((w, now) => ({ high: 1550 - 1500 * Math.min(1, Math.max(0, now - 500) / long) })); assert.deepStrictEqual([a.high(), a.marks()], ['50px', ''], `${long}`);
    }
    // (one that goes on growing gets no more some time, and a bar for the rest)
    a = await talk((w, now) => ({ high: 100 + 1.5 * Math.min(now, 6000) })); assert(parseInt(a.high(), 10) < 9100 && a.marks() === 'y', `${a.high()} ${a.marks()}`);
    // (its place is drawn wider: each width has its height, and the last counts)
    at.room = 555; a = await talk(set(1080, 1440), 'html'); for (; at.room < 740; at.room += 5) a.go(32); a.pass(); assert.strictEqual(a.high(), `${Math.ceil(1440 * 740 / 1080)}px`); at.room = 744;
    // (a body that moves by itself, in a height of its own, keeps its bar; what stands in none of its boxes counts)
    a = await talk((w, now, high) => ({ high: 854, own: 180, box: high }), 'html'); assert.deepStrictEqual([a.high(), a.marks()], ['854px', 'y']);
    a = await talk(w => ({ high: 50, far: 950 }), 'html'); assert.deepStrictEqual([a.high(), a.marks()], ['950px', '']);
    // (higher than its place may get: it has a bar)
    a = await talk(set(700, 14000)); assert.deepStrictEqual([a.high(), a.marks()], ['10000px', 'y']);
    a = await talk(set(700, 1400), 'codex', { most: 900 }); assert.deepStrictEqual([a.high(), a.marks()], ['900px', 'y']);
  },
  // The files a page brings from its own folder, put into it: styles that ask for each other, scripts that take from each
  // other, each there once, and what could not be read said
  async parts() {
    const o = open('#/'), { p } = o, asked = [], plain = url => Buffer.from(url.split(',')[1], 'base64').toString();
    const near = files => async path => { asked.push(path); return files[path] === undefined ? null : { bytes: async () => new Uint8Array(Buffer.from(files[path])) }; };
    const made = async (html, files) => { const it = { path: 'site/page.html', near: near(files) }; asked.length = 0; const h = await within(4000, p.run('shNear')(html, it), 'the page'); return { h, lost: [...it.lost], names: /<script type="importmap">([\s\S]*?)<\/script>/.test(h) ? JSON.parse(RegExp.$1).imports : null }; };
    // (two style sheets that ask for each other: each holds the other once)
    let x = await made('<link rel="stylesheet" href="a.css"><p>one</p>', { 'site/a.css': '@import "b.css"; p{color:teal}', 'site/b.css': '@import "a.css"; b{background:url(img/g.png)}', 'site/img/g.png': 'PIC' });
    const a = plain(/href="(data:text\/css[^"]+)"/.exec(x.h)[1]), b = plain(/@import url\((data:[^)]+)\)/.exec(a)[1]);
    has(a, 'p{color:teal}'); has(b, '@import "a.css"', 'url(data:image/png;base64,UElD)');
    assert.deepStrictEqual([x.lost, asked.sort()], [[], ['site/a.css', 'site/b.css', 'site/img/g.png']]);
    // (modules in a ring, and one that is asked for by three: the page's list of names says where each is, and each once)
    x = await made('<!doctype html><html><head><title>t</title></head><body><script type="module" src="./main.js"></script><script type="module">import { price } from "./lib/data.js"; const s = "from \'./not-this.js";</script></body></html>', {
      'site/main.js': "import { price } from './lib/data.js';\nimport './lib/more.js';\nexport const main = 1;\nconst late = () => import('./lib/late.js');", 'site/lib/data.js': "import { main } from '../main.js';\nexport const price = 6;", 'site/lib/more.js': "export * from './data.js';\nimport words from './words.json' with { type: 'json' };\nimport { gone } from './gone.js';", 'site/lib/late.js': 'export default 2', 'site/lib/words.json': '{"a":1}',
    });
    assert.deepStrictEqual([Object.keys(x.names).sort(), x.lost.sort()], [['sh:/site/lib/data.js', 'sh:/site/lib/late.js', 'sh:/site/lib/more.js', 'sh:/site/lib/words.json', 'sh:/site/main.js'], ['site/lib/gone.js']]);
    assert.strictEqual(plain(x.names['sh:/site/lib/data.js']), "import { main } from 'sh:/site/main.js';\nexport const price = 6;");
    assert.strictEqual(plain(x.names['sh:/site/main.js']), "import { price } from 'sh:/site/lib/data.js';\nimport 'sh:/site/lib/more.js';\nexport const main = 1;\nconst late = () => import('sh:/site/lib/late.js');");
    has(plain(x.names['sh:/site/lib/more.js']), "export * from 'sh:/site/lib/data.js'", "from 'sh:/site/lib/words.json'", "from './gone.js'");
    has(x.h, 'import { price } from "sh:/site/lib/data.js"');
    assert(x.h.indexOf('type="importmap"') < x.h.indexOf('type="module"') && x.h.startsWith('<!doctype html><html><head>'), x.h.slice(0, 300));
    // (a page with a list of names of its own keeps it, and what stands in it by its folder is put into it)
    x = await made('<script type="importmap">{"imports":{"lib":"./lib/data.js","far":"https://esm.sh/far"}}</script><script type="module">import "lib"; import "far";</script>', { 'site/lib/data.js': 'export const price = 7;' });
    assert.deepStrictEqual([plain(x.names.lib), x.names.far, x.h.match(/importmap/g).length], ['export const price = 7;', 'https://esm.sh/far', 1]);
    // (an import within words is words, also of a file that is one of the page's)
    const words = "const how = \"import './lib/data.js'\", or = `import('./lib/data.js')`, so = \"Usage: import { price } from './lib/data.js'\"; // import './lib/data.js'";
    x = await made(`<script type="module">import { price } from "./lib/data.js"; ${words}</script>`, { 'site/lib/data.js': `export const price = 7; ${words}` });
    has(x.h, 'import { price } from "sh:/site/lib/data.js"', words); assert.strictEqual(plain(x.names['sh:/site/lib/data.js']), `export const price = 7; ${words}`);
    // (and one below a remark that says the word is one)
    x = await made('<script type="module">// We import the prices, and export none\nimport { price } from "./lib/data.js"; /* as an import */ import "./lib/more.js";</script>', { 'site/lib/data.js': 'export const price = 7;', 'site/lib/more.js': '// what this is to export\nexport * from "./data.js"' });
    has(x.h, '// We import the prices, and export none\nimport { price } from "sh:/site/lib/data.js"; /* as an import */ import "sh:/site/lib/more.js";'); assert.strictEqual(plain(x.names['sh:/site/lib/more.js']), '// what this is to export\nexport * from "sh:/site/lib/data.js"');
    // (what was not there is said on the page that is shown)
    const box = p.document.createElement('div');
    box.innerHTML = p.run('shLostSay')({ path: 'site/page.html', lost: new Set(['site/lib/gone.js', `up/${MARK}.css`]) });
    assert.strictEqual(say(box), `它要用的 2 个文件没有读到：lib/gone.js、up/${MARK}.css`);
  },
  // The source of a thing in place of it, and back: what stands under it stays, also when its colours are changed
  async sources() {
    const o = open('#/'), { p, page, body } = o, el = page.make('div'), md = p.run('md');
    body.appendChild(el);
    el.dataset.from = 'said:s-1:1:2';
    o.answers[`${FILE(2, 'cost.html')} bytes=0-4194303`] = { body: Buffer.from('<p>Budget</p>') }; o.answers[`${FILE(2, 'cost.html')} bytes=0-2097151`] = { body: Buffer.from('<p>Budget</p>') };
    o.answers[STEP(2)] = json({ ok: true, name: 'show_widget', given: { widget_code: '<p>Budget</p>' }, text: 'shown' });
    for (const h of [md('\ue200visualize\ue202{"path":"cost.html"}\ue201'), '<x-show kind="step" data-name="show_widget"></x-show>']) {
      el.innerHTML = h; await o.quiet();
      const at = () => [el.querySelectorAll('.sh-src').length, el.querySelectorAll('.sh-put').length, !!one(el, '.sh-b').hidden], frame = one(el, 'iframe');
      const seen = [at()];
      for (let i = 0; i < 3; i++) { await o.press(one(el, '[data-sh="source"]')); seen.push(at()); }
      assert.deepStrictEqual(seen, [[0, 1, false], [1, 1, true], [0, 1, false], [1, 1, true]], h.slice(0, 40));
      assert.strictEqual(one(el, '.sh-src pre').textContent, '<p>Budget</p>'); assert.strictEqual(one(el, 'iframe'), frame);
    }
    p.run("shgSvg = async () => '<svg viewBox=\"0 0 100 100\"></svg>'");
    el.innerHTML = md('```mermaid\nflowchart LR\n A-->B\n```'); await o.quiet();
    await o.press(one(el, '[data-sh="source"]'));
    p.run("store.set('deck.theme', 'dark'); applyTheme()"); p.document.documentElement.dataset.theme = 'dark'; p.run("SHF.theme = ''"); p.marked(); await o.quiet();
    assert.deepStrictEqual([one(el, '.sh-src pre').textContent, one(el, '.sh-b').hidden, one(el, '[data-sh="source"]').classList.contains('on')], ['flowchart LR\n A-->B', true, true]);
    await o.press(one(el, '[data-sh="source"]'));
    assert.deepStrictEqual([el.querySelectorAll('.sh-src').length, !!one(el, '.sh-b').hidden], [0, false]);
    // (a document: what it says of itself in front is put by, and two lines with words between them are no such thing)
    const doc = async (name, text) => {
      const box = page.make('div'), it = p.run('x => new ShThing(x)')({ from: 'said:s-1:1:8', path: name });
      body.appendChild(box);
      o.answers[`${FILE(8, name)} bytes=0-4194303`] = { body: Buffer.from(text) };
      await p.run('shLook')(box, it, 'look');
      return [box.querySelectorAll('.md-front summary').map(say).join(), say(box.querySelectorAll('.md').pop())];
    };
    assert.deepStrictEqual(await doc('a.md', '---\r\ntitle: One\r\ntags:\r\n  - a\r\n---\r\n# Plan\r\n\r\nWords'), ['文件头：title, tags', 'PlanWords']);
    assert.deepStrictEqual(await doc('b.md', '---\nThis is the actual text.\n---\nend'), ['', 'This is the actual text.end']);
    assert.deepStrictEqual(await doc('c.md', '---\nNote: read this.\nIt is a text.\n---\nend'), ['', 'Note: read this.It is a text.end']);
    // (an answer on the desk has no links of its own: where each would lead stands beside its words)
    const ans = p.run('dkAnsMd')('Changed [the report](src/report.rs:37) and [src/a.rs](src/a.rs), see [the docs](https://a.example/d) [S1]', { S1: { kind: 'review', key: '2026-01-02' } });
    el.innerHTML = ans;
    assert.deepStrictEqual([say(el), el.querySelectorAll('a').length, el.querySelectorAll('.dk-url').map(say)], ['Changed the report src/report.rs:37 and src/a.rs, see the docs https://a.example/d 1', 1, ['src/report.rs:37', 'src/a.rs', 'https://a.example/d']]);
  },
  // Words set apart by commas, tabs or what else, as a table that can be put in order
  async tables() {
    const o = open('#/'), { p, page, body } = o, csv = p.run('shCsv'), sep = p.run('shSep');
    assert.deepStrictEqual(JSON.parse(JSON.stringify(csv('a,"b, ""c""",\r\n"two\nlines",,x\n', ','))), [['a', 'b, "c"', ''], ['two\nlines', '', 'x']]);
    assert.deepStrictEqual([sep('a;b;c\n1,5;2;3', 'csv'), sep('a\tb\n1\t2', 'csv'), sep('a|b\n1|2', 'csv'), sep('a b', 'csv'), sep('a,b', 'tsv')], [';', '\t', '|', ',', '\t']);
    const el = page.make('div'), rows = Array.from({ length: 350 }, (_, i) => [i === 5 ? MARK : `n${i}`, i === 7 ? '' : `${(i * 37) % 350}`]);
    body.appendChild(el);
    p.run('shTable')(el, [['name', `count ${MARK}`], ...rows]);
    const cells = k => el.querySelectorAll('tbody tr').map(r => r.cells[k].textContent), head = i => el.querySelectorAll('thead button')[i], order = () => el.querySelectorAll('thead th').map(x => x.attrs['aria-sort'] || '');
    assert.deepStrictEqual([el.querySelectorAll('thead button').map(say), cells(0).length, cells(1)[5], say(one(el, '.sho-more')), say(one(el, '.sh-tn'))], [['name', `count ${MARK}`], 300, MARK, '再显示 50 行', '350 行，2 列']);
    await o.press(one(el, '.sho-more'));
    assert.deepStrictEqual([cells(0).length, el.querySelectorAll('.sho-more').length], [350, 0]);
    await o.press(head(1));
    assert.deepStrictEqual([cells(2).slice(0, 3), order()], [['349', '348', '347'], ['', '', 'descending']], 'figures from the largest');
    await o.press(head(1));
    assert.deepStrictEqual([cells(2).slice(0, 3), order()], [['0', '1', '2'], ['', '', 'ascending']]);
    await o.press(one(el, '.sho-more'));
    assert.strictEqual(cells(2).pop(), '', 'what has none stands last');
    await o.press(head(1));
    assert.deepStrictEqual([cells(1).slice(0, 3), order()], [['n0', 'n1', 'n2'], ['', '', '']], 'as it was');
    await o.press(head(0));
    assert.deepStrictEqual(cells(1).filter(x => /^n/.test(x)).slice(0, 4), ['n0', 'n1', 'n2', 'n3'], 'words by the figures in them');
    o.clean();
    // (what sets them apart, where a cell holds a line's end or the other sign; a quote that nothing ends holds no more than it is)
    const other = '\ufeffname;price\n"flour,\nwhite";12,50\nsalt;1,20\n';
    assert.strictEqual(sep(other.slice(1), 'csv'), ';');
    const loose = csv('a,b\n"x,1\ny,2\n', ',');
    assert.deepStrictEqual([JSON.parse(JSON.stringify(loose)), loose.open], [[['a', 'b'], ['"x', '1'], ['y', '2']], 2]);
    assert.strictEqual(JSON.stringify(csv('a,b\n"x,1\ny,2\n', ',', { cut: true })), '[["a","b"]]', 'the beginning of a file ends anywhere');
    const draw = (rows, more) => { const x = page.make('div'); body.appendChild(x); p.run('shTable')(x, rows, more); return x; }, col = (x, k) => x.querySelectorAll('tbody tr').map(r => r.cells[k].textContent);
    has(say(one(draw(loose), '.sh-tn')), '第 2 行有一个引号没有收尾');
    // (a price with a comma is a price with a comma)
    let x = draw(csv('kind;price\na;1,9\nb;5,2\nc;2,55\nd;1.100,5\n', ';'), { sep: ';' });
    await o.press(x.querySelectorAll('thead button')[1]);
    assert.deepStrictEqual(col(x, 2), ['1.100,5', '5,2', '2,55', '1,9']);
    x = draw(csv('kind,count\na,"1,900"\nb,250\nc,"12,000"\n', ',')); await o.press(x.querySelectorAll('thead button')[1]);
    assert.deepStrictEqual(col(x, 2), ['12,000', '1,900', '250']);
    // (a first line of figures, in whichever way they are written, names no columns)
    for (const [text, by] of [['1.250,5;2,5\n3,5;4,5', ';'], ['1,250.5\t2.5\n3.5\t4.5', '\t']]) { x = draw(csv(text, by), { sep: by }); assert.deepStrictEqual([say(one(x, '.sh-tn')), col(x, 1)], ['2 行，2 列', text.split('\n').map(l => l.split(by)[0])]); }
    // (more columns than are shown, and more in a cell than is shown: said, and the cell can be opened)
    const long = `${'word '.repeat(1100)}the last ${MARK}`;
    x = draw([Array.from({ length: 301 }, (_, i) => `c${i}`), Array.from({ length: 301 }, (_, i) => (i === 1 ? long : `v${i}`))], { head: true });
    has(say(one(x, '.sh-tn')), '1 行，301 列', '只有前 300 列');
    assert(!x.querySelectorAll('tbody td')[2].textContent.includes('the last'));
    await o.press(one(x, '.sho-rest'));
    assert.strictEqual(x.querySelectorAll('tbody td')[2].textContent, long);
    // (of a file too large only the beginning is read: a document says so, a change, a table and a program too)
    for (const [name, text] of [['large.md', 'words '], ['large.diff', '+one\n'], ['large.csv', `${'x'.repeat(1020)},b\n`], ['large.js', 'let a;\n']]) {
      const most = { md: 4, csv: 12 }[name.split('.')[1]] || 2, box = page.make('div'), it = p.run('x => new ShThing(x)')({ from: 'said:s-1:1:7', path: name });
      body.appendChild(box);
      o.answers[`${FILE(7, name)} bytes=0-${most * 1048576 - 1}`] = { status: 206, headers: { 'Content-Range': `bytes 0-${most * 1048576 - 1}/${20 * 1048576}` }, body: Buffer.from(text.repeat(Math.ceil(most * 1048576 / text.length)).slice(0, most * 1048576)) };
      await within(60000, p.run('shLook')(box, it, 'look'), name);
      has(say(one(box, name === 'large.csv' ? '.sh-tn' : '.sh-cut')), name === 'large.csv' ? '只读了前面一段' : '整个文件有 20.0 MB');
      box.remove();
    }
    o.clean();
  },
  // The figures of a chart, however they were given, and how they are drawn
  async figures() {
    process.env.TZ = 'America/Los_Angeles';  // (west of Greenwich, where the first of a month by its clock is still the one before)
    const o = open('#/'), { p, page, body } = o, read = x => { const c = p.run('shcRead')(x); return JSON.parse(JSON.stringify({ xs: c.xs, all: c.all.map(s => [s.name, s.v]), form: c.form })); };
    const want = { xs: ['Mon', 'Tue'], all: [['herons', [3, 5]], ['owls', [1, 2]]], form: 'columns' };
    for (const data of [
      [{ day: 'Mon', herons: 3, owls: 1 }, { day: 'Tue', herons: 5, owls: 2 }], [['day', 'herons', 'owls'], ['Mon', 3, 1], ['Tue', 5, 2]], { columns: ['day', 'herons', 'owls'], rows: [['Mon', 3, 1], ['Tue', 5, 2]] }, { day: ['Mon', 'Tue'], herons: [3, 5], owls: [1, 2] },
      'day,herons,owls\nMon,3,1\nTue,5,2', '| day | herons | owls |\n|---|---:|---:|\n| Mon | 3 | 1 |\n| Tue | 5 | 2 |', 'day\therons\towls\nMon\t3\t1\nTue\t5\t2', JSON.stringify([{ day: 'Mon', herons: 3, owls: 1 }, { day: 'Tue', herons: 5, owls: 2 }]), { result: [{ day: 'Mon', herons: 3, owls: 1 }, { day: 'Tue', herons: 5, owls: 2 }] },
    ]) assert.deepStrictEqual(read({ data }), want, JSON.stringify(data));
    const long = [['Mon', 'a', 3], ['Mon', 'b', 1], ['Tue', 'a', 5], ['Mon', 'a', 4]].map(([day, bird, n]) => ({ day, bird, n }));
    assert.deepStrictEqual(read({ data: long, x: 'day', y: 'n', by: 'bird' }).all, [['a', [7, 5]], ['b', [1, null]]], 'those of one place are added up');
    assert.deepStrictEqual(read({ data: long, x: 'day', y: ['n'], by: ['bird'], combine: 'max' }).all[0], ['a', [4, 5]]);
    assert.deepStrictEqual(read({ data: { a: 1, b: 2 } }).all, [['value', [1, 2]]]);
    assert.deepStrictEqual([read({ data: [{ d: '2026-11-02', n: '$1,200' }, { d: '2026-11-01', n: '3%' }] }).form, read({ data: [{ d: '2026-11-02', n: '$1,200' }, { d: '2026-11-01', n: '3%' }] }).all], ['line', [['n', [3, 1200]]]], 'days in their order');
    const many = read({ data: [Object.fromEntries([['x', 'all'], ...Array.from({ length: 8 }, (_, i) => [`c${i}`, i + 1])])], y: Array.from({ length: 8 }, (_, i) => `c${i}`) }), parts = read({ data: Array.from({ length: 12 }, (_, i) => ({ x: 'all', who: `w${i}`, n: i + 1 })), x: 'x', y: 'n', by: 'who' });
    // (more than can be told apart: the largest are drawn. The others are put together where it was said how, each figure of
    // them once, and else they are counted, and stand among the figures)
    assert.deepStrictEqual([many.all.length, parts.all.length, parts.all[7]], [8, 8, ['w4', [5]]]);
    const people = { data: Array.from({ length: 12 }, (_, i) => ({ x: 'all', who: `w${i}`, n: i + 1 })), x: 'x', y: 'n', by: 'who' }, whole = p.run('shcRead')(people);
    has(whole.note, '另有 4 项（w3、w2、w1 等）在「看数字」里'); assert.strictEqual(whole.whole.all.length, 12);
    assert.deepStrictEqual([['sum', '其余 5 项', 15], ['mean', '其余 5 项（平均）', 3], ['max', '其余 5 项（最大）', 5], ['min', '其余 5 项（最小）', 1]].map(([combine]) => read({ ...people, combine }).all[7]), [['其余 5 项', [15]], ['其余 5 项（平均）', [3]], ['其余 5 项（最大）', [5]], ['其余 5 项（最小）', [1]]]);
    const five = { data: Array.from({ length: 5 }, (_, i) => ({ k: `k${i}`, n: i })), form: 'bars', top: 3 }, warm = { data: [['city', 'temp'], ['A', 37], ['B', 32], ['C', 28], ['D', 30]], combine: 'mean', top: 2, form: 'bars' };
    assert.deepStrictEqual([read(five).xs, read({ ...five, combine: 'sum' }).xs, read(warm)], [['k4', 'k3', 'k2'], ['k4', 'k3', 'k2', '其余 2 项'], { xs: ['A', 'B', '其余 2 项（平均）'], all: [['temp', [37, 32, 29]]], form: 'bars' }]);
    // (figures that are a name are kept as they are written; a column that is asked for and is not there is said, and all that
    // are there are among the figures)
    assert.deepStrictEqual(read({ data: [['SKU', 'quantity'], ['011', 25], ['11', 5], ['0011', 40]] }), { xs: ['011', '11', '0011'], all: [['quantity', [25, 5, 40]]], form: 'columns' });
    assert.throws(() => read({ data: [['item', 'temp'], ['A', 5.1], ['B', 3.2]], x: 'item', y: 'cost' }), /没有「cost」这一列，有的是：item、temp/);
    // (one of a column is a name: so are they all. It stands under the figures, and is none of them)
    for (const data of [[['code', 'n'], ['001', 5], ['002', 7], ['3', 9]], [['n', 'code'], [5, '001'], [7, '002'], [9, '3']]]) assert.deepStrictEqual(read({ data }), { xs: ['001', '002', '3'], all: [['n', [5, 7, 9]]], form: 'columns' });
    // (written in both ways in one column: each as it can be read in one of them only. What may be either is left out, and said)
    const both = p.run('shcRead')({ data: [['shop', 'price'], ['A', '12,50'], ['B', '1.50'], ['C', '1,234'], ['D', '7']] });
    assert.deepStrictEqual([...both.all[0].v], [12.5, 1.5, null, 7]); has(both.note, '有 1 个数看不出逗号和点哪个是小数点（1,234），没有算进去');
    // (the same where each is given by its name; and where it cannot be told of any, that is why nothing is drawn)
    const each = p.run('shcRead')({ data: { A: '12,50', B: '1.50', C: '1,234', D: null } });
    assert.deepStrictEqual([[...each.xs], [...each.all[0].v]], [['A', 'B', 'C', 'D'], [12.5, 1.5, null, null]]); has(each.note, '（1,234），没有算进去');
    assert.throws(() => read({ data: [['shop', 'price'], ['A', '1,234'], ['B', '1.234']] }), /看不出逗号和点哪个是小数点（1,234、1\.234），没法画/);
    // (what is to be measured is not what stands along the bottom, though it looks like a name; where there is nothing else, the
    // rows stand there by their number. Blanks around a cell are no part of it)
    assert.deepStrictEqual(read({ data: [['qty', 'shop'], ['01', 'A'], ['15', 'B'], ['15', 'C']], y: 'qty' }), { xs: ['A', 'B', 'C'], all: [['qty', [1, 15, 15]]], form: 'columns' });
    assert.deepStrictEqual(read({ data: [['#', 'b'], [4, 2], [4, 3]], y: ['#', 'b'], form: 'columns' }), { xs: [1, 2], all: [['#', [4, 4]], ['b', [2, 3]]], form: 'columns' });
    assert.deepStrictEqual(read({ data: [['day', 'code', 'n'], ['2026-11-01', '  001', ' 5 '], ['2026-11-01', '  002', ' 7 '], ['2026-11-02', '  3', ' 9 ']] }).all, [['n', [12, 9]]]);
    // (a line where a line was asked for, also over words, in the order in which they were given)
    for (const form of ['line', 'sparks']) assert.deepStrictEqual(read({ data: [['step', 'n'], ['seen', 90], ['opened', 40], ['bought', 5], ['again', 7]], form }), { xs: ['seen', 'opened', 'bought', 'again'], all: [['n', [90, 40, 5, 7]]], form });
    const nine = p.run('shcRead')({ data: [['week', ...Array.from({ length: 9 }, (_, i) => `R${i + 1}`)], ['W1', 1, 2, 3, 4, 5, 6, 7, 8, 9], ['W2', 2, 3, 4, 5, 6, 7, 8, 9, 10]] });
    assert.deepStrictEqual([nine.all.length, p.run('shcTable')(nine)[0].length], [8, 10]); has(nine.note, '另有 1 项（R1）');
    // (a month is that month, wherever one is)
    const months = p.run('shcRead')({ data: [['month', 'cost'], ['2026-01', 30], ['2026-02', 39], ['2026-03', 33]] });
    assert.deepStrictEqual(JSON.parse(JSON.stringify([p.run('shcTable')(months).slice(1).map(r => [r[0], r[1]].map(String)), months.xs.map(p.run('shcWhen')(months, true))])), [[['2026-01', '30'], ['2026-02', '39'], ['2026-03', '33']], ['2026/1', '2026/2', '2026/3']]);
    for (const data of ['', [], [{ a: 'x' }], null, 7]) assert.throws(() => read({ data }), /没有可以画的数字/);
    // drawn: a line each, or a bar for each figure, and none for what is not there
    const draw = x => { const el = page.make('div'); body.appendChild(el); p.run('shChart')(el, p.run('shcRead')(x)); o.clean(); return el; }, paths = (el, line) => el.querySelectorAll('path').filter(x => (x.attrs.class === 'l') === line).map(x => x.attrs.d);
    const data = [{ [`day ${MARK}`]: `Mon ${MARK}`, [`herons ${MARK}`]: 3, owls: 1 }, { [`day ${MARK}`]: 'Tue', [`herons ${MARK}`]: 5, owls: null }];
    const el = draw({ data });
    assert.deepStrictEqual([texts(el, '.shc-names span'), paths(el, false).length], [[`herons ${MARK}`, 'owls'], 3]);
    // (of a whole, what has no figure is none of it, and says so; a line goes from word to word)
    assert.deepStrictEqual(texts(draw({ data: [['part', 'n'], ['a', 3], ['b', null], ['c', 1], ['d', 0]], form: 'share' }), '.shc-names span'), ['a 75%', 'c 25%', 'b 没有数', 'd 0%']);
    assert.strictEqual(paths(draw({ data: { seen: 90, opened: 40, bought: 5 }, form: 'line' }), true).length, 1);
    // (what is taken away stands on the other side of nought from what comes in, also where they are stacked)
    for (const form of ['bars', 'columns']) assert.strictEqual(paths(draw({ data: [{ x: 'a', in: 10, out: -4 }, { x: 'b', in: 15, out: -2 }], combine: 'sum', form }), false).length, 4, form);
    // (on a scale of powers: two of them within or none, a bar for every figure that has one, and none for what is not above 0)
    const words = 'x,n\n1,2\n2,4\n3,8';
    assert.deepStrictEqual([paths(draw({ data: words, log: true }), true).length, texts(draw({ data: words, log: true }), 'text.t').slice(0, 2), texts(draw({ data: 'x,n\n1,1\n2,1000', log: true }), 'text.t').slice(0, 4)], [1, ['2', '5'], ['1', '10', '100', '1000']]);
    for (const form of ['bars', 'columns']) {
      const high = paths(draw({ data: { a: 10, b: 1000, c: 100, d: 0, e: -5 }, form, log: true }), false).map(d => (form === 'bars' ? /^M[\d.]+ [\d.]+h([\d.]+)a/ : /v-([\d.]+)a/).exec(d)).map(m => +m[1] + 3);
      assert.strictEqual(high.length, 3, form);
      high.sort((x, y) => x - y);
      assert(Math.abs(high[1] / high[0] - 2) < .1 && Math.abs(high[2] / high[0] - 3) < .1, `${form}: ${high}`);
    }
    // (a marked day: its name stands above the figures, after its line as far as the next one, or before it where there is more room)
    const days = Array.from({ length: 20 }, (_, i) => ({ day: `2026-11-${String(i + 1).padStart(2, '0')}`, n: i % 7 })), marks = [['2026-11-20', 'the very last of them'], ['2026-11-03', `one ${MARK}`], ['2026-11-04', 'cut before the last']].map(([at, label]) => ({ at, label }));
    const marked = draw({ data: days, marks }), at = marked.querySelectorAll('line.m').map(x => +x.attrs.x1), names = marked.querySelectorAll('g text'), highest = Math.min(...paths(marked, true)[0].match(/[ML][\d.]+ [\d.]+/g).map(x => +x.split(' ')[1]));
    assert.deepStrictEqual([at.length, names.map(x => x.attrs['text-anchor'] || ''), marked.querySelectorAll('g title').map(x => x.textContent)], [3, ['end', '', 'end'], [`one ${MARK}`, 'cut before the last', 'the very last of them']]);
    assert(names[0].textContent.endsWith('…') && names[2].textContent === 'the very last of them' && +names[2].attrs.x < at[2] && names.every(x => +x.attrs.y < highest - 4), JSON.stringify(names.map(x => [x.textContent, x.attrs])) + highest);
    for (const log of [false, true]) for (const form of ['bars', 'columns', 'share', 'line', 'sparks']) for (const d of [data, { a: 0, b: 0 }, words, [{ day: '2026-11-01', n: 5 }]]) { const x = draw({ data: d, form, log }); assert(![...x.inside()].some(y => /NaN|undefined|Infinity/.test(JSON.stringify(y.attrs))), `${form} ${log} ${JSON.stringify(d)}`); }
  },
};
const CHECK = {
  // (tests/kept.rs says what was said and done in it)
  async claude(o) {
    const { p, body } = o, of = (...a) => placeOf(o, ...a), one = (el, s) => { const l = el.querySelectorAll(s); assert.strictEqual(l.length, 1, `${l.length} of ${s} in ${say(el).slice(0, 200)}`); return l[0]; }, texts = (el, s) => el.querySelectorAll(s).map(say);
    // words: a picture by leave of the message that names it, code in its language, a table, a change, a drawing
    const pic = one(of('media', 'out/pic.png'), 'a.pic');
    assert(/^\/api\/shown\?kept=[\w-]+&seg=1&n=\d+&path=out%2Fpic\.png$/.test(pic.href), pic.href);
    assert.strictEqual(one(pic, 'img').alt, `a ${MARK}`);
    assert.deepStrictEqual([say(one(of('fence', 'python'), '.sh-lang')), one(of('fence', 'python'), 'pre').textContent, one(of('fence', 'python'), 'pre').querySelectorAll('.hljs-string').length > 0], ['python', `print("${MARK}")`, true]);
    const table = of('fence', 'csv');
    assert.deepStrictEqual([texts(table, 'thead button'), table.querySelectorAll('tbody tr').map(r => r.cells.map(say))], [['name', 'count'], [['1', `heron ${MARK}`, '12'], ['2', 'owl', '3']]]);
    assert.deepStrictEqual(of('fence', 'diff').querySelectorAll('pre span').map(x => [x.attrs.class, x.textContent]), [['h', '@@ -1 +1 @@'], ['d', `-old ${MARK}`], ['a', '+new']]);
    assert.strictEqual(one(of('fence', 'unheard-of'), 'pre').textContent, `as it is ${MARK}`);
    has(decodeURIComponent(one(of('fence', 'svg'), 'img').src), 'data:image/svg+xml', '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20">', MARK);
    // the steps: a command with what the terminal showed and what it changed; one that failed
    const ls = of('step', 'Bash');
    assert.deepStrictEqual([one(ls, '.x-r').textContent, one(ls, '.st-out').textContent, say(one(ls, '.st-file em')), say(one(ls, '.st-file .q'))], ['FAILED', `FAILED ${MARK}\nsecond line`, '新建', '+1']);
    const bad = of('step', 'Bash', 1);
    assert.deepStrictEqual([one(bad, '.st-out.bad').textContent, say(one(bad, '.st-end'))], [`no such thing ${MARK}`, '退出码 3']);
    // a change by its own account of it; a file written; a part of one read, from its line on
    const edit = of('step', 'Edit');
    assert.deepStrictEqual([one(edit, 'a.mf').dataset.f, say(one(edit, '.st-file .q')), texts(edit, 'pre .a')], [`${t.proj}/notes.md`, '+2−1', [`+now ${MARK}`, '+and more']]);
    has(say(of('step', 'Write')), '写入', 'new.py', MARK);
    const read = of('step', 'Read');
    assert.deepStrictEqual([one(read, 'a.mf').dataset.l, say(one(read, '.st-file .q')), one(read, 'pre').textContent], ['4', '4–5 行，共 90 行', `four ${MARK}\nfive`]);
    // a search: what has an address of the net is a link, and nothing else is
    const found = of('step', 'WebSearch');
    assert.deepStrictEqual([found.querySelectorAll('li a').map(a => [say(a), a.attrs.href]), texts(found, 'li')[1]], [[[`Heron ${MARK}`, 'https://found.example/heron']], 'No address']);
    assert.deepStrictEqual(of('step', 'TodoWrite').querySelectorAll('li').map(l => [l.attrs.class, say(l)]), [['done', `tidy ${MARK}`], ['on', 'draw'], ['', 'write']]);
    assert.deepStrictEqual([texts(of('step', 'AskUserQuestion'), 'li.on'), texts(of('step', 'AskUserQuestion'), 'li')], [[`Day ${MARK}`], [`Day ${MARK}`, 'Week']]);
    // a tool nobody here knows: its names and values, and what came of it
    assert.deepStrictEqual(texts(of('step', 'mcp__notes__lookup'), '.st-row span').filter(x => /^(term|limit|filters)$/.test(x)), ['term', 'limit', 'filters']);
    has(of('step', 'mcp__notes__lookup').textContent, '"tags"', '"hits"');
    // a chart: its names, a line each, its days along the bottom; pressed, its figures (a day as it was written)
    const chart = of('step', 'mcp__easel__chart');
    assert.deepStrictEqual([say(one(chart, '.sh-h b')), texts(chart, '.shc-names span'), chart.querySelectorAll('path.l').length, texts(chart, 'text.t').slice(-2)], [`Seen ${MARK}`, ['herons', 'owls'], 2, ['11/1', '11/2']]);
    await o.press(one(chart, '[data-sh="figures"]'));
    assert.deepStrictEqual(chart.querySelectorAll('tbody tr').map(r => r.cells.slice(1).map(say)), [['2026-11-01', '3', '1'], ['2026-11-02', '5', '2']]);
    // what a tool drew: in a frame of its own that is given nothing but its scripts and its forms
    const widget = of('step', 'mcp__visualize__show_widget');
    frames(o, one(widget, 'iframe'), '<p>in its frame</p>');
    assert.strictEqual(say(one(widget, '.sh-h b')), 'bird flow');
    // a page put on claude.ai: its address, and the page itself beside the conversation
    const page = of('step', 'Artifact');
    assert.deepStrictEqual(page.querySelectorAll('a[href]').map(a => a.attrs.href), ['https://claude.ai/artifacts/made-up']);
    await o.press(one(page, '[data-sh="look"]'));
    if (asks.length) return;
    const panel = o.all('#shv')[0];
    assert(panel, 'no panel');
    frames(o, one(panel, 'iframe'), `<title>Costs ${MARK}</title>`);
    // a file named in the words, opened in its place; back to the page before it, and shut by Escape
    const link = body.querySelectorAll('a.mf').find(a => a.dataset.f === 'notes.md');
    assert.strictEqual(link.dataset.l, '2');
    await o.press(link);
    if (asks.length) return;
    assert.deepStrictEqual([say(one(o.all('#shv')[0], '.shv-n b')), say(one(o.all('#shv')[0], '.fl-md .md'))], ['notes.md', '笔记']);
    o.page.fire('keydown', body, { key: 'Escape' });
    assert.strictEqual(o.all('#shv').length, 0, 'Escape shuts it');
    // one in a folder the system guards is read once that is asked for: by looking alone no window of the system comes up
    await o.press(body.querySelectorAll('a.mf').find(a => a.dataset.f === '~/Documents/plan.csv'));
    if (asks.length) return;
    has(say(o.one('#shvB')), '读这个文件');
    assert.strictEqual(o.all('#shvB table').length, 0);
    await o.press('#shvB [data-shv="ok"]');
    if (asks.length) return;
    assert.deepStrictEqual(o.all('#shvB tbody tr').map(r => r.cells.map(say)), [['1', 'Mon', '3']]);
    o.page.fire('keydown', body, { key: 'Escape' });
    o.clean();
    // what is drawn stays as it is when the conversation is written again, and when it goes on
    const drawn = o.all('x-show'), frame_ = one(widget, 'iframe');
    p.run(`(() => { const pg = kPage(${JSON.stringify(t.kept.id)}); pg.items = [...pg.items, { who: 'user', text: 'and one more', seg: 1, n: 99, at: '2026-11-19T10:09:00Z' }]; pg.sig = 'more'; kChatPaint(kOf(route.kept)); })()`);
    await o.quiet();
    assert(say(o.one('#convo')).includes('and one more'));
    assert.deepStrictEqual(o.all('x-show').map(e => drawn.indexOf(e)), drawn.map((_, i) => i), 'every place is the one it was');
    assert(frame_.isConnected && one(of('step', 'mcp__visualize__show_widget'), 'iframe') === frame_);
  },
  async codex(o) {
    const { p, body, said } = o, of = (...a) => placeOf(o, ...a), one = (el, s) => { const l = el.querySelectorAll(s); assert.strictEqual(l.length, 1, `${l.length} of ${s} in ${say(el).slice(0, 200)}`); return l[0]; }, texts = (el, s) => el.querySelectorAll(s).map(say);
    // the page its mark names, with what lies beside it put into it: it can ask for nothing itself
    const place = of('mark', 'visualize'), f = one(place, 'iframe'), inner = frames(o, f, `<title>Costs ${MARK}</title>`);
    assert.strictEqual(say(one(place, '.sh-h b')), `Costs ${MARK}`);
    assert.deepStrictEqual([inner.match(/<img src="data:image\/png;base64,/g).length, inner.match(/url\(data:image\/png;base64,/g).length, inner.match(/<script src="data:text\/javascript;base64,/g).length, /img\/ground|draw\.js/.test(inner)], [1, 1, 1, false]);
    // what it may say: only itself, and what opens, saves, copies or writes only once it was pressed
    const tells = (m, from) => o.tells(f, m, from), WRITTEN = 'https://written.example/a';
    tells({ shown: 'link', url: WRITTEN }); tells({ shown: 'link', url: WRITTEN, pressed: true }, { name: 'another window' }); tells({ shown: 'link', url: 'javascript:alert(1)', pressed: true }); tells({ shown: 'constructor', pressed: true }); tells({ shown: 'save', name: 'a', bytes: new ArrayBuffer(1) }); tells({ shown: 'note', text: 'x' });
    assert.deepStrictEqual(said, [], 'nothing without a press, from another, or of another kind');
    tells({ shown: 'link', url: WRITTEN, pressed: true });
    assert.deepStrictEqual(said.splice(0), [['open', WRITTEN, '_blank', 'noopener,noreferrer']], 'an address that stands in what the agent wrote');
    tells({ shown: 'link', url: `${WRITTEN}?q=read`, pressed: true });
    assert.deepStrictEqual([said.length, say(one(place, '.sh-go code'))], [0, `${WRITTEN}?q=read`], 'one the page put together is asked about');
    await o.press(place.querySelectorAll('.sh-go button')[1]);
    assert.deepStrictEqual([said.length, place.querySelectorAll('.sh-go').length], [0, 0]);
    tells({ shown: 'link', url: `${WRITTEN}?q=${MARK}`, pressed: true });
    o.clean();
    await o.press(place.querySelectorAll('.sh-go button')[0]);
    assert.deepStrictEqual(said.splice(0), [['open', `${WRITTEN}?q=${MARK}`, '_blank', 'noopener,noreferrer']]);
    // its height, within bounds; one that grows by itself for ever is let stand
    tells({ shown: 'high', high: 1e9 }); assert.strictEqual(f.style.height, '10000px');
    tells({ shown: 'high', high: 200 }); assert.strictEqual(f.style.height, '200px');
    // (one measured before the page had its width waits for the right one)
    f.clientWidth = 700;
    tells({ shown: 'high', high: 1314, wide: 0 }); tells({ shown: 'high', high: 1200, wide: 320 }); assert.strictEqual(f.style.height, '200px');
    tells({ shown: 'high', high: 190, wide: 700 }); assert.strictEqual(f.style.height, '190px');
    for (let i = 0; i < 90; i++) tells({ shown: 'high', high: 200 + i * 10 });
    assert(parseInt(f.style.height, 10) < 600, f.style.height);
    // what Codex's program did, step for step in its own account
    const ran = of('step', 'exec');
    assert.deepStrictEqual([say(one(ran, '.st-end')), texts(ran, '.st-file em'), texts(ran, '.st-file .q').slice(0, 2)], ['退出码 1014 s', ['新建'], ['+1−1', '+1']]);
    has(ran.textContent, `cargo test ${MARK}`, `1 failed ${MARK}`, `+new ${MARK}`, `+made ${MARK}`, `notes · ${MARK}`, `found ${MARK}`, 'a-model', '它写的程序');
    assert.strictEqual(one(of('media', `${t.proj}/out/pic.png`), 'a.pic').title, `${t.proj}/out/pic.png`);
    assert.deepStrictEqual(texts(of('step', 'update_plan'), 'li.done'), [`test ${MARK}`]);
    // what it says it did, and what it offers
    const note = of('dir', 'code-comment'), at = one(note, 'a.mf');
    assert.deepStrictEqual([say(one(note, 'em')), say(one(note, '.st-md')), at.dataset.f, at.dataset.l, say(at)], ['P1', `Twice over ${MARK.replace(/"/g, '')}`, `${t.proj}/src/lib.rs`, '4', 'lib.rs:4–6']);
    assert.deepStrictEqual([say(of('dir', 'git-commit')), say(of('dir', 'git-create-pr')), one(of('dir', 'git-create-pr'), 'a').attrs.href], ['已提交', '已开 PRlimits看草稿', 'https://written.example/pull/1']);
    assert.deepStrictEqual([one(of('dir', 'created-thread'), 'a').attrs.href, one(of('dir', 'browser-complete'), 'a').attrs.href], ['#/k/s-other', 'https://written.example/b']);
    const next = one(of('dir', 'codex-followup'), 'button');
    assert.strictEqual(say(next), 'Go on');
    await o.press(next);
    const field = body.querySelectorAll('textarea').find(x => x.value);
    assert(field && field.value === `Make it smooth ${MARK.replace(/"/g, '')}`, 'the words stand in the reply, not sent');
  },
};
run(SCENES);
