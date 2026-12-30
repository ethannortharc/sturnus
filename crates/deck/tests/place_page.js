// A workspace's page, a project's and a session's as the person goes from one to the next (docs/design/briefs/74-space-project-session.md),
// over the whole page as a browser loads it (whole_page.js) and what a deck answers for the world that tests/sessions.rs
// makes (`joined_up`). For tests/sessions.rs, one scene a run.
//
// stdin: {"root": the repository, "scene": which, "phone": on a phone, and of the world: "state": the deck's state, "desk"
//         and "matter": {shop, tools, minutes}: its answers for the record, "ids": sessions, "mids": projects, "keys":
//         repositories; "unread": the state's projects before git was asked of them, "away": the page of the session put
//         away, "board": the discussion of the tools, "merged": {state, desk, matter} once tools were made one with shop}
// stdout: "ok", or it ends with what was not so
'use strict';

const assert = require('assert');
const t = JSON.parse(require('fs').readFileSync(0, 'utf8')), { ids, mids, keys, phone } = t;
const frame = require('./whole_page.js')({ root: t.root, plugins: ['overlap', 'todo'] });
const SPACE = Object.fromEntries(t.state.spaces.map(s => [s.name, s.id]));
const at = { ws: `#/w/${SPACE.ws}`, other: `#/w/${SPACE.other}`, shop: `#/m/${mids.shop}`, tools: `#/m/${mids.tools}`, minutes: `#/m/${mids.minutes}`, blank: `#/p/${keys.blank}`, scratch: `#/p/${keys.scratch}`, ...Object.fromEntries(Object.entries(ids).map(([k, v]) => ['s_' + k, `#/k/${v}`])) };

// The page at HASH, as the person sees it: `see(selector)` the texts of what is there, `one` the only one there is.
function open(hash, held) {
  const p = frame(!!phone, hash, { keeps: true, held }), page = p.real({ view: '', ks: '', crumbs: '', toasts: '', rail: '', side: '', conn: '<span></span>' }, true), { body } = page;
  // (the stylesheet hides the wide window's line on a phone's page of a session: it cannot have the keyboard there)
  const El = Object.getPrototypeOf(body), shown = El.getClientRects;
  El.getClientRects = function () { return this.closest('.ph-sess .reply, .ph-sess .chat-say') ? [] : shown.call(this); };
  // (nothing of a title is markup, nor a value the page did not mean to write)
  const clean = () => { for (const id of ['view', 'ks']) { const h = body.querySelector('#' + id).innerHTML; for (const raw of ['<img src=x', '<b>1</b>', 'undefined', 'NaN', '[object']) assert(!h.includes(raw), `${raw} in #${id}: ${h.slice(Math.max(0, h.indexOf(raw) - 200), h.indexOf(raw) + 100)}`); } };
  const all = s => body.querySelectorAll('#view')[0].querySelectorAll(s);
  const o = {
    p, page, body, all, clean, see: s => all(s).map(e => e.textContent.replace(/\s+/g, ' ').trim()), hrefs: s => all(s).map(e => e.attrs.href),
    one: s => { const l = all(s); assert.strictEqual(l.length, 1, `${l.length} of ${s}`); return l[0]; },
    hash: () => p.world.location.hash,
    // (a press of the mouse on EL, the only one of a selector, in the order of a browser's events: down, up, the click, and
    // then what the page had put off until the mouse was let go. What the browser does with a link is to go there, unless one is there)
    press: async s => {
      const el = typeof s === 'string' ? o.one(s) : s, a = el.closest('a');
      let held = false;
      page.fire('pointerdown', el, { pointerType: 'mouse', button: 0 });
      p.up(el, () => page.fire('click', el, { detail: 1, preventDefault() { held = true; } }));
      if (a && !held && a.attrs.href && a.attrs.href !== o.hash()) await o.go(a.attrs.href);
      await p.quiet(); clean();
    },
    go: async to => { p.run(`location.hash = ${JSON.stringify(to)}`); p.tell('hashchange', {}); await o.answer(); },
    // (what the deck is asked for the project that is open, and for the desk's cards; its state is what it was)
    answer: async () => {
      await p.quiet();
      while (p.waiting('/api/state')) await p.answer('/api/state', null, 0, 304);
      while (p.waiting('/api/desk')) await p.answer('/api/desk', t.desk);
      while (p.waiting('/api/matter')) { const id = p.urls('/api/matter')[0].match(/id=([^&]+)/)[1], name = Object.keys(mids).find(k => mids[k] === id); await (name ? p.answer('/api/matter', t.matter[name]) : p.answer('/api/matter', { error: 'no such page' }, 0, 404)); }
      p.run('render()'); await p.quiet(); clean();
    },
  };
  return o;
}
async function opened(hash) {
  const o = open(hash);
  o.p.state(t.state);
  await o.answer();
  return o;
}
// (the line of where one is: each part's name, and where it leads; the last is the page's own)
const NO = { ok: false, msg: 'busy' };
// (the one that asked the person is at rest)
function atRest(state) {
  Object.assign(state.sessions[0], { state: 'idle', cc_status: 'idle', prompting: false });
  state.kept.find(k => k.id === ids.till).state = 'idle';
  return state;
}
// (that session stopped, or run by another row since)
function runBy(row) {
  const state = structuredClone(t.state), k = state.kept.find(x => x.id === ids.till);
  if (row) state.sessions[0].id = k.live = row; else { state.sessions = state.sessions.filter(s => s.kept !== ids.till); Object.assign(k, { live: null, state: 'stopped' }); }
  return state;
}
// (the page drawn anew all the same: at the other width and back, in the other language and back)
async function anew(o, each) {
  for (const small of [!phone, phone]) { o.p.turn(small); await o.answer(); each(small ? 'narrow' : 'wide'); }
  for (const x of ['en', 'zh']) { await tongue(o, x); each(x); }
}
// (the page in the other language)
async function tongue(o, x) { o.p.world.said = x; const b = o.page.make('button'); b.setAttribute('data-lang-set', x); o.page.fire('click', b); await o.answer(); }
// (the page read anew by the browser: all that the next one has of this one is what it put by, HELD)
async function reload(o, held) {
  o.p.tell('pagehide', {});
  const next = open(o.hash(), held);
  await next.p.quiet();
  assert.deepStrictEqual(held, {}, 'used up');
  next.p.run('load()'); await next.p.quiet();
  await next.p.answer('/api/state', t.state); await next.answer();
  return next;
}
// (the line at the bottom of the page OF gives: whom it is for and what is in it, whether it says that there is more, another
// picked for it, and what is in it sent, with ANSWER for it)
const theLine = of => ({
  line: () => [of().p.run('dkLineTo()'), of().one('#dkSay').value], also: () => { const b = of().one('#dkAlso'); return b.hidden ? '' : b.textContent; },
  pick: async id => { await of().press('#dkTo'); await of().press(`[data-dk-to="${id}"]`); },
  say: async answer => { of().page.fire('submit', of().one('#dkLine')); const { id, text } = await of().p.answer('say', answer); return [id, text]; },
});
// (what goes on changes: that session is at rest, then asks again)
function moving(p) {
  const next = atRest(structuredClone(t.state));
  let n = 0;
  return () => p.state(n++ % 2 ? t.state : next);
}
const way = o => o.all('.kw .kw-p').map(e => { const a = e.querySelector('.kw-a'), h = e.querySelector('h1'); return [(a ? a.querySelector('span') || a : h).textContent.trim(), a ? a.attrs.href || '' : 'here']; });
const TILL = 'The till <img src=x onerror=alert(1)>', TOOLS = 'Tools <b>1</b>';

const SCENES = {
  // A workspace's page: a row for each project, the one that waits for the person first said so; pulled open for its
  // sessions; what is on no project at the end; a repository no session has worked on is one of them, not every folder
  async space() {
    const o = await opened(at.ws);
    if (phone) {
      assert.deepStrictEqual(o.hrefs('.ph-back'), ['#/']);
      assert.deepStrictEqual(o.see('.ph-tabs a'), ['项目', '任务', '讨论', '目录']);
      const rows = o.all('.ph-list')[0].querySelectorAll('a.ph-row');
      assert.deepStrictEqual(rows.map(a => a.attrs.href), [at.shop, at.minutes]);
      assert(rows[0].textContent.includes('等你'), rows[0].textContent);
      assert.deepStrictEqual(o.all('.ph-list')[1].querySelectorAll('a.ph-row').map(a => a.attrs.href), [at.s_alone, at.s_aside]);
      // (those at rest behind one row, brought out by it)
      await o.press('[data-plstill]');
      assert.deepStrictEqual(o.all('.ph-list')[0].querySelectorAll('a.ph-row').map(a => a.attrs.href), [at.shop, at.minutes, at.blank]);
      await o.press(rows[0]);
      return assert.strictEqual(o.hash(), at.shop);
    }
    assert.deepStrictEqual(way(o), [['ws', 'here']]);
    assert.deepStrictEqual(o.see('.ktabs a'), ['项目', '任务', '讨论', '目录']);
    const rows = () => o.all('.pl-r').map(r => [(r.querySelector('.pl-n b') || {}).textContent, r.classList.contains('open')]);
    assert.deepStrictEqual(rows(), [['shop', false], ['minutes', false], ['没归到项目的会话', false]]);
    assert.deepStrictEqual(o.hrefs('.pl-n a'), [at.shop, at.minutes]);
    // (what git says of the repository: its branch not merged, its file not committed)
    assert.deepStrictEqual(o.all('.pl-c')[0].querySelectorAll('em').map(e => e.textContent), ['1 个文件没提交', '1 个分支没合']);
    // (pulled open by its mark, and by a press anywhere on the line that is no way to somewhere; both fold it again)
    await o.press(o.all('.pl-r .ks-cv')[0]);
    assert.deepStrictEqual(rows()[0], ['shop', true]);
    const under = o.all('.pl-s').map(a => a.attrs.href);
    assert.deepStrictEqual(under.slice(1), [at.s_list, at.s_round]);
    assert(!under.includes(at.s_away), 'one put away is not listed');
    assert.strictEqual(o.see('.pl-s b')[1], TILL);
    await o.press(o.all('.pl-c')[0]);
    assert.deepStrictEqual(rows()[0], ['shop', false]);
    await o.press('[data-plstill]');
    assert.deepStrictEqual(o.hrefs('.pl-n a'), [at.shop, at.minutes, at.blank]);
    // (a session of it, by its mark on the line, without opening anything)
    await o.press(o.all('.pl-f').find(a => a.attrs.href === at.s_round));
    assert.strictEqual(o.hash(), at.s_round);
  },
  // From a session up to its project and its workspace, down again, and sideways to those beside it
  async session() {
    const o = await opened(at.s_round);
    if (phone) {
      assert.deepStrictEqual(o.all('.ph-back').map(a => [a.textContent, a.attrs.href]), [['ws', at.ws], ['shop', at.shop]]);
      await o.press(o.all('.ph-back')[1]);
      return assert.strictEqual(o.hash(), at.shop);
    }
    assert.deepStrictEqual(way(o), [['ws', at.ws], ['shop', at.shop], ['round it up', 'here']]);
    // (the other sessions of its project; the ways to a new one, and to all of them)
    await o.press('[data-plway=session]');
    let rows = o.all('.kw-l .kw-r');
    assert.deepStrictEqual([rows.length, rows.filter(a => a.classList.contains('on')).map(a => a.attrs.href)], [3, [at.s_round]]);
    assert.deepStrictEqual(o.hrefs('.kw-f'), [`#/new/${mids.shop}`, `${at.shop}/sessions`]);
    await o.press(rows.find(a => a.attrs.href === at.s_list));
    assert.strictEqual(o.hash(), at.s_list);
    assert.strictEqual(o.all('.kw-menu').length, 0, 'the list is shut on the page it led to');
    assert.strictEqual(way(o)[2][0], TILL);
    // (the project's own pages, and the other projects of the workspace)
    await o.press('[data-plway=project]');
    assert.deepStrictEqual(o.hrefs('.kw-ways a'), ['sessions', 'tasks', 'files', 'said', 'pack'].map(x => `${at.shop}/${x}`));
    rows = o.all('.kw-l .kw-r');
    assert.deepStrictEqual(rows.map(a => a.attrs.href), [at.shop, at.minutes, at.blank]);
    // (which project it is on is said there too: the list of them all, in the same place)
    await o.press('.kw-menu [data-kplace]');
    assert.strictEqual(o.all('.kplace-menu').length, 1);
    assert.deepStrictEqual(o.all('.kplace-menu [aria-checked="true"]').map(b => b.dataset.kplaceto), [mids.shop]);
    await o.press(o.body.querySelector('#view'));
    assert.strictEqual(o.all('.kplace-menu').length, 0, 'a press beside it shuts it');
    // (the row of the page one is on shuts the list: there is nowhere to go)
    await o.press('[data-plway=session]');
    await o.press('.kw-l .kw-r.on');
    assert.deepStrictEqual([o.all('.kw-menu').length, o.hash()], [0, at.s_list]);
    await o.press('[data-plway=space]');
    assert.deepStrictEqual(o.hrefs('.kw-l .kw-r'), [at.ws, at.other]);
    await o.press(o.all('.kw-l .kw-r')[1]);
    assert.strictEqual(o.hash(), at.other);
    assert.deepStrictEqual(way(o), [['other', 'here']]);
    // (one on no project says so, and is offered one)
    await o.go(at.s_alone);
    assert.deepStrictEqual(way(o), [['ws', at.ws], ['未归到项目', ''], ['a note to self', 'here']]);
    // (one in a folder that is no repository: the folder is its project)
    await o.go(at.s_talk);
    assert.deepStrictEqual(way(o), [['ws', at.ws], ['minutes', at.minutes], ['write up the talk', 'here']]);
  },
  // A project's pages under one head: what goes on in it, its sessions with those put away, its tasks, its record, its
  // discussion; the rest behind the three dots
  async project() {
    const o = await opened(at.shop);
    const tabs = phone ? '.ph-tabs a' : '.ktabs a', on = () => o.all(tabs + '.on').map(a => a.textContent.replace(/\d+$/, '').trim());
    if (phone) assert.deepStrictEqual(o.all('.ph-back').map(a => [a.textContent, a.attrs.href]), [['ws', at.ws]]);
    else assert.deepStrictEqual(way(o), [['ws', at.ws], ['shop', 'here']]);
    assert.deepStrictEqual([o.see('#pjHead h1'), on()], [['shop'], ['概览']]);
    assert.deepStrictEqual(o.hrefs(tabs).slice(0, 6), ['', '/sessions', '/tasks', '/files', '/said', '/pack'].map(x => at.shop + x));
    // (its first page: the sessions that go on, the one that asks first; what is changed and in no other place yet; what happened)
    const sess = o.all('#pjSess')[0].querySelectorAll('a').map(a => a.attrs.href).filter(h => h.startsWith('#/k/'));
    assert.deepStrictEqual(sess.slice(1), [at.s_list, at.s_round]);
    const code = o.one('#pjCode').textContent;
    assert(code.includes('till') && code.includes('Round up') && code.includes('1 个文件没提交') && code.includes('1 个提交没合'), code);
    // (who has its branch locked for a push, and where it is on the web; the worktree with nothing to tell of behind one line)
    assert(code.includes('main 被 till 锁着') && code.includes('a new <b>1</b>'), code);
    assert.deepStrictEqual(o.all('#pjCode h2 a').map(a => [a.attrs.href, a.textContent]), [['https://git.example/team/shop', 'git.example/team/shop']]);
    const works = () => o.one('#pjCode').querySelectorAll('.pj-w b').map(b => b.textContent);
    assert.deepStrictEqual(works(), ['till']);
    await o.press('[data-pj-works]');
    assert.deepStrictEqual(works(), ['till', 'done']);
    assert(o.one('#pjCode').textContent.includes('提交都在 main 里'));
    await o.press('[data-pj-works]');
    assert.deepStrictEqual(works(), ['till']);
    assert(o.one('#pjLate').textContent.includes('你说'), o.one('#pjLate').textContent);
    // (where it is to be found in the list beside the page)
    if (!phone) assert.deepStrictEqual(o.body.querySelector('#ks').querySelectorAll('.ks-ph.on .nm').map(e => e.textContent), ['shop']);
    await o.press(o.all(tabs).find(a => a.attrs.href === `${at.shop}/sessions`));
    assert.deepStrictEqual([o.hash(), on()], [`${at.shop}/sessions`, ['会话']]);
    const links = o.one('#pjList').querySelectorAll('a').map(a => a.attrs.href);
    for (const k of ['list', 'round', 'away']) assert(links.includes(at['s_' + k]), k);
    for (const [x, name, there] of [['tasks', '任务', '#dkBdC'], ['said', '记录', '#dkBody'], ['talk', '讨论', '#boardBox']]) {
      await o.go(`${at.shop}/${x}`);
      assert.deepStrictEqual([on(), o.all(there).length], [[name], 1], x);
    }
    // (a line to say something to it at the bottom, but where the discussion has a field of its own)
    assert.strictEqual(o.all('.dk.own').length, 1);
    await o.press('#pjHead [data-kmenu]');
    if (phone) assert.strictEqual(o.all('#pjHead .kmenu-list [data-dk-rename]').length, 1);
    else assert.deepStrictEqual(o.hrefs('#pjHead .kmenu-list a'), [`${at.shop}/talk`, `${at.shop}/material`, `${at.shop}/product`, `${at.shop}/team`, `#/sync/${mids.shop}`, `#/rules/p/${mids.shop}`]);
    // (one the person has named: that name everywhere)
    await o.go(at.tools);
    assert.deepStrictEqual(o.see('#pjHead h1'), [TOOLS]);
    // (its branch is called what would be markup, and is read as it is)
    assert(o.one('#pjCode').textContent.includes('都在 main<b>1</b> 里了'), o.one('#pjCode').textContent);
    if (phone) return;
    assert.deepStrictEqual(way(o), [['other', at.other], [TOOLS, 'here']]);
    // (B goes across to the desk; and from a page on that side back to where one was)
    const across = () => { o.page.active = o.page.body; o.page.fire('keydown', o.page.body, { key: 'b' }); return o.hash(); };
    assert.strictEqual(across(), '#/desk');
    await o.go('#/over');
    assert.strictEqual(across(), at.tools);
  },
  // The address a repository was known by leads to its project; one no session has worked on, and a folder, have a page
  // of their own, from which a session starts at their place
  async repo() {
    for (const [from, to] of [[`#/p/${keys.shop}`, at.shop], [`#/p/${keys.shop}/sessions`, `${at.shop}/sessions`], [`#/p/${keys.shop}/board`, `${at.shop}/talk`]]) {
      const o = await opened(from);
      assert.strictEqual(o.hash(), to, from);
      assert.deepStrictEqual(o.see('#pjHead h1'), ['shop']);
      if (from === `#/p/${keys.shop}`) break;  // (one frame a run: the others in the scene `led`)
    }
  },
  async led() {
    const o = await opened(at.ws);
    for (const [x, y] of [['/sessions', '/sessions'], ['/board', '/talk'], ['/tasks', '/tasks'], ['', '']]) { await o.go(`#/p/${keys.shop}${x}`); assert.strictEqual(o.hash(), at.shop + y); }
    await o.go(at.blank);
    assert.deepStrictEqual([o.hash(), o.see('#pjHead h1')], [at.blank, ['blank']]);
    assert(o.one('#pjNone').textContent.includes('还没有会话做过它'));
    if (phone) assert.deepStrictEqual(o.hrefs('.ph-back'), [at.ws]); else assert.deepStrictEqual(way(o), [['ws', at.ws], ['blank', 'here']]);
    // (a folder that is a project, though no repository, is come to in the same way)
    await o.go(`#/p/${keys.minutes}`);
    assert.deepStrictEqual([o.hash(), o.see('#pjHead h1')], [at.minutes, ['minutes']]);
    assert(o.one('#pjSess').querySelectorAll('a').some(a => a.attrs.href === at.s_talk));
    assert.strictEqual(o.one('#pjCode').hidden, true, 'a folder has no branches to tell of');
    // (one that by its name is none: what stands in it is on its page all the same)
    await o.go(at.scratch);
    assert.deepStrictEqual(o.see('#pjHead h1'), ['scratch']);
    assert.deepStrictEqual(o.one('#pjSess').querySelectorAll('a').map(a => a.attrs.href), [at.s_aside]);
    assert.strictEqual(o.one('#pjNone').hidden, true);
    if (phone) return;
    await o.press('#pjHead .kh-new');
    assert.strictEqual(o.hash(), `#/new/${keys.scratch}`);
    assert.deepStrictEqual([o.p.run('KN.dir'), o.p.run('KN.space'), o.one('#knCwd').value], ['+', SPACE.ws, t.state.projects[keys.scratch].path]);
    // (one there is none of)
    await o.go('#/p/p-000000000000');
    assert.deepStrictEqual(o.see('#pjHead h1'), ['没有这个项目']);
  },
  // An address of no project: its head says so with the way back, and nothing else stands there, on whichever of its pages;
  // from there to one that is, and all of it is there again
  async gone() {
    const o = open('#/m/m-0000000000');
    o.p.state(t.state);
    await o.p.quiet();
    // (an answer that the deck could not give is not one that there is none)
    await o.p.answer('/api/matter', { error: 'busy' }, 0, 500);
    assert(!o.one('#pjHead').textContent.includes('没有这个项目') && !o.all('.dk.pj.gone').length, o.one('#pjHead').textContent);
    o.p.run("dkLoadM('m-0000000000', true)");
    await o.answer();
    for (const x of ['', '/sessions', '/said', '/tasks', '/files', '/pack']) {
      if (x) await o.go('#/m/m-0000000000' + x);
      assert.deepStrictEqual([o.see('#pjHead h1'), o.all('.dk.pj.gone').length, o.hrefs('#pjHead a').pop()], [['没有这个项目'], 1, '#/'], x);
    }
    await o.go(at.shop);
    assert.deepStrictEqual([o.see('#pjHead h1'), o.all('.dk.pj.gone').length, o.one('#pjSess').hidden], [['shop'], 0, false]);
  },
  // What was not there for a moment, a folder on a disk that was taken off, a workspace, is there again with all that was on
  // its page, and with the words begun there
  async again() {
    const o = await opened(at.blank), { p, page } = o, lacks = f => { const s = structuredClone(t.state); f(s); return s; }, on = async s => { p.state(s); await o.answer(); return o.body.querySelector('#view').textContent; };
    const [none, project, space] = ['没有这个项目', lacks(s => { delete s.projects[keys.blank]; }), lacks(s => { s.spaces = s.spaces.filter(x => x.id !== SPACE.ws); })];
    assert((await on(project)).includes(none));
    assert(!(await on(t.state)).includes(none));
    assert.deepStrictEqual([o.see('h1'), o.see('#pjRepo').join('').includes('还没有会话做过它')], [['blank'], true]);
    await o.go(at.ws);
    assert((await on(space)).includes('没有这个工作区了'));
    assert(!(await on(t.state)).includes('没有这个工作区了') && o.hrefs('#spBody a').includes(at.shop), o.see('#spBody'));
    await o.go(`${at.shop}/talk`);
    while (p.waiting('/api/board')) await p.answer('/api/board', t.board);
    page.type(o.one('#bText'), 'begun');
    const away = lacks(s => { delete s.projects[keys.shop]; });
    for (let n = 0; n < 2; n++) {
      await on(away);
      assert.strictEqual(o.all('#bText').length, 0);
      await on(t.state);
      while (p.waiting('/api/board')) await p.answer('/api/board', t.board);
      assert.strictEqual(o.one('#bText').value, 'begun');
    }
  },
  // A session's row says what it does now, and what came last is told by itself, not by how many there are; the keyboard
  // stays on the way it is at when what stands about it is written anew; and an answer that comes when one has left is let go
  async rows() {
    atRest(t.state);
    const o = await opened(`${at.shop}/sessions`), { p, page } = o, next = structuredClone(t.state), row = () => { const a = o.all('#pjList a').find(x => x.attrs.href === at.s_till); return (a.closest('.wk-row') || a).textContent; };
    next.sessions[0].summary = 'counts it all again'; next.kept.find(k => k.id === ids.till).branch = 'fix-b';
    assert(!row().includes('counts it all again'));
    p.state(next); await o.answer();
    assert(row().includes('counts it all again') && (phone || row().includes('fix-b')), row());
    await o.go(at.shop);
    const files = name => { p.run(`flState('${mids.shop}').v = ${JSON.stringify({ id: mids.shop, items: [{ id: `f:${name}`, kind: 'file', name, at: Date.now() / 1000 }] })}; render()`); return o.one('#pjLate').textContent; };
    assert(files('first.pdf').includes('first.pdf') && files('second.pdf').includes('second.pdf'), o.one('#pjLate').textContent);
    await o.go(at.ws);
    const tab = o.all('.ktabs a, .ph-tabs a').find(a => a.attrs.href === `${at.ws}/folders`), more = structuredClone(t.state), its = more.spaces.find(s => s.id === SPACE.ws);
    tab.focus();
    its.places.push({ ...its.places[0], main: false, path: '/one/more', show: '/one/more' });
    its.name = 'the garden';
    p.state(more); await o.answer();
    assert.deepStrictEqual([page.active === tab, page.active.attrs.href, !!page.active.closest('.ktabs, .ph-tabs')], [false, `${at.ws}/folders`, true]);
    await o.go(`${at.tools}/talk`);
    await o.go(at.ws);
    while (p.waiting('/api/board')) await p.answer('/api/board', t.board);
    assert.strictEqual(o.hash(), at.ws);
  },
  // What is in sight stays where it is also when its list is put in another order, when what stands over it goes, and when
  // one comes back to it from what was picked in it. But for two seconds after a press the page stands still, for what it
  // brings out to be seen; and one that was too short for a moment is not pulled back from where the person went meanwhile
  async moved() {
    const BOX = '.pj-over, .kp-scroll, .ph-scroll, .dk-m, .kp-info', o = await opened(at.shop), { p, page } = o, frames = [], v = t.matter.shop;
    const box = (s = BOX) => o.all(s)[0], y = (e, s) => e.getBoundingClientRect().top - box(s).getBoundingClientRect().top, lay = () => page.lay(BOX);
    p.world.requestAnimationFrame = f => frames.push(f);
    const item = n => ({ ...v.said[0], n, at: v.said[0].at + n * 60, text: `said ${n}` }), said = (...more) => p.run(`DK.m['${mids.shop}'].v = ${JSON.stringify({ ...v, said: [...more.map(item), ...Array.from({ length: 30 }, (_, i) => item(-i))] })}; render()`);
    const things = n => { p.world.html = '<p>its things</p>'.repeat(n); p.run("stayPut($('#dkBrief'), () => { $('#dkBrief').innerHTML = html; })"); };
    said(); things(9); lay();
    const all = () => o.one('[data-pj-all]');
    box().scrollTop += y(all()) - 60;
    await o.press(all());
    const top = box().scrollTop;
    said(1);
    assert(top > 0 && y(o.one('#pjLate')) < 0, `${top}`);
    assert.strictEqual(box().scrollTop, top);
    p.run('pressed[1] -= 2000');
    said(2, 1);
    assert.strictEqual(box().scrollTop, top + 40);
    // (the last of the page, written in two goes)
    box().scrollTop = 1e6;
    const end = box().scrollTop, next = () => { for (const f of frames.splice(0)) f(); };
    next();
    things(5); things(9);
    assert(box().scrollTop < end); next();
    assert.strictEqual(box().scrollTop, end);
    things(5); box().scrollTop -= 30; things(9);
    const gone = box().scrollTop; next();
    assert.strictEqual(box().scrollTop, gone);
    // (the discussions of a workspace: the last of them is the first, once something is said there)
    const many = structuredClone(t.state), key = i => `p-${String(i).padStart(12, '0')}`;
    for (let i = 0; i < 18; i++) {
      many.projects[key(i)] = { ...many.projects[keys.shop], key: key(i), path: `${many.projects[keys.shop].path}-${i}` };
      many.boards[key(i)] = { key: key(i), name: `about ${i}`, unread: 0, calls: 0, last: { from: 'user', text: 'said', at: Date.now() / 1000 - 60 * i } };
    }
    p.state(many); await o.go(`${at.ws}/boards`); lay();
    const rows = () => o.all('#spBody .wk-row'), { href } = rows()[7].attrs, its = () => rows().find(a => a.attrs.href === href);
    box().scrollTop += y(its()) - 20;
    const later = structuredClone(many);
    later.boards[key(17)].last.at = Date.now() / 1000 + 60;
    assert.notStrictEqual(rows()[0].attrs.href, rows().pop().attrs.href);
    p.state(later); await o.answer();
    assert.deepStrictEqual([y(its()), rows().indexOf(its())], [20, 8]);
    // (the record on a phone, where the original stands under the tree: more was decided since by the time one goes back)
    if (phone) {
      await o.go(`${at.shop}/said`); lay();
      await o.press('[data-dk-node=settled]');
      const link = () => o.all('#dkTree a').filter(a => a.attrs.href.includes('/d/')).pop(), to = link().attrs.href;
      box().scrollTop += y(link()) - 20;
      await o.go(to);
      t.matter.shop = { ...v, settled: [...Array.from({ length: 4 }, (_, i) => ({ ...v.settled[0], id: `000000000${i}`, what: `another ${i}` })), ...v.settled] };
      p.run('dkLoadM(route.id, true)'); await o.answer();
      await o.go(`${at.shop}/said`);
      assert.deepStrictEqual([link().attrs.href, y(link())], [to, 20]);
      return;
    }
    // (beside a session: the question that stood at the top is answered)
    await o.go(at.s_till); lay();
    const info = '#kpInfo', mine = () => o.one(`${info} [data-td]`);
    box(info).scrollTop += y(mine(), info) - 20;
    assert.strictEqual(o.all(`${info} .need-box`).length, 1);
    p.state(atRest(structuredClone(t.state))); await o.answer();
    assert.deepStrictEqual([o.all(`${info} .need-box`).length, y(mine(), info)], [0, 20]);
  },
  // On the page where what was decided for the person is gone through, the one under the mouse is the one that is quoted,
  // though the list is another by the time the button is let go
  async aligned() {
    const o = await opened('#/align'), { p, page } = o;
    await o.press('[data-dk-th="a:dec"]');
    const b = o.all('[data-dk-over]')[0], what = b.closest('.dk-decr').querySelector('.w').textContent, { decided } = t.desk;
    p.down(b);
    p.run('dkLoad(true)');
    await p.answer('/api/desk', { ...t.desk, decided: [{ ...decided[0], id: '01eeabc002', what: 'another since' }, ...decided] });
    p.up(b, () => page.fire('click', b, { detail: 1 }));
    assert(what && o.one('#dkSay').value.includes(what), `${what}: ${o.one('#dkSay').value}`);
    p.run('render()');
    assert(o.see('.dk-decr .w').includes('another since'), o.see('.dk-decr .w'));
  },
  // What agents noted for a folder is still its project's once the folder is a repository, which has another key: on the
  // workspace's page, and on that of one no session has worked on
  async noted() {
    const o = await opened(`${at.ws}/tasks`), { p } = o, next = structuredClone(t.state), was = keys.minutes, key = 'p-123456789abc', said = () => o.see('#plNoted').join('');
    const task = (id, scope) => ({ id, scope, scope_name: 'minutes', title: `noted ${id}`, shown: 'todo', status: 'todo', sessions: [], links: [], at: Date.now() / 1000 });
    next.tasks = [task('t-00000001', was)];
    p.state(next); await o.answer();
    assert(said().includes('没做完的 1 件'), said());
    const { [was]: folder, ...rest } = next.projects;
    next.projects = { ...rest, [key]: { ...folder, key, git: true, was: [was] } };
    p.state(next); await o.answer();
    assert(said().includes('没做完的 1 件'), said());
    next.tasks.push(task('t-00000002', key));
    p.state(next); await o.answer();
    assert(said().includes('没做完的 2 件'), said());
    // (nor a repository whose folder has another name by now, by the case of its letters)
    const { [key]: before, ...others } = next.projects;
    next.projects = { ...others, 'p-ba9876543210': { ...before, key: 'p-ba9876543210', was: [was, key] } };
    p.state(next); await o.answer();
    assert(said().includes('没做完的 2 件'), said());
    next.tasks.push(task('t-00000003', next.projects[keys.blank].was[0]));
    p.state(next); await o.go(at.blank);
    assert(o.see('#pjNoted').join('').includes('noted t-00000003'), o.see('#pjNoted').join(''));
  },
  // The lists of the line by the keyboard: opened, gone through, left again with the keyboard where it was; and a name
  // typed to find one by, where there are many
  async keys() {
    const o = await opened(at.s_round), { page } = o, on = () => page.active.attrs.href || page.active.dataset.plway || page.active.id;
    o.one('[data-plway=session]').focus();
    page.key('Enter');
    assert.strictEqual(on(), at.s_round, 'on the one that is open');
    page.key('ArrowDown'); assert.strictEqual(on(), `#/new/${mids.shop}`);
    page.key('ArrowUp'); page.key('ArrowUp'); assert.strictEqual(on(), at.s_list);
    page.key('Escape');
    assert.deepStrictEqual([o.all('.kw-menu').length, on()], [0, 'session']);
    // (Escape left the page as it is: it shut the list, and nothing else)
    assert.strictEqual(o.hash(), at.s_round);
  },
  // Words begun stay where they are, and the keyboard in them, when the page is drawn anew under them by what goes on; and
  // they are there again, the caret where it was, on the page the window's width or the language makes of it
  async words() {
    const o = await opened(at.shop), { p, page } = o, moves = moving(p);
    for (const [to, field] of [[at.shop, '[data-td-in]'], [`${at.shop}/tasks`, '[data-td-in]'], [`${at.ws}/tasks`, '[data-td-in]'], [at.shop, '#dkSay'], [`${at.shop}/talk`, '#bText'], [`${at.blank}/board`, '#bText'], [`${at.ws}/folders`, '#spAddPath'], [at.s_round, '#kText']]) {
      await o.go(to);
      const el = o.one(field), is = say => assert.deepStrictEqual([o.one(field).value, page.active === o.one(field), page.active.selectionStart], ['begun!', true, 3], `${to} ${field}: ${say}`);
      page.type(el, 'begun');
      moves(); await o.answer();
      assert.deepStrictEqual([o.one(field) === el, page.active === el], [true, true], `${to} ${field}`);
      page.key('!'); el.setSelectionRange(3, 3);
      is('written on');
      await anew(o, is);
      page.type(o.one(field), '');
    }
  },
  // What is said in a discussion leaves the field as it goes, so that it goes once and what is written on is the next
  // thing said; what did not get there is back, before what was written since, on whichever page one is by then
  async said() {
    const o = await opened(`${at.shop}/talk`), { p, page } = o, send = words => { page.type(o.one('#bText'), words); page.fire('submit', o.one('#bComp')); };
    send('first');
    page.fire('submit', o.one('#bComp'));
    assert.deepStrictEqual([o.one('#bText').value, p.waiting('/api/board_post')], ['', 1]);
    page.type(o.one('#bText'), 'second');
    let sent = await p.answer('/api/board_post', { ok: true, msg: '' });
    assert.deepStrictEqual([sent.key, sent.text, o.one('#bText').value], [keys.shop, 'first', 'second']);
    send('second'); page.type(o.one('#bText'), 'third');
    await p.answer('/api/board_post', { ok: false, msg: 'busy' });
    assert.strictEqual(o.one('#bText').value, 'second\nthird');
    send('fourth');
    await o.go(at.ws);
    await p.answer('/api/board_post', { ok: false, msg: 'busy' });
    await o.go(`${at.shop}/talk`);
    assert.strictEqual(o.one('#bText').value, 'fourth');
    // (a line for the project itself, which is the desk's)
    await o.go(at.shop);
    assert.strictEqual(o.one('#dkSay').value, '');
  },
  // A phone's page of a session is one page while it runs, when it stops, and when it runs anew by another row: the words
  // begun in it are there, and so is the keyboard; what could not be sent is back in the field
  async running() {
    atRest(t.state);
    const o = await opened(at.s_till), { p, page } = o, shows = field => [o.all('#phText, #kText').map(e => [e.id, e.value]), page.active.id, field], rest = runBy(''), again = runBy('claude:C-9');
    page.type(o.one('#phText'), 'part one');
    const there = async (state, id, words) => { p.state(state); await o.answer(); assert.deepStrictEqual(shows(id), [[[id, words]], id, id]); };
    await there(rest, 'kText', 'part one');
    page.key(',');
    await there(rest, 'kText', 'part one,');
    await there(again, 'phText', 'part one,');
    assert.strictEqual(p.run('route.id'), 'claude:C-9');
    page.fire('submit', o.one('#phReply'));
    page.type(o.one('#phText'), 'part two');
    const sent = await p.answer('/api/say', { ok: false, msg: 'busy' });
    assert.deepStrictEqual([sent.id, sent.text, o.one('#phText').value], ['claude:C-9', 'part one,', 'part one,\npart two']);
    // (come to by the row that runs it, it is that session's page all the same; and it is there still when that row is
    // gone, and the page is drawn for another width)
    await o.go('#/s/claude:C-9/chat');
    o.one('#phText').focus();
    await there(rest, 'kText', 'part one,\npart two');
    p.state(again);
    await o.go('#/s/claude:C-9/chat');
    o.one('#phText').focus();
    await there(runBy('claude:C-12'), 'phText', 'part one,\npart two');
    for (const small of [false, true]) { p.turn(small); await o.answer(); assert(o.see('h1').includes('till'), `${small} ${o.see('h1, h2')}`); }
    assert.deepStrictEqual(shows('phText'), [[['phText', 'part one,\npart two']], 'phText', 'phText']);
  },
  // What is said to a session leaves its field as it goes, on whichever page and at whatever width. What did not get there
  // is back in the field its words are in by then, in the order it was said, before what was written since, the caret where
  // that is; and what a session was gone on with is not there to be said again
  async sent() {
    atRest(t.state);
    const o = await opened(at.s_till), { p, page } = o, all = () => o.all('#phText, #rText, #kText').map(e => e.value).join('|');
    let small = !!phone;
    const box = () => o.one(small ? '#phText, #kText' : '#rText, #kText'), write = words => page.type(box(), words), turn = async () => { p.turn(small = !small); await o.answer(); };
    const say = async words => { write(words); if (small) page.fire('submit', o.one('#phReply')); else await o.press('[data-act=say]'); assert.strictEqual(all().replace('|', ''), '', words); };
    for (const [nth, back] of [[1, 'two\nthree'], [0, 'one\nthree']]) {
      await say('one'); await say('two'); write('three');
      await p.answer('/api/say', NO, nth);
      assert.strictEqual(box().value, back);
      await p.answer('/api/say', NO);
      page.key('!');
      assert.deepStrictEqual([box().value, page.active === box()], ['one\ntwo\nthree!', true]);
    }
    for (const [words, then] of [['turned', turn], ['turned back', turn], ['stopped', async () => { p.state(runBy('')); await o.answer(); }]]) {
      write(''); await say(words); await then(); write('since');
      await p.answer('/api/say', NO);
      page.key('!');
      assert.deepStrictEqual([box().value, page.active === box(), new Set(all().split('|')).size], [`${words}\nsince!`, true, 1], words);
    }
    // (gone on with: refused, they are there again; taken, they are not, though the page is of one that runs by then)
    write('go on');
    const go = async v => { await o.press('[data-kresume=say]'); assert.strictEqual((await p.answer('/api/resume', v)).text, 'go on'); };
    await go(NO); await o.answer();
    assert.strictEqual(box().value, 'go on');
    await go({ ok: true });
    p.state(runBy('claude:C-9')); await o.answer();
    assert.deepStrictEqual([all().replace('|', ''), p.waiting('/api/say')], ['', 0]);
    // (a line written by a model for the person takes the place of what stood there, and not of what was written since)
    if (phone) return;
    for (const [since, is] of [['', 'theirs'], ['mine', 'mine\ntheirs']]) {
      write('before'); await o.press('[data-act=draft]'); if (since) write(since);
      await p.answer('/api/draft', { ok: true, draft: 'theirs' });
      for (let n = 0; n < 2; n++) { assert.strictEqual(box().value, is); await turn(); }
    }
  },
  // A session that is opened before the record knows it has the page of any other once it does, with the words begun there:
  // they are sent once, and its field is empty then
  async known() {
    const all = atRest(t.state), early = structuredClone(all), row = early.sessions[0];
    delete row.kept; early.kept = early.kept.filter(k => k.id !== ids.till);
    t.state = early;
    const o = await opened(`#/s/${encodeURIComponent(row.id)}/chat`), { p, page } = o, box = () => o.one(phone ? '#phText' : '#rText');
    assert.strictEqual(o.hash(), '#/s/claude%3AC-1/chat');
    page.type(box(), 'part');
    t.state = all; p.state(all); await o.answer();
    assert.deepStrictEqual([o.hash(), page.active === box(), o.hrefs(phone ? '#phHead a' : '#kpHead .kw a').includes(at.shop)], [`${at.s_till}/chat`, true, true]);
    page.key('!');
    if (phone) page.fire('submit', o.one('#phReply')); else await o.press('[data-act=say]');
    assert.deepStrictEqual([(await p.answer('/api/say', { ok: true })).text, o.all('#phText, #rText, #kText').map(e => e.value).join('')], ['part!', '']);
    // (as its terminal is up, that stays: only the words are for its lasting name by then)
    t.state = early; p.state(early);
    await o.go('#/s/claude%3AC-1/term');
    t.state = all; p.state(all); await o.answer();
    assert.strictEqual(o.hash(), '#/s/claude%3AC-1/term');
  },
  // What is begun in one discussion of a channel is that discussion's, as is what did not get there. One being begun keeps
  // its title and its opening words, each channel its own; and an answer that was asked for before it was there does not
  // take the person out of it
  async discussed() {
    const about = ids => ({ ...t.board, topics: ids.map(id => ({ id, title: `about ${id}`, members: [], max: 24, closed: false })) });
    let board = about(['A', 'B']);
    const o = await opened(`${at.tools}/talk`), { p, page } = o, field = (s, v) => { if (v !== undefined) page.type(o.one(s), v); return o.one(s).value; };
    const read = async () => { while (p.waiting('/api/board')) await p.answer('/api/board', board); }, to = async id => { await o.press(o.all('[data-btopic]').find(b => b.attrs['data-btopic'] === id)); await read(); };
    const post = async v => { page.fire('submit', o.one('#bComp')); const j = await p.answer('/api/board_post', v); await read(); return [j.key, j.topic, j.text]; };
    await read(); await to('A');
    field('#bText', 'for A');
    for (const small of [!phone, phone]) { p.turn(small); await o.answer(); await read(); assert.deepStrictEqual([p.run('BD.topic'), field('#bText')], ['A', 'for A']); }
    page.fire('submit', o.one('#bComp'));
    await to('B'); field('#bText', 'for B');
    await p.answer('/api/board_post', NO);
    assert.strictEqual(field('#bText'), 'for B');
    await to('A');
    assert.strictEqual(field('#bText'), 'for A');
    assert.deepStrictEqual(await post({ ok: true }), [keys.tools, 'A', 'for A']);
    // (one being begun)
    const begun = () => [field('#tfTitle'), field('#tfText')], begin = async (...words) => { await o.press('#bSide [data-bform]'); field('#tfTitle', words[0]); field('#tfText', words[1]); };
    await begin('compilers', 'which?');
    for (const small of [!phone, phone]) { p.turn(small); await o.answer(); await read(); assert.deepStrictEqual(begun(), ['compilers', 'which?']); }
    await o.press('[data-tfgo]');
    await o.go(`${at.shop}/talk`); await read();
    await begin('paint', 'what colour?');
    assert.deepStrictEqual([(await p.answer('/api/topic_new', { ok: true, topic: 'C' })).title, begun(), p.run('BD.topic')], ['compilers', ['paint', 'what colour?'], '']);
    // (there: its own form is empty, and the answer from before it was there comes last)
    board = about(['A', 'B', 'C']);
    await o.go(`${at.tools}/talk`); await read();
    await begin('locks', ''); p.run('BD.at = 0; render()');
    const before = board, asked = p.waiting('/api/board');
    await o.press('[data-tfgo]');
    await p.answer('/api/topic_new', { ok: true, topic: 'D' });
    board = about(['A', 'B', 'C', 'D']);
    assert(asked > 0 && p.waiting('/api/board') > asked && p.run('BD.topic') === 'D');
    while (p.waiting('/api/board') > asked) await p.answer('/api/board', board, asked);
    field('#bText', 'for D');
    while (p.waiting('/api/board')) await p.answer('/api/board', before);
    assert.deepStrictEqual([p.run('BD.topic'), o.see('#bHead b'), field('#bText'), await post({ ok: true })], ['D', ['about D'], 'for D', [keys.tools, 'D', 'for D']]);
  },
  // Two that were made one and are taken apart again: the discussion of the one, and what is begun in it, goes with it both
  // times; its page is its own at once, whatever was read of it before; and a new session there starts in its folder
  async apart() {
    const apart = { state: t.state, desk: t.desk, matter: t.matter };
    Object.assign(t, t.merged);
    const o = await opened(`${at.tools}/talk`), { p, page } = o, heads = [], { replace } = p.world.location, h1 = () => o.see('#pjHead h1');
    const post = async () => { page.fire('submit', o.one('#bComp')); return (await p.answer('/api/board_post', { ok: true })).key; };
    assert.deepStrictEqual([o.hash(), h1()], [`${at.shop}/talk/${keys.tools}`, ['shop']]);
    // (which folders there are was read while they were one, when the form was opened)
    const folders = () => Object.values(t.state.projects).filter(x => x.matter && !x.merged).map(x => ({ id: x.matter, title: x.title, path: x.path, paths: [x.path] })), form = phone ? '#pjHead .ph-more.new' : '#pjHead .kh-new', dir = () => (phone ? p.run('$("#newSess").hidden ? "" : NS.cwd') : o.all('#knDir').map(e => e.value)[0]);
    await o.press(form);
    await p.answer('/api/agents', { ok: true, agents: [], projects: folders(), into: { [mids.tools]: mids.shop } });
    if (phone) p.run('closeOverlays()');
    await o.go(`${at.tools}/talk`);
    assert.strictEqual(o.hash(), `${at.shop}/talk/${keys.tools}`);
    page.type(o.one('#bText'), 'to the tools');
    assert.strictEqual(await post(), keys.tools);
    page.type(o.one('#bText'), 'the next one');
    p.run(`dkLoadM('${mids.tools}', true)`); await p.answer('/api/matter', t.matter.tools);
    Object.assign(t, apart); p.state(t.state); await o.answer(); await o.answer();
    assert.deepStrictEqual([o.hash(), h1(), o.one('#bText').value], [`${at.tools}/talk`, [TOOLS], 'the next one']);
    assert.strictEqual(await post(), keys.tools);
    // (from its workspace: before anything new was read of it, and after; the page goes nowhere by itself)
    await o.go(at.other);
    p.world.location.replace = x => { heads.push(x); replace(x); };
    p.run(`location.hash = '${at.tools}'; DK.m['${mids.tools}'].v = ${JSON.stringify(t.merged.matter.tools)}`); p.tell('hashchange', {}); await p.quiet();
    p.run('PJ.at -= PJ_SOON; render()');
    const its = () => [o.hash(), h1(), o.hrefs('#pjSess a').includes(at.s_tools), o.hrefs('#pjSess a').includes(at.s_round), heads];
    assert.deepStrictEqual(its(), [at.tools, [TOOLS], true, false, []]);
    await o.answer();
    assert.deepStrictEqual(its(), [at.tools, [TOOLS], true, false, []]);
    p.world.prompt = () => 'the tools';
    await o.press('[data-kmenu]'); await o.press('[data-dk-rename]');
    assert.strictEqual((await p.answer('set', { ok: true })).id, mids.tools);
    await o.answer();
    const { path } = t.state.projects[keys.tools];
    await o.press(form);
    assert.notStrictEqual(dir(), t.state.projects[keys.shop].path);
    p.run('AG.at = 0; agAsk(true)');
    while (p.waiting('/api/agents')) await p.answer('/api/agents', { ok: true, agents: [], projects: folders(), into: {} });
    await o.answer();
    assert.strictEqual(dir(), path);
    // (and the other way round: the one that had it is part of it)
    if (phone) p.run('closeOverlays()');
    await o.go(at.shop);
    const turned = structuredClone(t.state), its2 = { id: mids.tools, title: TOOLS };
    Object.assign(turned.projects[keys.shop], { matter: mids.tools, title: TOOLS, merged: mids.shop });
    for (const k of turned.kept) if (k.matter && k.matter.id === mids.shop) Object.assign(k.matter, its2);
    p.state(turned); await o.answer();
    assert.deepStrictEqual([o.hash(), h1()], [at.tools, [TOOLS]]);
  },
  // A project's page before what the record has of it was read: what the deck's state says is there, its name, its sessions,
  // its code and the person's tasks, and each place that waits for the record says so. One the deck could not answer for is
  // not said to be gone; and all of it is there once it was read
  async first() {
    const o = open(at.shop), { p } = o, says = s => o.see(s).join(' '), soon = async () => { p.run('PJ.at -= PJ_SOON; render()'); await p.quiet(); o.clean(); }, code = '1 个文件没提交';
    p.state(t.state); await p.quiet(); await soon();
    assert.deepStrictEqual([o.see('#pjHead h1'), o.hrefs('#pjSess a').includes(at.s_round), says('#pjCode').includes(code), o.all('#pjTodo [data-td-in]').length, says('#pjLate')], [['shop'], true, true, 1, '最近读取中……']);
    for (const [tab, own] of [['', '#pjLate'], ['/sessions', '#pjList'], ['/tasks', '#dkBdC']]) {
      if (tab) { p.run(`location.hash = '${at.shop + tab}'`); p.tell('hashchange', {}); await p.quiet(); }
      while (p.waiting('/api/matter')) await p.answer('/api/matter', NO, 0, 503);
      await soon();
      assert.deepStrictEqual([o.see('#pjHead h1'), says(own).includes('这次没读到，正在重试……')], [['shop'], true], says(own));
    }
    await o.go(`${at.shop}/sessions`);
    assert(o.hrefs('#pjList a').includes(at.s_round) && !says('#pjList').includes('没读到'), says('#pjList'));
    await o.go(at.shop);
    assert(says('#pjLate').includes('ship on friday') && says('#pjCode').includes(code), says('#pjLate'));
  },
  // A folder, or a name, being written: what the deck took leaves the field, and not what was written on since; what it did
  // not take is there still, to be put right; and a name that is put off is not given by the page being drawn anew
  async written() {
    const o = await opened(`${at.ws}/folders`), { p, page } = o, put = (s, v) => page.type(o.one(s), v), value = s => o.one(s).value, answer = async (what, v) => { const j = await p.answer(what, v); await o.answer(); return j; };
    put('#spAddPath', '/work/one'); page.fire('submit', o.one('#spAdd'));
    put('#spAddPath', '/work/two');
    assert.strictEqual((await answer('place_add', { ok: true })).path, '/work/one');
    o.one('#spAddPath').blur(); p.run('render()');
    assert.strictEqual(value('#spAddPath'), '/work/two');
    page.fire('submit', o.one('#spAdd'));
    await answer('place_add', NO);
    assert.strictEqual(value('#spAddPath'), '/work/two');
    for (const [page_, button, field, act, id] of [[at.ws, 'h1[data-sprename]', '#spRename', 'rename', SPACE.ws], ...(phone ? [] : [[at.s_round, 'h1[data-krename]', '#kTitle', 'title', ids.round]])]) {
      await o.go(page_);
      await o.press(button);
      put(field, 'counted');
      page.leaves = true;
      for (const small of phone ? [false, true] : [true, false]) { p.turn(small); await o.answer(); if (!small || field === '#spRename') assert.strictEqual(value(field), 'counted'); }
      page.leaves = false;
      assert.strictEqual(p.waiting(act), 0);
      o.one(field).focus(); page.key('Enter');
      await answer(act, NO);
      assert.strictEqual(value(field), 'counted', act);
      o.one(field).focus(); page.key('Enter');
      const sent = await answer(act, { ok: true });
      assert.deepStrictEqual([sent.id, sent.name || sent.title, o.all(field).length], [id, 'counted', 0]);
    }
    // (a project's, while its page was being read: what was read before the name was given is not what stays)
    await o.go(at.shop);
    p.world.prompt = () => 'the counter';
    p.run('dkLoadM(route.id, true)');
    await o.press('[data-kmenu]'); await o.press('[data-dk-rename]');
    assert.strictEqual((await p.answer('set', { ok: true })).title, 'the counter');
    await p.answer('/api/matter', t.matter.shop);
    assert.strictEqual(p.waiting('/api/matter'), 1);
    await p.answer('/api/matter', { ...t.matter.shop, title: 'the counter' });
    assert.deepStrictEqual(o.see('#pjHead h1'), ['the counter']);
  },
  // The words a button puts in the line at the bottom are for the project they are about, whoever was picked there; and
  // they are not put among words that are somebody else's, or before the ones that are on their way got there
  async quoted() {
    const one = t.matter.shop.settled[1], o = await opened(`${at.shop}/d/${one.id}`), { p, page } = o, line = () => [p.run('dkLineTo()'), o.one('#dkSay').value];
    const pick = async id => { await o.press('#dkTo'); await o.press(`[data-dk-to="${id}"]`); }, quote = () => o.press('[data-dk-overm]');
    await pick(mids.tools); await quote();
    const words = line()[1];
    assert.deepStrictEqual([line()[0], words.includes(one.what)], [mids.shop, true], words);
    page.type(o.one('#dkSay'), ''); await pick(mids.tools);
    page.type(o.one('#dkSay'), 'for the tools');
    await quote();
    assert.deepStrictEqual(line(), [mids.tools, 'for the tools']);
    // (sent, they are out of the line, which is free for others; and those that do not get there come back before them)
    page.fire('submit', o.one('#dkLine'));
    assert.deepStrictEqual([line()[1], o.one('#dkSay').placeholder], ['', 'for the tools']);
    await quote();
    assert.deepStrictEqual(line(), [mids.shop, words]);
    assert.strictEqual((await p.answer('say', { ok: true })).id, mids.tools);
    assert.deepStrictEqual(line(), [mids.shop, words]);
    page.key('x');
    assert.strictEqual(line()[1], `${words}x`);
    page.fire('submit', o.one('#dkLine')); await quote();
    assert.strictEqual(line()[1], words);
    await p.answer('say', NO);
    assert.deepStrictEqual(line(), [mids.shop, `${words}x ${words}`]);
  },
  // What a session is handed over with, put right by the person, is there after many other sessions were looked at; and so
  // is what could not be sent to one meanwhile
  async handed() {
    atRest(t.state);
    const row = t.state.kept.find(k => k.id === ids.round), many = Array.from({ length: 60 }, (_, n) => `s-${String(n).padStart(8, '1')}`);
    for (const id of many) t.state.kept.push({ ...row, id });
    const o = await opened(at.s_round), { p, page } = o, round = async () => { for (const id of many) { p.run(`location.hash = '#/k/${id}'`); p.tell('hashchange', {}); } await o.answer(); };
    const note = () => o.one('#kNote');
    if (!phone) {
      await o.press(o.all('#kpFoot [data-khand]')[0]); await o.press('[data-khandkind=codex]');
      assert(note().readOnly, 'to be written over by the one that is on its way');
      await p.answer('/api/handover', { ok: true, note: 'their note' });
      assert.strictEqual(note().value, 'their note');
      page.type(note(), 'put right');
    }
    await o.go(at.s_till);
    page.type(o.one(phone ? '#phText' : '#rText'), 'count it');
    if (phone) page.fire('submit', o.one('#phReply')); else await o.press('[data-act=say]');
    await round();
    await p.answer('/api/say', NO);
    await o.go(at.s_round);
    if (!phone) assert.strictEqual(note().value, 'put right');
    await o.go(at.s_till);
    assert.strictEqual(o.one(phone ? '#phText' : '#rText').value, 'count it');
  },
  // A new session's first words are for the project the form was opened for: another project's form has its own, and they
  // are in the form of that one on whichever page it stands, a phone's or a wide window's. By its address it opens each
  // time, also when that is the first page of all
  async begun() {
    const o = open(`#/new/${mids.shop}`), { p, page } = o, its = () => ({ ok: true, agents: [], into: {}, projects: Object.values(t.state.projects).filter(x => x.matter).map(x => ({ id: x.matter, title: x.title, path: x.path, paths: [x.path] })) });
    o.body.insertAdjacentHTML('beforeend', '<div id="newSess" hidden><div id="newBody"></div></div>');
    p.state(t.state); await o.answer();
    // (a phone's form stands over the project's page, a wide window's in the page; one that is open stays, turned wide)
    const over = o.body.querySelector('#newSess'), field = () => (over.hidden ? o.one('#knText') : over.querySelector('#nsPrompt')), words = v => { if (v !== undefined) page.type(field(), v); return field().value; };
    const read = async () => { while (p.waiting('/api/agents')) await p.answer('/api/agents', its()); await o.answer(); }, form = async id => { p.run('closeOverlays()'); await o.go(`#/new/${id}`); await read(); assert.strictEqual(over.hidden, !phone); };
    await read();
    assert.strictEqual(over.hidden, !phone);
    words('for the shop');
    await form(mids.tools);
    assert.strictEqual(words(), '');
    words('for the tools');
    await form(mids.shop);
    assert.strictEqual(words(), 'for the shop');
    await anew(o, say => assert.strictEqual(words(), 'for the shop', say));
    if (phone) { for (let n = 0; n < 2; n++) await form(mids.shop); return; }
    // (shut again, the project's page is under it, and its button opens the wide window's: the address was that form's before)
    p.run('closeOverlays()');
    assert.strictEqual(o.hash(), at.shop);
    await o.press('#pjHead .kh-new'); await read();
    // (what it goes on from is of the project the form is for, whatever the one before it went on from)
    assert.deepStrictEqual([o.one('#knFrom').value, words()], [ids.till, 'for the shop']);
    await o.go(at.tools); await o.press('#pjHead .kh-new'); await read();
    assert.deepStrictEqual([o.one('#knFrom').value, words()], [ids.tools, 'for the tools']);
  },
  // An address, or a file, being added to a project's pages is that project's, on whichever page one is by then
  async filed() {
    const o = await opened(`${at.shop}/files`), { p, page } = o, read = async () => { while (p.waiting('/api/files')) { const id = p.urls('/api/files')[0].match(/id=([^&]+)/)[1]; await p.answer('/api/files', { ok: true, id, title: id, folder: true, room: {}, items: [] }); } p.run('render()'); };
    const is = () => ['#flUrl', '#flUName'].map(s => o.one(s).value), URL_ = 'https://shop.example/';
    await read(); await o.press('[data-fl-add=url]');
    page.type(o.one('#flUrl'), URL_); page.type(o.one('#flUName'), 'the shop');
    await anew(o, say => assert.deepStrictEqual([is(), page.active.id], [[URL_, 'the shop'], 'flUName'], say));
    await o.go(`${at.tools}/files`); await read(); await o.press('[data-fl-add=url]');
    assert.deepStrictEqual(is(), ['', '']);
    page.type(o.one('#flUrl'), 'https://tools.example/');
    await o.go(`${at.shop}/files`); await read();
    if (!o.all('#flUrl').length) await o.press('[data-fl-add=url]');
    assert.deepStrictEqual(is(), [URL_, 'the shop']);
    page.fire('submit', o.one('[data-fl-form=url]')); await p.quiet();
    page.type(o.one('#flUrl'), 'https://another.example/');
    const sent = await p.answer('file_page', { ok: true, item: { id: 'p:the shop' } });
    assert.deepStrictEqual([sent.id, sent.url, sent.name], [mids.shop, URL_, 'the shop']);
    assert.deepStrictEqual([p.run(`wordsOf('x:${mids.shop}|url')`), p.run(`wordsOf('x:${mids.shop}|name')`), p.run(`wordsOf('x:${mids.tools}|url')`)], ['https://another.example/', '', 'https://tools.example/']);
  },
  // Read anew by the browser, after an upgrade of the deck or by the person, the page has the words again that were begun,
  // and the keyboard is in them; not while they are being typed; and only that once
  async reread() {
    const held = {}, o = open(at.shop, held), { p, page } = o;
    let read = 0;
    p.world.location.reload = () => { read++; };
    p.state(t.state); await o.answer();
    const version = async v => { p.run('load()'); await p.quiet(); await p.answer('/api/state', { ...t.state, version: v }); while (p.waiting('/api/state')) await p.answer('/api/state', null, 0, 304); };
    await version('1');
    page.type(o.one('[data-td-in]'), 'Count the till'); page.type(o.one('#dkSay'), 'half a line'); page.active.setSelectionRange(4, 4);
    await version('2');
    assert.strictEqual(read, 0);
    p.run('typedAt -= 6000');
    await version('2');
    assert.strictEqual(read, 1);
    p.tell('pagehide', {});
    const next = open(at.shop, held);
    await next.p.quiet();
    assert.strictEqual(Object.keys(held).length, 0);
    next.p.run('load()'); await next.p.quiet();
    await next.p.answer('/api/state', { ...t.state, version: '2' }); await next.answer();
    assert.deepStrictEqual([next.one('#dkSay').value, next.page.active.id, next.page.active.selectionStart], ['half a line', 'dkSay', 4]);
  },
  // A session gets its lasting name while the person is on another page and what they said is still on its way: what was
  // begun, and what comes back, is in that session's field by then, also when it has stopped since
  async lasting() {
    const all = atRest(t.state), early = structuredClone(all), rest = runBy(''), box = phone ? '#phText' : '#rText';
    delete early.sessions[0].kept; early.kept = early.kept.filter(k => k.id !== ids.till);
    for (const [states, field] of [[[all], box], [[all, rest], '#kText']]) {
      t.state = early;
      const o = await opened(`#/s/${encodeURIComponent(early.sessions[0].id)}/chat`), { p, page } = o;
      page.type(o.one(box), 'first');
      if (phone) page.fire('submit', o.one('#phReply')); else await o.press('[data-act=say]');
      page.type(o.one(box), 'then');
      await o.go(at.ws);
      for (const state of states) { t.state = state; p.state(state); await o.answer(); }
      await p.answer('/api/say', NO);
      await o.go(at.s_till);
      assert.strictEqual(o.one(field).value, 'first\nthen');
    }
  },
  // What is written in the line for another project is a draft of its own. It stays that one's when the page becomes another
  // project's, and when the page is read anew; the line says that there is another, and each is sent once, to its own
  async picked() {
    const held = {};
    let o = open(at.shop, held);
    o.p.state(t.state); await o.answer();
    const { line, also, pick, say } = theLine(() => o);
    await pick(mids.minutes); o.page.type(o.one('#dkSay'), 'for the minutes');
    await o.go(at.tools); o.page.type(o.one('#dkSay'), 'for the tools');
    assert.deepStrictEqual([line(), also()], [[mids.tools, 'for the tools'], '']);
    Object.assign(t, t.merged); o.p.state(t.state); await o.answer(); await o.answer();
    assert.deepStrictEqual([o.hash(), line(), also(), o.page.active.id], [at.shop, [mids.shop, 'for the tools'], '另有 1 句', 'dkSay']);
    await o.press('#dkAlso');
    const now = [[mids.minutes, 'for the minutes'], '另有 1 句'];
    assert.deepStrictEqual([line(), also(), o.page.active.id], [...now, 'dkSay']);
    o = await reload(o, held);
    assert.deepStrictEqual([line(), also(), o.page.active.id], [...now, 'dkSay']);
    for (const [answer, then] of [[NO, now], [{ ok: true }, [[mids.shop, 'for the tools'], '']]]) {
      assert.deepStrictEqual(await say(answer), now[0]);
      assert.deepStrictEqual([line(), also()], then);
    }
    assert.deepStrictEqual(await say({ ok: true }), [mids.shop, 'for the tools']);
    assert.deepStrictEqual([line(), also()], [[mids.shop, ''], '']);
  },
  // The same words once more, a beginning of the next, or others, written while the first are on their way: all of them is
  // there when the answer comes, for whom it was written; and what was on its way while two were made one comes back once
  async onway() {
    const o = await opened(at.tools), { p, page } = o, { line, pick } = theLine(() => o), send = words => { page.type(o.one('#dkSay'), words); page.fire('submit', o.one('#dkLine')); };
    for (const [to, next] of [[mids.tools, 'ship'], [mids.tools, 'ship it on monday'], [mids.minutes, 'and then']]) {
      if (to !== mids.tools) await pick(to);
      send('ship');
      assert.deepStrictEqual([line(), o.one('#dkSay').placeholder], [[to, ''], 'ship']);
      send(next);
      assert.strictEqual(p.waiting('say'), 1, 'one after the other');
      assert.strictEqual((await p.answer('say', { ok: true })).text, 'ship');
      assert.deepStrictEqual(line(), [to, next]);
      page.type(o.one('#dkSay'), '');
    }
    await pick(mids.tools);
    send('only this');
    Object.assign(t, t.merged); p.state(t.state); await o.answer(); await o.answer();
    await p.answer('say', NO);
    assert.deepStrictEqual([o.hash(), line()], [at.shop, [mids.shop, 'only this']]);
  },
  // What is spoken is for whom it was begun: written out while another session's page is up, it is in the field it was
  // spoken for. The one that is there now is left as it is, with the keyboard
  async heard() {
    atRest(t.state);
    t.state.voice = { ...t.state.voice, on: true, label: 'here' };
    Object.assign(t.state.kept.find(k => k.id === ids.tools), { live: 'claude:C-2', state: 'idle' });
    t.state.sessions.push({ ...t.state.sessions[0], kept: ids.tools, id: 'claude:C-2', name: 'other' });
    const o = await opened(at.s_till), { p, page } = o, id = phone ? 'phText' : 'rText', box = () => o.one('#' + id), { fetch } = p.world, mic = async () => { for (let n = 0; n < 2; n++) await o.press(`[data-mic="${id}"]`); };
    let wrote;
    Object.assign(p.world, { isSecureContext: true, Blob, Event, MediaRecorder: class { start() {} stop() { this.onstop(); } }, fetch: (url, ...a) => (url === '/api/stt' ? new Promise(ok => { wrote = async text => { ok({ json: async () => ({ ok: true, text, via: 'here' }) }); await p.quiet(); }; }) : fetch(url, ...a)) });
    p.world.navigator.mediaDevices = { getUserMedia: async () => ({ getTracks: () => [] }) };
    Object.getPrototypeOf(o.body).dispatchEvent = function (e) { page.fire(e.type, this); };
    await mic();
    await o.go(at.s_tools); page.type(box(), 'for the other');
    await wrote('for the till');
    assert.deepStrictEqual([box().value, page.active === box()], ['for the other', true]);
    await o.go(at.s_till);
    assert.strictEqual(box().value, 'for the till');
    // (in the field that is there, at the caret; the keyboard goes there too, unless the person is writing elsewhere by then)
    box().setSelectionRange(4, 7);
    await mic(); await wrote('all of the');
    assert.deepStrictEqual([box().value, page.active === box()], ['for all of the till', true]);
    await mic(); o.body.insertAdjacentHTML('beforeend', '<input id="elsewhere">'); const other = o.body.querySelector('#elsewhere'); other.focus(); box().setSelectionRange(0, 0); await wrote('Now ');
    assert.deepStrictEqual([box().value.replace(/\s+/g, ' '), page.active === other], ['Now for all of the till', true]);
    // (another way it is drawn: the same words)
    await mic(); p.turn(!phone); await o.answer(); await wrote('!');
    assert.deepStrictEqual([...new Set(o.all('#phText, #rText').map(e => e.value))].map(v => v.includes('!')), [true]);
  },
  // A new workspace that is written down while the one before it is on its way stays as it is written; so the page does not
  // go to the first. And its first field does not take the keyboard from the one the person is in
  async founded() {
    const o = await opened('#/w/+'), { p, page } = o, is = () => ['#spName', '#spPath'].map(s => o.one(s).value), write = (...a) => ['#spName', '#spPath'].forEach((s, n) => page.type(o.one(s), a[n])), go = () => page.fire('submit', o.one('#spNew'));
    write('one', '/w/one'); go(); write('two', '/w/two');
    assert.strictEqual((await p.answer('add', { ok: true, id: SPACE.other })).name, 'one'); await o.answer();
    assert.deepStrictEqual([o.hash(), is()], ['#/w/+', ['two', '/w/two']]);
    go();
    assert.strictEqual((await p.answer('add', { ok: true, id: SPACE.other })).name, 'two'); await o.answer();
    assert.strictEqual(o.hash(), `${at.other}/folders`);
    p.tell('hashchange', {}); await o.answer();
    const soon = [];
    p.world.setTimeout = (fn, ms) => { if (ms === 40) soon.push(fn); };
    await o.go('#/w/+');
    assert.deepStrictEqual([is(), soon.length], [['', ''], 1]);
    page.type(o.one('#spPath'), '/w/three');
    for (const fn of soon) fn();
    assert.strictEqual(page.active.id, 'spPath');
    const held = {}, next = open('#/w/+', held);
    next.p.world.setTimeout = p.world.setTimeout; soon.length = 0;
    next.p.state(t.state); await next.answer();
    for (const fn of soon) fn();
    assert.strictEqual(next.page.active.id, 'spName');
  },
  // In the form of a new session what is written goes along with what the person picks there, another project or another
  // workspace, and stands before what was begun for that one. A folder written by hand is there when the form is drawn anew.
  // At the address of something that is not there, the words go to the form that is nobody's
  async carried() {
    const o = await opened(`#/new/${mids.shop}`), { p, page } = o, box = () => o.one('#knText'), left = id => p.run(`wordsOf('k:${id}')`);
    const read = async () => { while (p.waiting('/api/agents')) await p.answer('/api/agents', { ok: true, agents: [], into: {}, projects: Object.values(t.state.projects).filter(x => x.matter && !x.merged).map(x => ({ id: x.matter, title: x.title, path: x.path, paths: [x.path] })) }); await o.answer(); };
    const pick = async (s, value) => { page.choose(o.one(s), value); await read(); };
    await read(); page.type(box(), 'for the shop');
    await o.go(`#/new/${mids.tools}`); await read(); page.type(box(), 'first');
    await pick('#knOn', mids.shop);
    assert.deepStrictEqual([o.hash(), box().value, left(mids.tools), page.active === box()], [`#/new/${mids.shop}`, 'first\nfor the shop', '', true]);
    await pick('#knSpace', SPACE.other);
    assert.deepStrictEqual([o.hash(), box().value, left(mids.shop), p.run('KN.space')], ['#/', 'first\nfor the shop', '', SPACE.other]);
    page.type(box(), '');
    await o.go(`#/new/${SPACE.ws}`); await read(); page.type(box(), 'for ws');
    await pick('#knSpace', SPACE.other);
    assert.deepStrictEqual([o.hash(), box().value, left(SPACE.ws), p.run('KN.space')], [`#/new/${SPACE.other}`, 'for ws', '', SPACE.other]);
    await pick('#knDir', '+'); page.type(o.one('#knCwd'), '/w/by-hand'); page.active.blur();
    await tongue(o, 'en');
    assert.deepStrictEqual([o.one('#knCwd').value, box().value], ['/w/by-hand', 'for ws']);
    p.run("wordsPut('k:w-000000000000', 'for nothing there is')");
    await o.go('#/new/w-000000000000'); await read();
    assert.deepStrictEqual([o.hash(), box().value], ['#/', 'for nothing there is']);
  },
  // The line at the bottom goes over to another project with what is written in it. What did not get there is in sight again
  // for whom it was, or, where something else is written by then, one press away, which is said; and one picked while other
  // words are on their way stays picked. What was written for two that are made one is one draft
  async heldup() {
    const o = await opened(at.shop), { p, page } = o, { line, also, pick } = theLine(() => o), send = () => page.fire('submit', o.one('#dkLine')), said = [];
    p.world.heard = said; p.run('toast = x => heard.push(x)');
    page.type(o.one('#dkSay'), 'begun'); await pick(mids.minutes);
    assert.deepStrictEqual([line(), also(), p.run(`wordsOf('l:${mids.shop}')`)], [[mids.minutes, 'begun'], '', '']);
    send(); await pick(mids.tools);
    await p.answer('say', NO); await o.answer();
    assert.deepStrictEqual([line(), also(), said.splice(0)], [[mids.minutes, 'begun'], '', ['busy']]);
    send(); await pick(mids.tools); page.type(o.one('#dkSay'), 'others');
    await p.answer('say', NO); await o.answer();
    assert.deepStrictEqual([line(), also(), said.length, said.pop()], [[mids.tools, 'others'], '另有 1 句', 2, '没发出去的那句，在输入框旁边的「另有」里']);
    await o.press('#dkAlso');
    assert.deepStrictEqual(line(), [mids.minutes, 'begun']);
    send(); page.type(o.one('#dkSay'), '');
    await o.press('#dkTo'); await o.press('[data-dk-to=""]');
    await p.answer('say', { ok: true }); await o.answer();
    assert.deepStrictEqual([...line(), also()], [null, '', '另有 1 句']);
    await o.press('#dkAlso'); assert.deepStrictEqual(line(), [mids.tools, 'others']);
    p.run(`dkLineSee('${mids.shop}'); dkDrawLine()`); page.type(o.one('#dkSay'), 'its own');
    Object.assign(t, t.merged); p.state(t.state); await o.answer(); await o.answer();
    assert.deepStrictEqual([o.hash(), line()[0], line()[1].split(' ').sort(), also(), p.run('dkPick()')], [at.shop, mids.shop, ['its', 'others', 'own'], '', undefined]);  // (its own, and nobody picked for it)
    // (for nobody in particular: the bot says whom it takes them to be for, and they wait a moment before they go there)
    await o.go('#/said'); page.type(o.one('#dkSay'), 'ring them'); send();
    assert.deepStrictEqual(await p.answer('tell', { ok: true, kind: 'say', judged: 'j1', matter: mids.minutes, why: 'it is named' }), { do: 'tell', text: 'ring them' });
    assert.strictEqual(o.one('#dkSay').value, '');
    await o.press('[data-dk-pend=now]');
    const { id, text } = await p.answer('say', NO); await o.answer();
    assert.deepStrictEqual([id, text, o.one('#dkSay').value, o.all('#dkPend').length], [mids.minutes, 'ring them', 'ring them', 0]);
  },
  // Two that were made one while the browser had put the page away: the words, and the keyboard in them, are on the page of
  // that one. And of a project that has no folder only its own answer says that it was: what was begun there goes along too
  async renamed() {
    const held = {}, hand = 'm-6666666666', none = { ...t.matter.minutes, id: hand, title: 'by hand', key: 'by hand', folder: '', merged: [], sessions: [], tasks: [] };
    let o = open(at.tools, held);
    const { line } = theLine(() => o);
    o.p.state(t.state); await o.answer();
    o.page.type(o.one('#dkSay'), 'half a line'); o.page.active.setSelectionRange(4, 4);
    Object.assign(t, t.merged);
    o.p.tell('pagehide', {});
    o = open(o.hash(), held); await o.p.quiet();
    o.p.run('load()'); await o.p.quiet(); await o.p.answer('/api/state', t.state); await o.answer(); await o.answer();
    assert.deepStrictEqual([o.hash(), line(), o.page.active.id, o.page.active.selectionStart], [at.shop, [mids.shop, 'half a line'], 'dkSay', 4]);
    o.page.type(o.one('#dkSay'), '');
    Object.assign(mids, { hand }); t.matter.hand = none;
    await o.go(`#/m/${hand}`); o.page.type(o.one('#dkSay'), 'to it');
    t.matter.hand = t.matter.shop;
    o.p.run(`dkLoadM('${hand}', true)`); await o.answer(); await o.answer();
    assert.deepStrictEqual([o.hash(), line()], [at.shop, [mids.shop, 'to it']]);
  },
  // A new session at a workspace, and one at a repository that no session has worked on, have first words of their own and
  // start in their own folder, as a project's have. When the repository becomes a project, or the project another's, the
  // form is that one's with all that is in it, and its address says so; what it was started with leaves it then
  async entries() {
    const o = await opened(at.ws), { p, page, body } = o, folder = k => t.state.projects[k].path, place = id => t.state.spaces.find(s => s.id === id).places[0].path;
    body.insertAdjacentHTML('beforeend', '<div id="newSess" hidden><div id="newBody"></div></div>');
    const box = () => body.querySelector(phone ? '#nsPrompt' : '#knText'), where = () => (phone ? body.querySelector('#nsCwd').value : p.run('KN.dir === "+" ? kNewCwd() : KN.dir'));
    const read = async () => { while (p.waiting('/api/agents')) await p.answer('/api/agents', { ok: true, agents: [], into: {}, projects: Object.values(t.state.projects).filter(x => x.matter && !x.merged).map(x => ({ id: x.matter, title: x.title, path: x.path, paths: [x.path] })) }); await o.answer(); };
    // (by its address, which on a phone is the page of what it is for, and the form over it)
    const plain = async (id, hash) => { p.run('closeOverlays()'); await o.go(`#/new/${id}`); await read(); return [box().value, where(), phone ? o.hash() : hash]; };
    const plus = async hash => { p.run('closeOverlays()'); await o.go(hash); await o.press(phone ? '.ph-more.new' : '.kh-new'); await read(); return [box().value, where()]; };
    const rows = [[at.ws, place(SPACE.ws)], [at.other, place(SPACE.other)], [at.blank, folder(keys.blank)], [at.scratch, folder(keys.scratch)], [at.tools, folder(keys.tools)]];
    for (const [hash, dir] of rows) { assert.deepStrictEqual(await plus(hash), ['', dir], hash); page.type(box(), `for ${hash}`); }
    for (const [hash, dir] of rows) {
      assert.deepStrictEqual(await plus(hash), [`for ${hash}`, dir]);
      assert.deepStrictEqual(await plain(decodeURIComponent(hash.split('/').pop()), hash), [`for ${hash}`, dir, hash]);
    }
    const on = async (state, id) => { p.state(state); await o.answer(); await o.answer(); await read(); assert.deepStrictEqual([box().value, page.active === box(), box().dataset.words, phone || o.hash() === `#/new/${id}`], [`for ${at.blank}`, true, `k:${id}`, true]); };
    await plus(at.blank); page.key(''); box().focus();
    t.state = structuredClone(t.state); Object.assign(t.state.projects[keys.blank], { matter: 'm-5555555555', title: 'blank' });
    await on(t.state, 'm-5555555555');
    assert.strictEqual(phone || p.run('KN.dir'), phone || folder(keys.blank), 'its folder is one of those to pick from');
    t.state = structuredClone(t.state); Object.assign(t.state.projects[keys.blank], { matter: mids.minutes, title: 'minutes', merged: 'm-5555555555' });
    await on(t.state, mids.minutes);
    // (started while two are made one)
    await plus(at.tools);
    if (phone) { if (body.querySelector('#nsGroup')) page.type(body.querySelector('#nsGroup'), 'work'); await o.press(body.querySelector('#nsGo')); } else { page.choose(o.one('#knFrom'), ''); page.fire('submit', o.one('#knForm')); }
    await p.quiet();
    assert(box().readOnly, 'what is being started is what is seen');
    if (phone) { p.run('drawNew()'); assert(box().readOnly); }
    Object.assign(t, t.merged); p.state(t.state); await o.answer(); await o.answer(); await read();
    assert.strictEqual(p.run(`wordsOf('k:${mids.shop}')`), `for ${at.tools}`);
    await p.answer('/api/new', { ok: true, kept: ids.tools }); await o.answer();
    assert.deepStrictEqual(p.run(`['shop', 'tools'].map((n, i) => wordsOf('k:' + ['${mids.shop}', '${mids.tools}'][i])).join('')`), '');
  },
  // Two that were made one are parted elsewhere while a page of it is open: a new session is offered no folder that is
  // another's by now, and the menu takes out only what is still in it
  async split() {
    const apart = t.state, tools = apart.projects[keys.tools].path, shop = apart.projects[keys.shop].path;
    Object.assign(t, t.merged);
    const o = await opened(`#/new/${mids.shop}`), { p, page } = o, dirs = () => o.one('#knDir').querySelectorAll('option').map(x => x.attrs.value);
    await p.answer('/api/agents', { ok: true, agents: [], into: { [mids.tools]: mids.shop }, projects: [{ id: mids.shop, title: 'shop', path: shop, paths: [shop, tools] }] }); await o.answer();
    page.choose(o.one('#knDir'), tools); await o.answer();
    assert(dirs().includes(tools) && p.run('KN.dir') === tools);
    p.state(apart); await o.answer();
    assert(!dirs().includes(tools) && p.run('KN.dir') === shop, `${dirs()} ${p.run('KN.dir')}`);
    p.state(t.state); await o.go(at.shop); await o.press('#pjHead [data-kmenu]');
    const out = () => o.all('[data-dk-unmerge]');
    assert.strictEqual(out().length, 1);
    await o.press(out()[0]);
    const sent = await p.answer('set', NO);
    assert.deepStrictEqual([sent.id, sent.into, sent.from], [mids.tools, '', mids.shop]);
    p.state(apart); p.run('KV.menu = true; delete sig.pjhead; render()'); await o.answer();
    assert.strictEqual(out().length, 0);
  },
  // A discussion is of its repository, and its address names it when that is not the project's own: in a project the person
  // made, and while the project's own is not there for a moment, when no other's stands in its place. A discussion that is
  // begun is gone to, unless the person went to another meanwhile
  async channel() {
    const all = structuredClone(t.merged), none = structuredClone(t.merged.state), { state, matter } = all;
    delete none.projects[keys.shop];
    delete state.projects[keys.shop]; matter.shop.folder = ''; matter.tools = matter.shop;
    for (const k of state.kept) if ((k.matter || {}).id === mids.shop) k.matter.kind = 'hand';
    const by = { ...t };
    Object.assign(t, all);
    let o = await opened(`${at.shop}/talk`);
    assert.deepStrictEqual([o.hash(), o.p.run('BD.key')], [`${at.shop}/talk/${keys.tools}`, keys.tools]);
    Object.assign(t, by, t.merged);
    o = await opened(`${at.shop}/talk`);
    const { p, page } = o, topics = names => ({ ...t.board, topics: names.map(id => ({ id, title: id, members: [], max: 24, closed: false })) });
    page.type(o.one('#bText'), 'to the shop');
    p.state(none); await o.answer();
    assert.deepStrictEqual([o.hash(), o.all('#bText').length, o.one('#boardBox').textContent.includes('不在这台机器上')], [`${at.shop}/talk`, 0, true]);
    p.state(t.state); await o.answer();
    assert.strictEqual(o.one('#bText').value, 'to the shop');
    const read = async names => { while (p.waiting('/api/board')) await p.answer('/api/board', topics(names)); }, begin = async title => { if (!o.all('#tfTitle').length) await o.press('#bSide [data-bform]'); page.type(o.one('#tfTitle'), title); await o.press('[data-tfgo]'); };
    const find = p.document.querySelectorAll;
    p.document.querySelectorAll = s => (s === '.b-pick input:checked' ? find('.b-pick input').filter(x => x.checked) : find(s));
    await read(['A']); page.type(o.one('#bText'), '');
    await begin('B'); await o.press('[data-btopic="A"]'); await read(['A']); page.type(o.one('#bText'), 'to A');
    await p.answer('/api/topic_new', { ok: true, topic: 'B' }); await read(['A', 'B']);
    page.key('!');
    assert.deepStrictEqual([p.run('BD.topic'), o.one('#bText').value], ['A', 'to A!']);
    page.active.blur();
    await begin('C'); page.type(o.one('#tfTitle'), 'the next'); page.active.blur(); await p.answer('/api/topic_new', { ok: true, topic: 'C' });
    assert.deepStrictEqual([p.run('BD.topic'), p.run(`wordsOf('t:' + BD.key)`)], ['C', 'the next']);
    // (from another page the one who comes back is where they went to last, or in the one they began)
    for (const [press, then] of [['A', 'A'], ['', 'E']]) {
      await read(['A', 'B', 'C']); await o.press('[data-btopic="C"]'); await read(['A', 'B', 'C']);
      await begin(then === 'E' ? 'E' : 'D'); if (press) { await o.press(`[data-btopic="${press}"]`); await read(['A', 'B', 'C']); }
      await o.go(`${at.shop}/talk/${keys.tools}`); await p.answer('/api/topic_new', { ok: true, topic: then === 'E' ? 'E' : 'D' });
      await o.go(`${at.shop}/talk`); await read(['A', 'B', 'C', 'D', 'E']);
      assert.strictEqual(p.run('BD.topic'), then);
    }
  },
  // Out of sight, the page puts by what a browser that throws it away would need, as that changes: what has got there since
  // is not in it, what has not is. An upgrade waits for what is on its way. Signed out, nothing is left of what was written
  async stowed() {
    const held = {}, o = open(at.shop, held), { p, page } = o, put = () => (held['deck.words'] ? JSON.parse(held['deck.words'])[0].map(x => x[1].text) : []), out = on => { Object.assign(p.document, { hidden: on, visibilityState: on ? 'hidden' : 'visible' }); p.tell('visibilitychange', {}); };
    p.state(t.state); await o.answer();
    const send = words => { page.type(o.one('#dkSay'), words); page.fire('submit', o.one('#dkLine')); };
    let read = 0;
    p.world.location.reload = () => { read++; };
    const version = async v => { p.run('load()'); await p.quiet(); await p.answer('/api/state', { ...t.state, version: v }); await o.answer(); };
    await version('1');
    for (const [answer, left] of [[{ ok: true }, []], [NO, ['one']]]) {
      send('one'); out(true);
      p.run('typedAt -= 6000'); await version('2');
      assert.deepStrictEqual([put(), read], [[], 0]);
      await p.answer('say', answer); await o.answer();
      assert.deepStrictEqual(put(), left);
      out(false);
      assert.deepStrictEqual(put(), []);
    }
    await version('2');
    assert.strictEqual(read, 1);
    p.world.location.reload = () => p.tell('pagehide', {});
    o.body.insertAdjacentHTML('beforeend', '<button data-acc="me">-</button>'); await o.press(o.body.querySelector('[data-acc]'));
    await p.answer('drop', { ok: true });
    assert.deepStrictEqual(held, {});
  },
  // What is begun to be added to a project's files is there when the two are made one: a path is that of the same file, so
  // it says the whole of it from then on. What was begun for the other before it waits, and is there after that
  async adding() {
    const o = await opened(`${at.shop}/files`), { p, page } = o, folder = t.state.projects[keys.tools].path, read = async () => { while (p.waiting('/api/files')) { const id = p.urls('/api/files')[0].match(/id=([^&]+)/)[1]; await p.answer('/api/files', { ok: true, id, title: id, folder: true, room: {}, items: [] }); } p.run('render()'); await p.quiet(); };
    const is = () => o.all('.fl-addf input').map(x => x.value), write = (...a) => o.all('.fl-addf input').forEach((x, n) => page.type(x, a[n])), apart = { ...t };
    await read(); await o.press('[data-fl-add=url]'); write('https://shop.example/', 'the shop');
    await o.go(`${at.tools}/files`); await read();
    await o.press('[data-fl-add=url]'); write('https://tools.example/', 'the tools');
    await o.press('[data-fl-add=file]'); write('notes/demo.txt', 'demo'); page.active.setSelectionRange(2, 2);
    Object.assign(t, t.merged); p.state(t.state); await o.answer(); await read(); await o.answer(); await read();
    // (the form that is being written in stays, with the keyboard in it; what the other one had begun is in its own)
    assert.deepStrictEqual([o.hash(), is(), page.active.id, page.active.selectionStart], [`${at.shop}/files`, [`${folder}/notes/demo.txt`, 'demo'], 'flPName', 2]);
    await o.press('[data-fl-add=url]');
    assert.deepStrictEqual(is(), ['https://shop.example/', 'the shop']);
    await o.press('[data-fl-add=file]');
    page.fire('submit', o.one('[data-fl-form=ref]'));
    const sent = await p.answer('file_ref', { ok: true, item: null });
    assert.deepStrictEqual([sent.id, sent.path, sent.name], [mids.shop, `${folder}/notes/demo.txt`, 'demo']);
    await read(); await o.press('[data-fl-add=url]');
    page.fire('submit', o.one('[data-fl-form=url]'));
    assert.strictEqual((await p.answer('file_page', { ok: true, item: null })).name, 'the shop');
    p.state(structuredClone(t.state)); await o.answer();
    await o.go(at.shop); await o.go(`${at.shop}/files`); await read();
    assert.deepStrictEqual(is(), ['https://tools.example/', 'the tools']);
    // (on its way while the two are made one: it leaves the form it is in by then, though its path is written whole there)
    t.state = apart.state; t.desk = apart.desk; t.matter = apart.matter; p.state(t.state); await o.answer();
    await o.go(`${at.tools}/files`); await read(); if (!o.all('#flPath').length) await o.press('[data-fl-add=file]'); write('notes/more.txt', 'more');
    page.fire('submit', o.one('[data-fl-form=ref]'));
    Object.assign(t, t.merged); p.state(t.state); await o.answer(); await read(); await o.answer(); await read();
    assert.strictEqual((await p.answer('file_ref', { ok: true, item: null })).path, 'notes/more.txt');
    assert.deepStrictEqual(['path', 'pname'].map(n => p.run(`wordsOf('x:${mids.shop}|${n}')`)), ['', '']);
    await read(); if (!o.all('#flUrl').length) await o.press('[data-fl-add=url]');
    // (given up, it is not there the next time)
    await o.press('.fl-addf [data-fl-add=""]'); await o.go(at.shop); await o.go(`${at.shop}/files`); await read();
    assert.deepStrictEqual(is(), []);
  },
  // Two tasks of the person's are given to a new session each, one after the other, and the words of the first were changed:
  // they are kept for that one, also when the page is read anew, and leave with it
  async tasked() {
    const held = {}, tasks = ['A', 'B'].map((title, n) => ({ id: `d-${String(n + 1).repeat(10)}`, title, note: '', day: '2026-12-23', span: 'day', every: '', at: 'today', matter: mids.shop }));
    const list = { ok: true, rev: '0123abcd.1.20810', today: '2026-12-23', week: '2026-12-21', rows: tasks, done: [], done_today: 0, done_week: 0, done_shown_of: 0, places: [], lists: [] };
    let o = open('#/tasks', held);
    const lists = async () => { for (let n; await o.p.quiet(), (n = o.p.urls('/api/todo').findIndex(u => !u.includes('brief='))) >= 0;) await o.p.answer('/api/todo', list, n); };
    const give = async x => {
      await o.go('#/tasks'); await lists();
      await o.press(`[data-td-open="${x.id}"]`); await o.press('[data-td-give]');
      const day = o.one('[data-td-newses]').closest('[data-td-row]').dataset.day || '';
      await o.press('[data-td-newses]'); await lists();
      await o.p.answer('/api/todo', { ok: true, matter: x.matter, day, brief: `${x.title}\n\namail todo ready ${x.id} "…"` });
      o.p.tell('hashchange', {}); await o.answer();
      return o.one('#knText').value;
    };
    o.p.state(t.state); await o.answer();
    assert((await give(tasks[0])).startsWith('A\n'));
    o.page.type(o.one('#knText'), 'A, and by monday');
    assert((await give(tasks[1])).startsWith('B\n'));
    o = await reload(o, held);
    assert(o.one('#knText').value.startsWith('B\n'));
    assert.strictEqual(await give(tasks[0]), 'A, and by monday');
    // (one of no project goes into the form that is nobody's, also from the one that stood at a workspace)
    await o.go(`#/new/${SPACE.ws}`); o.page.type(o.one('#knText'), 'for ws');
    for (const x of [...tasks].reverse()) { delete x.matter; const now = await give(x); assert(now.startsWith(`${x.title}\n`), now); }
    assert.deepStrictEqual([o.hash(), o.p.run(`wordsOf('k:${SPACE.ws}')`), o.p.run(`wordsOf('j:${tasks[1].id}')`)], ['#/', 'for ws', '']);  // (nothing was changed in B's)
  },
  // Read anew by the browser while the person writes in a form that stands open only when it is asked for: it is open again,
  // and the discussion they were in is; the keyboard is where it was, and is left alone once they do something themselves
  async reopened() {
    const topics = { ...t.board, topics: ['A', 'B'].map(id => ({ id, title: id, members: [], max: 24, closed: false })) };
    const read = async o => { for (let n = 0; n < 2; n++) { while (o.p.waiting('/api/board')) await o.p.answer('/api/board', topics); while (o.p.waiting('/api/files')) await o.p.answer('/api/files', { ok: true, id: mids.tools, title: 'x', folder: true, room: {}, items: [] }); await o.answer(); } };
    for (const [hash, press, box] of [[at.ws, '[data-sprename]', '#spRename'], [at.s_till, '[data-krename]', '#kTitle'], [`${at.tools}/files`, '[data-fl-add=url]', '#flUrl'], [`${at.tools}/files`, '[data-fl-add=file]', '#flPath'], [`${at.tools}/talk`, '[data-btopic="A"]', '#bText'], [`${at.tools}/talk`, '#bSide [data-bform]', '#tfTitle']]) {
      if (phone && ['#spRename', '#kTitle'].includes(box)) continue;
      const held = {}, both = box === '#flPath';
      let o = open(hash, held);
      o.p.state(t.state); await o.answer(); await read(o);
      // (something begun in the other of the two forms, too: it is the one the keyboard was in that is open)
      if (both) { await o.press('[data-fl-add=url]'); o.page.type(o.one('#flUrl'), 'https://x.example/'); }
      await o.press(press); await read(o);
      if (box === '#tfTitle') { o.page.type(o.one('#tfMax'), '7'); o.page.fire('change', o.one('#tfMax')); }
      o.page.type(o.one(box), 'half a line'); o.page.active.setSelectionRange(4, 4);
      o = await reload(o, held); await read(o);
      assert.deepStrictEqual([o.one(box).value, '#' + o.page.active.id, o.page.active.selectionStart], ['half a line', box, 4], hash + box);
      if (box === '#bText') assert.strictEqual(o.p.run('BD.topic'), 'A');
      if (box === '#tfTitle') assert.strictEqual(o.one('#tfMax').value, '7');
    }
    // (on a phone the first words of a new session, which are in a form over the page; in a wide window its name among the
    // sessions, which is written in the row that says it)
    const made = async (hash, held) => { const o = open(hash, held); o.body.insertAdjacentHTML('beforeend', '<div id="newSess" hidden><div id="newBody"></div></div>'); await o.p.quiet(); return o; }, agents = async o => { while (o.p.waiting('/api/agents')) await o.p.answer('/api/agents', { ok: true, agents: [], into: {}, projects: Object.values(t.state.projects).filter(x => x.matter).map(x => ({ id: x.matter, title: x.title, path: x.path, paths: [x.path] })) }); await o.answer(); };
    if (!phone) { const row = atRest(t.state).sessions[0], k = t.state.kept.find(x => x.id === ids.till); Object.assign(k, { kind: 'codex', name: 'before', live: 'codex:demo' }); Object.assign(row, { kind: 'codex', name: 'before', id: 'codex:demo' }); }
    for (const [hash, press, box] of phone ? [[at.tools, '.ph-more.new', '#nsPrompt'], [at.ws, '.ph-more.new', '#nsPrompt']] : [[at.s_till, '[data-kname]', '#rName']]) {
      const held = {}, one = o => { const l = o.body.querySelectorAll(box); assert.strictEqual(l.length, 1, `${l.length} of ${box}`); return l[0]; };
      let o = await made(hash, held);
      o.p.state(t.state); await o.answer(); await agents(o);
      if (!phone && !o.all(press).length) await o.press('[data-kinfo]');
      await o.press(press); await agents(o);
      o.page.type(one(o), 'half a line'); o.page.active.setSelectionRange(4, 4);
      o.p.tell('pagehide', {});
      o = await made(o.hash(), held);
      o.p.run('load()'); await o.p.quiet(); await o.p.answer('/api/state', t.state); await o.answer(); await agents(o);
      assert.deepStrictEqual([one(o).value, '#' + o.page.active.id, o.page.active.selectionStart], ['half a line', box, 4], hash + box);
    }
    // (before its field came the person pressed something: the keyboard stays there)
    const held = {};
    let o = open(`${at.tools}/talk`, held);
    o.p.state(t.state); await o.answer(); await read(o);
    o.page.type(o.one('#bText'), 'half a line');
    o.p.tell('pagehide', {});
    o = open(`${at.tools}/talk`, held);
    o.page.fire('pointerdown', o.body, { pointerType: 'mouse', button: 0 });
    o.p.state(t.state); await o.answer(); await read(o);
    assert.deepStrictEqual([o.one('#bText').value, o.page.active === o.one('#bText')], ['half a line', false]);
  },
  // The Enter that ends a word being composed changes no name, nor does a draft that is written for the person meanwhile take
  // the keyboard from it; and a name that the deck does not take stays in its row
  async composed() {
    atRest(t.state);
    const row = t.state.sessions[0], k = t.state.kept.find(x => x.id === ids.till);
    Object.assign(k, { kind: 'codex', name: 'before', live: 'codex:demo' }); Object.assign(row, { kind: 'codex', name: 'before', id: 'codex:demo' });
    const o = await opened(at.s_till), { p, page } = o, Enter = { isComposing: true, keyCode: 229 };
    await o.press('#rText'); await o.press('[data-act=draft]');
    await o.press('[data-krename]'); page.type(o.one('#kTitle'), 'gong');
    await p.answer('/api/draft', { ok: true, draft: 'theirs' });
    assert.deepStrictEqual([page.active.id, o.one('#rText').value], ['kTitle', 'theirs']);
    page.key('Enter', Enter); page.key('Escape', Enter); page.key('Enter', { keyCode: 229 });
    assert.deepStrictEqual([p.waiting('title'), o.all('#kTitle').length], [0, 1]);
    page.key('Enter');
    assert.strictEqual((await p.answer('title', { ok: true })).title, 'gong');
    if (!o.all('[data-kname]').length) await o.press('[data-kinfo]');
    await o.press('[data-kname]'); page.type(o.one('#rName'), 'taken'); await o.press('[data-act=rename]');
    await p.answer('/api/rename', NO); await o.answer();
    assert.strictEqual(o.one('#rName').value, 'taken');
    // (written on while it is on its way: the row stays, with what is in it)
    await o.press('[data-act=rename]'); page.type(o.one('#rName'), 'taken-2');
    assert.strictEqual((await p.answer('/api/rename', { ok: true })).name, 'taken'); await o.answer();
    assert.strictEqual(o.one('#rName').value, 'taken-2');
    await o.press('[data-act=rename]');
    assert.strictEqual((await p.answer('/api/rename', { ok: true })).name, 'taken-2'); await o.answer();
    assert.strictEqual(o.all('#rName').length, 0);
    await o.go(`${at.shop}/talk`); page.type(o.one('#bText'), 'zi'); page.key('Enter', { keyCode: 229 });
    assert.strictEqual(p.waiting('/api/board_post'), 0);
  },
  // Material that was read while the project was another's is that one's: it is not shown as this one's, but read again
  async material() {
    const o = await opened(at.tools), { p } = o, row = what => ({ link: `https://${what}.example/`, name: what, what: `about ${what}`, kind: 'web', of: 'web', on: [mids[what]] }), reply = what => ({ ok: true, id: mids[what], ids: [mids[what]], folder: true, most: 12, list: [row(what)] }), seen = () => (o.all('#mtBox')[0] || { textContent: '' }).textContent;
    await p.answer('/api/material', reply('shop')); await o.answer();
    assert.strictEqual(seen(), '');
    p.run('for (const c of Object.values(MT.of)) c.at -= 2500'); await o.answer();
    await p.answer('/api/material', reply('tools')); await o.answer();
    assert(seen().includes('about tools') && !seen().includes('about shop'), seen());
  },
  // Rows that come in above the one that is read, in the record that is open, do not push it out of sight
  async grown() {
    const { settled } = t.matter.shop, more = () => ({ ...settled[0], id: String(1234567890 + settled.length), what: `earlier ${settled.length}` });
    for (let n = 0; n < 24; n++) settled.unshift(more());
    const o = await opened(`${at.shop}/said`), { p, page } = o;
    await o.press('[data-dk-node=settled]');
    page.lay(phone ? '.dk-m' : '.dk-tree', 220);
    const m = o.one(phone ? '.dk-m' : '.dk-tree'), y = x => x.getBoundingClientRect().top - m.getBoundingClientRect().top, row = () => o.all('#dkTree a[href]').find(a => a.textContent.includes('earlier 12'));
    m.scrollTop += y(row()) - 80;
    for (let n = 0; n < 4; n++) settled.unshift(more());
    p.run('dkLoadM(route.id, true)'); await o.answer();
    assert(o.all('#dkTree a[href]').some(a => a.textContent.includes(`earlier ${settled.length - 1}`)));
    assert.strictEqual(y(row()), 80);
  },
  // Repositories that were made one project: what is changed in each and what was said in the discussion of each, by its
  // name; what agents noted for any of them; and whichever address one has of them leads to the one project
  async rooms() {
    Object.assign(t, t.merged);
    const o = await opened(at.shop), { p, page } = o;
    assert.deepStrictEqual(o.see('#pjCode .pj-rp b'), ['shop', 'tools']);
    const code = o.one('#pjCode').textContent;
    assert(code.indexOf('main 被 till 锁着') < code.indexOf('tools') && code.includes('都在 main<b>1</b> 里了'), code);
    const late = o.one('#pjLate').textContent;
    for (const x of ['keep the old flag <b>1</b>', 'one lock file', 'user 在 tools 的讨论里说', 'which compiler?']) assert(late.includes(x), `${x}: ${late}`);
    await o.press(o.all('#pjLate a').find(a => a.textContent.includes('which compiler?')));
    assert.strictEqual(o.hash(), `${at.shop}/talk/${keys.tools}`);
    const rooms = () => o.all('#pjRooms a').map(a => [a.attrs.href, a.textContent, a.classList.contains('on')]);
    assert.deepStrictEqual(rooms(), [[`${at.shop}/talk`, 'shop', false], [`${at.shop}/talk/${keys.tools}`, 'tools', true]]);
    while (p.waiting('/api/board')) { assert(p.urls('/api/board')[0].includes(keys.tools)); await p.answer('/api/board', t.board); }
    assert(o.one('#bPosts').textContent.includes('which compiler?'));
    page.type(o.one('#bText'), 'the new one'); page.fire('submit', o.one('#bComp'));
    assert.strictEqual((await p.answer('/api/board_post', { ok: true, msg: '' })).key, keys.tools);
    page.type(o.one('#bText'), 'for the tools');
    await o.press(o.all('#pjRooms a')[0]);
    assert.deepStrictEqual([o.hash(), o.one('#bText').value, rooms().map(x => x[2])], [`${at.shop}/talk`, '', [true, false]]);
    await o.press(o.all('#pjRooms a')[1]);
    assert.strictEqual(o.one('#bText').value, 'for the tools');
    for (const [from, to] of [[`#/p/${keys.tools}/board`, `/talk/${keys.tools}`], [`#/p/${keys.shop}/board`, '/talk'], [`#/p/${keys.tools}`, ''], [at.tools, ''], [`${at.tools}/tasks`, '/tasks'], [`${at.tools}/files`, '/files'], [`${at.tools}/pack`, '/pack']]) {
      await o.go(from); await o.answer(); await o.answer();
      assert.deepStrictEqual([o.hash(), o.see('#pjHead h1')], [at.shop + to, ['shop']], from);
    }
    // (a session of the one that was made one with it is one of the project's)
    await o.go(`${at.shop}/sessions`);
    assert(o.one('#pjList').querySelectorAll('a').some(a => a.attrs.href === at.s_tools));
  },
  // A repository that was not read yet, or cannot be, is not said to have nothing left to do in it
  async unread() {
    const read = t.state.projects, state = projects => { t.state.projects = projects; o.p.state(t.state); }, all = '都在 main 里了';
    t.state.projects = t.unread;
    const o = await opened(at.shop), code = () => o.one('#pjCode').textContent;
    assert(code().includes('还在读这个仓库') && !code().includes(all), code());
    state({ ...t.unread, [keys.shop]: { ...t.unread[keys.shop], facts: { at: 1, works: [], none: true } } });
    assert(code().includes('读不到这个仓库') && !code().includes(all), code());
    await o.go(at.ws);
    const said = () => o.see('.pl-c').filter(Boolean);  // (a phone's rows have no room for it)
    assert.deepStrictEqual(said(), []);
    state(read);
    if (!phone) assert(said().some(x => x.includes('1 个文件没提交')), String(said()));
    await o.go(at.shop);
    assert(code().includes('1 个文件没提交'), code());
    // (nor one that git could say only a part of: the files of a worktree, or what one without a branch has)
    const [work, ...more] = read[keys.shop].facts.works.map(x => ({ ...x, dirty: 0, ahead: 0, behind: 0 })), with_ = works => state({ ...read, [keys.shop]: { ...read[keys.shop], facts: { ...read[keys.shop].facts, ahead: 0, behind: 0, works } } });
    t.state.locks = []; t.state.kept = t.state.kept.map(k => ({ ...k, folder: '/elsewhere' })); t.state.sessions = [];
    with_([work, ...more]);
    assert(code().includes(all), code());
    for (const [not, says] of [[{ dirty: null, unsure: true }, '有没有没提交的，没读到'], [{ main: false, branch: '', ahead: 1 }, '1 个提交没合'], [{ main: false, branch: '', ahead: undefined }, '有没有没合的提交，没读到']]) {
      with_([work, { ...work, path: `${work.path}/beside`, ...not }]);
      assert(code().includes(says) && !code().includes(all), `${says}: ${code()}`);
    }
    // (what it found in a part is said, and that it is a part. Those whose folder is not there are one line, and never said
    // to be clean; one of them that has something of its own is a row, as any other)
    with_([work, { ...work, path: `${work.path}/beside`, dirty: 2, unsure: true }]);
    assert(code().includes('2 个文件没提交') && code().includes('还有的没读到'), code());
    const gone = (n, ahead) => ({ ...work, main: false, path: `${work.path}/gone${n}`, branch: `gone${n}`, dirty: null, ahead, gone: true }), rows = () => o.all('.pj-w').length;
    // (also when a session was in it: there is nothing to go to)
    t.state.kept = t.state.kept.map((k, n) => (n ? k : { ...k, folder: `${work.path}/gone1`, wt: `${work.path}/gone1` }));
    with_([work, gone(1, 0), gone(2, 0)]);
    assert(code().includes('另有 2 个 worktree 的目录不在了：提交都在 main 里，有没有没提交的，说不准') && code().includes('目录还在的都在 main 里了') && rows() === 0 && !o.all('[data-pj-works]').length, code());
    with_([work, gone(1, 0), gone(2, 3), gone(3, null)]);
    assert(code().includes('另有 2 个 worktree 的目录不在了：里面有没有没提交、没合的东西，说不准') && rows() === 1 && o.one('.pj-w').textContent.includes('目录不在了') && o.one('.pj-w').textContent.includes('3 个提交没合'), code());
  },
  // What was decided is found by what it is: the page of one stays its page as others are decided after it, and it is that
  // one that is overturned; an address of before, by its place in the list, leads to where it is
  async decided() {
    const v = t.matter.shop, FLAG = 'keep the old flag <b>1</b>', o = await opened(at.shop), { p } = o, open = () => o.see('#dkOrig h2');
    assert.deepStrictEqual(v.settled.map(d => d.what), ['ship on friday', FLAG]);
    const one = v.settled[1];
    assert.match(one.id, /^[0-9a-f]{10}$/);
    await o.press(o.all('#pjLate a').find(a => a.textContent.includes(FLAG)));
    assert.deepStrictEqual([o.hash(), open()], [`${at.shop}/d/${one.id}`, [FLAG]]);
    t.matter.shop = { ...v, settled: [{ ...one, id: '0123456789', what: 'another since' }, ...v.settled] };
    p.run('dkLoadM(route.id, true)'); await o.answer();
    assert.deepStrictEqual(open(), [FLAG]);
    await o.press('[data-dk-overm]');
    assert(o.one('#dkSay').value.includes(FLAG), o.one('#dkSay').value);
    o.page.type(o.one('#dkSay'), '');
    // (another of the same record: the tree is the one that is there, as far down as it was)
    const tree = o.one('#dkTree');
    tree.scrollTop = 64;
    await o.press('[data-dk-node="settled"]');
    await o.press(o.all('#dkTree a').find(a => a.attrs.href.endsWith('/d/0123456789')));
    assert.deepStrictEqual([open(), o.one('#dkTree') === tree, tree.scrollTop], [['another since'], true, 64]);
    assert.deepStrictEqual(o.hrefs('#dkOrig .dk-crumb a'), [`${at.shop}/said`]);
    await o.go(`${at.shop}/d/1`);
    assert.deepStrictEqual(open(), ['ship on friday']);
    // (what was noted for a folder that is no repository is that project's)
    assert(t.matter.minutes.parts.some(x => x.title === 'Minutes of May'), JSON.stringify(t.matter.minutes.parts));
  },
  // A new session, from where the person is: of a workspace made on the page, in its folder; of a project, from the one of
  // its sessions that is in the workspace one looks at it from
  async begin() {
    const o = await opened(at.ws), { p } = o, form = () => [p.run('$("#newSess").hidden'), p.run('typeof NS === "undefined" || !NS ? "" : NS.cwd')], folder = t.state.spaces.find(s => s.id === SPACE.ws).places[0];
    assert(!t.state.workspaces.some(w => w.key === SPACE.ws), 'one of the record has a name of its own');
    if (!phone) {
      await o.press('#spHead .kh-new');
      assert.deepStrictEqual([o.hash(), p.run('KN.space')], [`#/new/${SPACE.ws}`, SPACE.ws]);
      await o.go(at.shop);
      const from = o.one('#pjHead .kh-new');
      assert.strictEqual(t.state.kept.find(k => k.id === from.dataset.kfrom).space, SPACE.ws);
      return;
    }
    p.run('$("#newSess").hidden = true');
    await o.press('[data-newp-ws]');
    assert.deepStrictEqual(form(), [false, folder.show]);
    p.run('closeOverlays()');
    // (by a project's address for one: its page, and the form over it; back from there is where one was)
    await o.go(`#/new/${mids.minutes}`);
    assert.deepStrictEqual([o.hash(), o.see('#pjHead h1')], [at.minutes, ['minutes']]);
    const its = { id: mids.minutes, title: 'minutes', path: '/w/minutes', paths: ['/w/minutes'] };
    await p.answer('/api/agents', { ok: true, agents: [], projects: [its] });
    assert.deepStrictEqual(form(), [false, '/w/minutes']);
  },
  // A project that sessions of two workspaces are on, and a repository in a workspace within another: it is looked at from
  // the one the person comes from, else from the nearest; and a new session goes on from one that is there
  async across() {
    const blank = t.state.projects[keys.blank], other = t.state.spaces.find(s => s.id === SPACE.other), inner = '#/w/w-11111111';
    t.state.kept.find(k => k.id === ids.round).space = SPACE.other;
    t.state.spaces.push({ ...other, id: 'w-11111111', name: 'inner', n: 0, live: 0, places: [{ ...other.places[0], path: blank.path, show: blank.path }] });
    const o = await opened(at.blank), up = () => (phone ? o.hrefs('.ph-back') : way(o).slice(0, -1).map(x => x[1]));
    assert.deepStrictEqual(up(), [inner]);
    await o.go(at.ws); await o.go(at.blank);
    assert.deepStrictEqual(up(), [at.ws]);
    for (const [session, space, id] of [[at.s_round, at.other, SPACE.other], [at.s_list, at.ws, SPACE.ws]]) {
      await o.go(session);
      assert.deepStrictEqual(up(), [space, at.shop]);
      await o.go(at.shop);
      assert.deepStrictEqual(up(), [space]);
      if (!phone) assert.strictEqual(t.state.kept.find(k => k.id === o.one('#pjHead .kh-new').dataset.kfrom).space, id);
    }
  },
  // Whom the words at the bottom of a project's page are for: the project, or the one picked there. The line is that
  // project's own: what is begun in it, and for whom, is there again when one comes back, and on no other page; one that
  // was picked and written nothing for is not
  async pick() {
    const o = await opened(at.shop), { p, page } = o, to = () => p.run('dkLineTo()'), pick = async id => { await o.press('#dkTo'); await o.press(`[data-dk-to="${id}"]`); };
    assert.strictEqual(to(), mids.shop);
    await pick(mids.minutes);
    assert.strictEqual(to(), mids.minutes);
    await o.go(at.tools);
    assert.strictEqual(to(), mids.tools);
    await pick(mids.minutes);
    page.type(o.one('#dkSay'), 'for the minutes');
    await o.go(at.shop);
    assert.deepStrictEqual([to(), o.one('#dkSay').value], [mids.shop, '']);
    page.type(o.one('#dkSay'), 'for the shop');
    await o.go(at.tools);
    assert.deepStrictEqual([to(), o.one('#dkSay').value], [mids.minutes, 'for the minutes']);
    // (said, and another page opened before it is known to have got there: it did not, so it is in its own line again,
    // before what was written since, and still for the one it was for)
    page.fire('submit', o.one('#dkLine'));
    await o.go(at.shop);
    assert.deepStrictEqual([to(), o.one('#dkSay').value], [mids.shop, 'for the shop']);
    const sent = await p.answer('say', { ok: false, msg: 'busy' });
    assert.deepStrictEqual([sent.id, sent.text, to(), o.one('#dkSay').value], [mids.minutes, 'for the minutes', mids.shop, 'for the shop']);
    await o.go(at.tools);
    assert.deepStrictEqual([to(), o.one('#dkSay').value], [mids.minutes, 'for the minutes']);
    // (and there: gone from the line, with the one that was picked for it; the shop's words are the shop's still)
    page.fire('submit', o.one('#dkLine'));
    await p.answer('say', { ok: true });
    assert.deepStrictEqual([to(), o.one('#dkSay').value], [mids.tools, '']);
    await o.go(at.shop);
    assert.strictEqual(o.one('#dkSay').value, 'for the shop');
  },
  // A task written down on a workspace's page is of the project that comes first there; of the one that did when it was
  // begun, if another does by the time it is put down
  async meant() {
    const next = structuredClone(t.state), of = id => next.kept.find(k => k.id === id), till = of(ids.till);
    Object.assign(of(ids.talk), { live: till.live, state: 'waiting' });
    Object.assign(till, { live: null, state: 'stopped' });
    next.sessions[0].kept = ids.talk;
    const o = await opened(`${at.ws}/tasks`), { p, page } = o, place = () => p.run(`tdBoxPlace('w:${SPACE.ws}').matter`), on = async state => { p.state(state); await o.answer(); return place(); };
    assert.deepStrictEqual([place(), await on(next), await on(t.state)], [mids.shop, mids.minutes, mids.shop]);
    page.type(o.one('[data-td-in]'), 'Count the till');
    assert.strictEqual(await on(next), mids.shop);
    page.key('Enter');
    await p.quiet();
    const sent = await p.answer('add', { ok: false, msg: 'busy' });
    assert.deepStrictEqual([sent.title, sent.matter], ['Count the till', mids.shop]);
  },
  // The page of one put away, which no list has: its project is said there, and is the way up from it
  async away() {
    const o = await opened(at.s_away), { p } = o;
    assert(!t.state.kept.some(k => k.id === ids.away));
    while (p.waiting('/api/kept')) await p.answer('/api/kept', t.away);
    await o.answer();
    assert.deepStrictEqual(phone ? o.all('.ph-back').map(a => [a.textContent, a.attrs.href]) : way(o).slice(0, 2), [['ws', at.ws], ['shop', at.shop]]);
  },
  // A list that is open stays as far down as it was, and the keys on their row, as things change; a page of files, of the
  // package or of the record stays as it is when the window is turned, in the frame of that window
  async still() {
    const o = await opened(at.s_round), { p, page } = o, moves = moving(p), on = () => page.active.attrs.href;
    if (!phone) {
      o.one('[data-plway=session]').focus();
      page.key('Enter'); page.key('ArrowUp');
      assert.strictEqual(on(), at.s_list);
      o.one('#kwL').scrollTop = 72;
      moves(); await o.answer();
      assert.deepStrictEqual([on(), o.one('#kwL').scrollTop], [at.s_list, 72]);
      // (shut, the keys are on the button that opened it, and stay there: pressed again it opens again)
      page.key('Escape');
      moves(); await o.answer();
      assert.strictEqual(page.active.attrs['data-plway'], 'session');
      page.key('Enter');
      assert.strictEqual(o.all('#kwL').length, 1);
      page.key('Escape');
    }
    for (const [x, box] of [['files', '.dk-page'], ['pack', '.dk-page'], ['said', '.dk-m']]) {
      await o.go(`${at.shop}/${x}`);
      const el = o.one(box);
      for (const small of [!phone, phone]) {
        p.turn(small); await o.answer();
        assert.deepStrictEqual([o.one(box) === el, o.all('.dk.pj.ph').length, o.all('#pjHead.ph-head').length], [true, +small, +small], x);
      }
    }
  },
  // What is read stays under the person's eyes as things change (`lay`: the page has places, as Safari's have them). At the
  // end of a page a part written anew does not pull it up; a row more, or a part less, above what is in sight moves the page
  // along with it; with the head of that part in sight the row more is to be seen. The list beside it stands as it stood too
  async stays() {
    const more = structuredClone(t.state), round = more.kept.find(k => k.id === ids.round), o = await opened(at.shop), { p, page } = o, moves = moving(p);
    const PAGES = '.pj-over, .kp-scroll, .ph-scroll, .ks-list', posted = structuredClone(t.state);
    more.kept.push({ ...round, id: 's-0000beef', name: '', title: 'One more of them', live: null });
    posted.boards = { ...posted.boards, [keys.shop]: { unread: 0, last: { at: Date.now() / 1000, from: 'till', text: 'said just now' } } };
    page.lay(PAGES);
    const box = () => o.all('.pj-over, .kp-scroll, .ph-scroll')[0], y = e => e.getBoundingClientRect().top;
    const eyes = () => { const m = box(), n = {}; return new Map(m.querySelectorAll('.pj-e, .pl-s, .wk-row, .ph-row, .pl-r').map(e => { const k = e.textContent.replace(/\d+ (分钟|小时|天)|刚刚/g, '').trim(); n[k] = (n[k] || 0) + 1; return [`${n[k]} ${k}`, y(e) - y(m)]; }).filter(([, at]) => at >= 0 && at < 100)); };
    // (PART was written anew and nothing of what was in sight has moved; HOW MUCH: the page itself, along with what is above)
    const same = async (act, part, howMuch, what) => {
      const was = eyes(), top = box().scrollTop;
      page.wrote = [];
      act(); await o.answer();
      const now = eyes();
      assert(was.size && page.wrote.some(e => e.id === part), `${what}: ${was.size} in sight, written: ${page.wrote.map(e => e.id)}`);
      assert.deepStrictEqual([[...now].filter(([k]) => was.has(k)), box().scrollTop - top], [[...was], howMuch], what);
    };
    const row = 60, sess = o.one('#pjSess'), high = sess.getBoundingClientRect().height;
    box().scrollTop = 1e6;
    await same(moves, 'pjSess', 0, 'at the end, a session at rest');
    await same(() => p.state(more), 'pjSess', row, 'at the end, a session more');
    assert.strictEqual(sess.getBoundingClientRect().height, high + row);
    await same(() => p.state(t.state), 'pjSess', -row, 'at the end, that session gone');
    // (between two that are in sight, and with the head of the part in sight, the page stands still: what is new is to be seen)
    const late = o.one('#pjLate'), from = late.getBoundingClientRect().top - box().getBoundingClientRect().top + box().scrollTop;
    for (const [state, el, top, by] of [[more, sess, high - 130, row], [posted, late, from, 40]]) {
      const was = el.getBoundingClientRect().height;
      box().scrollTop = top;
      p.state(state); await o.answer();
      assert.deepStrictEqual([el.getBoundingClientRect().height, box().scrollTop], [was + by, top], el.id);
      p.state(t.state); await o.answer();
    }
    // (a button at the upper edge, the last of its part in sight: what it brings out is to be seen)
    const long = structuredClone(t.matter.shop);
    long.said = Array.from({ length: 30 }, (_, i) => ({ ...long.said[0], n: i + 1, at: long.said[0].at - i * 60, text: `said ${i}` }));
    const said = x => p.run(`DK.m[${JSON.stringify(mids.shop)}].v = ${JSON.stringify(x)}; render()`);
    said(long);
    o.one('#dkBrief').innerHTML = '<p>its things</p>'.repeat(9);
    const all = () => o.one('[data-pj-all]');
    box().scrollTop += all().getBoundingClientRect().top - box().getBoundingClientRect().top + 5;
    const edge = box().scrollTop;
    assert.strictEqual(all().getBoundingClientRect().top - box().getBoundingClientRect().top, -5);
    await o.press(all());
    assert.deepStrictEqual([o.all('#pjLate .pj-e').length > 20, box().scrollTop], [true, edge]);
    await o.press(all());
    said(t.matter.shop);
    // (in a list that is all of the page, and the page of a workspace)
    await o.go(`${at.shop}/sessions`);
    page.lay(PAGES, 50);
    box().scrollTop = 1e6;
    await same(() => p.state(more), 'pjList', row, 'at the end of the list, a session more above');
    await o.go(at.ws);
    page.lay(PAGES);
    p.state(t.state); await o.answer();
    box().scrollTop = 1e6;
    moves();
    await same(moves, 'spBody', 0, 'at the end of a workspace');
    if (phone) return;
    const ks = page.body.querySelector('#ks'), proto = Object.getPrototypeOf(ks), was = Object.getOwnPropertyDescriptor(proto, 'scrollTop'), there = [];
    Object.defineProperty(proto, 'scrollTop', { ...was, set(v) { if (v && this.is('.ks-list')) there.push(ks.querySelectorAll('.dk-swap').length); was.set.call(this, v); } });
    ks.querySelector('.ks-list').scrollTop = 60;
    moves(); await o.answer();
    assert.deepStrictEqual([ks.querySelector('.ks-list').scrollTop, there], [60, [1, 1]]);
    // (beside a session what is known of it, written anew each minute, a plugin's part in it with the rest)
    await o.go(at.s_till);
    page.lay('.kp-info');
    const info = o.one('#kpInfo'), text = info.textContent;
    const under = info.querySelector('[data-td]').getBoundingClientRect().bottom - info.getBoundingClientRect().top;
    for (const top of [150, under + 5, 1e6]) {
      info.scrollTop = top;
      const from = info.scrollTop;
      page.wrote = [];
      p.run('delete sig.kinfo; render()');
      assert.deepStrictEqual([page.wrote.includes(info), info.textContent, info.scrollTop], [true, text, from]);
    }
  },
  // The record where the original stands under the tree, as on a phone: what is picked is brought into sight, the way back is
  // back to the row it was picked at, and a sentence more in the record moves neither
  async back() {
    const o = await opened(`${at.shop}/said`), { p, page } = o, y = e => e.getBoundingClientRect().top;
    page.lay('.dk-m');
    await o.press('[data-dk-node=settled]');
    const m = o.one('.dk-m'), row = () => o.all('#dkTree a[href]').filter(a => /\/d\//.test(a.attrs.href)).pop();
    assert(row(), 'nothing to pick');
    m.scrollTop += y(row()) - y(m) - 40;
    const top = m.scrollTop, { href } = row().attrs;
    assert(top > 0);
    await o.go(href);
    assert.deepStrictEqual([o.one('.dk-m') === m, y(o.one('#dkOrig')) <= y(m) + 60], [true, true]);
    const read = y(o.one('#dkOrig'));
    const longer = structuredClone(t.matter.shop); longer.settled.push({ ...longer.settled[0], id: '0123456789', what: 'one more, settled by them' });
    p.run(`DK.m[${JSON.stringify(mids.shop)}].v = ${JSON.stringify(longer)}`); p.run('render()');
    assert.deepStrictEqual([o.see('#dkTree').join('').includes('one more, settled by them'), y(o.one('#dkOrig'))], [true, read]);
    p.run(`DK.m[${JSON.stringify(mids.shop)}].v = ${JSON.stringify(t.matter.shop)}`); p.run('render()');
    await o.go(`${at.shop}/said`);
    assert.strictEqual(o.one('.dk-m').scrollTop, top);
  },
  // A workspace's name being written: it stays under the person's hands, it is that workspace's whichever page is up when
  // it is done; and one deleted while another page is up leaves that page alone. One that is gone says so on any page
  async named() {
    const o = await opened(at.ws), { p, page } = o, moves = moving(p);
    p.world.confirm = () => true;
    await o.press('h1[data-sprename]');
    assert.deepStrictEqual([page.active.id, page.active.value, page.active.selectionEnd], ['spRename', 'ws', 2]);
    page.type(page.active, 'garden');
    moves(); await o.answer();
    assert.deepStrictEqual([page.active.id, page.active.value], ['spRename', 'garden']);
    p.turn(!phone); await o.answer();
    assert.deepStrictEqual([page.active.id, page.active.value, page.active.selectionStart], ['spRename', 'garden', 6]);
    p.turn(phone); await o.answer();
    const field = o.one('#spRename');
    p.run(`location.hash = ${JSON.stringify(at.other)}`); p.tell('hashchange', {}); await o.answer();
    assert.strictEqual(o.all('#spRename').length, 0, 'the other workspace has its own name');
    page.fire('focusout', field);
    assert.deepStrictEqual(await p.answer('rename', { ok: true }), { do: 'rename', id: SPACE.ws, name: 'garden' });
    await o.go(`${at.ws}/folders`);
    await o.press('[data-spdel]');
    await o.go(at.other);
    assert.strictEqual((await p.answer('delete', { ok: true })).id, SPACE.ws);
    assert.strictEqual(o.hash(), at.other);
    for (const x of ['#/w/w-00000000', '#/w/w-00000000/tasks', at.other, '#/w/w-00000000']) {
      await o.go(x);
      assert.strictEqual(o.body.querySelector('#view').textContent.includes('没有这个工作区了'), x !== at.other, x);
    }
  },
  async many() {
    const o = await opened(at.ws), { page } = o;
    const n = t.state.spaces.length && Object.values(t.state.projects).filter(p => p.name.startsWith('part-')).length;
    assert(n > 20, String(n));
    await o.go(at.s_round);
    await o.press('[data-plway=project]');
    const names = () => o.all('.kw-l .kw-r').map(a => a.querySelector('.nm').textContent);
    assert.strictEqual(names().length, n + 3);
    // (the keyboard is in the field: what is typed narrows the list, Enter goes to the first, and a drawing takes nothing of it away)
    assert.strictEqual(page.active.id, 'kwQ');
    page.write('part-1');
    assert.deepStrictEqual([...new Set(names().map(x => x.slice(0, 6)))], ['part-1']);
    o.p.run('render()');
    assert.deepStrictEqual([page.active.id, page.active.value], ['kwQ', 'part-1']);
    page.write('2');
    assert.deepStrictEqual(names(), ['part-12']);
    page.write('zz');
    assert(o.one('.kw-l').textContent.includes('没有这个名字的'));
    page.key('Escape');
    assert.strictEqual(o.all('.kw-menu').length, 0);
    // (one that stands behind the list's "N more" is brought out of it while it is open, and marked)
    const last = Object.values(t.state.projects).find(p => p.name === 'part-22').matter, side = () => o.body.querySelector('#ks').querySelectorAll('.ks-row.pj, .ks-ph.on').map(e => e.textContent.replace(/\s+/g, ' ').trim());
    await o.go(at.ws);
    const rows = () => o.body.querySelector('#ks').querySelectorAll('.ks-row').length, before = rows();
    assert.deepStrictEqual(side(), []);
    await o.go(`#/m/${last}`);
    assert(side().length === 1 && side()[0].startsWith('part 22') && rows() === before + 1, `${side()} ${rows()} ${before}`);
    // (found by one's name on the page of all of them, too: those with sessions first)
    await o.go(at.ws);
    assert(o.all('.pl-r').length >= n, String(o.all('.pl-r').length));
  },
};
// (a part of the page that fails is left out and written down there: here it is a fault)
const wrong = [], said = console.error;
console.error = (...a) => { wrong.push(a[0]); said(...a); };
SCENES[t.scene]().then(() => { assert.strictEqual(wrong.length, 0, String((wrong[0] || {}).stack || wrong[0])); console.log('"ok"'); }).catch(e => { said(e && e.stack || e); process.exit(1); });
