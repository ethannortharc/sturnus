// The whole page as a browser loads it (crates/deck/tests/whole_page.js) with this plugin's script, for tests/frame.rs:
// what goes through more than one script. Opened at its addresses, before and after the deck's first word, and with the
// plugin off; the agents' list beside it; and a task given to a new session by either form.
//
// stdin: {"root": the repository, "scene": which, and what that one is told}
// stdout: "ok", or it ends with what was not so. One page a run: several in one process share what the engine has learned
// of their globals, and one then does not see what another had not
'use strict';

const assert = require('assert');
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const frame = (plugins = []) => require('../../deck/tests/whole_page.js')({ root: input.root, plugins });

const MINE = 'crates/todo/web/todo.js', MARK = `<xss a="1">&'`;
const NOTED = { id: 't-0a1b2c', title: `Write ${MARK}`, scope: 'p', sessions: [], at: 19, shown: 'todo' };
const list = (rows = [], n = 1, more = {}) => ({ ok: true, rev: `0123abcd.${n}.20810`, today: '2026-12-23', week: '2026-12-21', rows, done: [], done_today: 0, done_week: 0, done_shown_of: 0, places: [], lists: [], ...more });
const row = more => ({ id: 'd-00aa11bb22', title: 'Buy milk', note: '', day: '2026-12-23', span: 'day', every: '', at: 'today', ...more });
const go = async (p, to) => { p.run(`location.hash = ${JSON.stringify(to)}`); p.tell('hashchange', {}); await p.quiet(); };
const toasts = p => { p.run("var toasted = []; { const was = toast; toast = (m, ok) => { toasted.push(m); return was(m, ok); }; }"); return () => [...p.run('toasted.splice(0)')]; };

const SCENES = {
  // The page is the person's at #/tasks and the agents' at #/tasks/agents, whichever comes first, the plugin's script or
  // the deck's first word; without the plugin both are the agents' list, whole
  async places({ phone, when, at }) {
    const p = frame(['apps', 'publish', 'usage', 'overlap', 'push', 'news', 'companion', 'machine', 'tools'])(phone, at), { body } = p.real({ view: '' });
    const is = () => [!!body.querySelector('#tdIn-page'), !!body.querySelector('#taskList') && !!body.querySelector('[data-task="t-0a1b2c"]')];
    p.run('build()');  // (as the page's own scripts have built it, before a plugin's are there)
    if (when === 'before') p.load(MINE);
    p.state({ tasks: [NOTED] });
    if (when === 'after') p.load(MINE);
    p.run('render(); render()');
    const html = body.querySelector('#view').innerHTML;
    assert.deepStrictEqual(is(), when === 'off' || at === '#/tasks/agents' ? [false, true] : [true, false], html.slice(0, 300));
    assert(!html.includes('<xss'));
    if (when === 'off') return assert(!body.querySelector('.td-tabs'));
    // (each says which of the two it is, once, and leads to the other)
    for (const to of [at, '#/tasks/agents', '#/tasks', '#/tasks/agents']) {
      await go(p, to);
      assert.deepStrictEqual(is(), to === '#/tasks' ? [true, false] : [false, true], to);
      assert.deepStrictEqual(body.querySelectorAll('.td-tabs a').map(a => [a.attrs.href, a.classList.contains('on')]), [['#/tasks', to === '#/tasks'], ['#/tasks/agents', to !== '#/tasks']]);
    }
    // (drawn again it is not built anew: what is written there stays)
    const was = body.querySelector('.td-top');
    p.run('render(); render()');
    assert.strictEqual(body.querySelector('.td-top'), was);
  },
  // A task more at the head of the list, put there elsewhere: what is read further down stays under the eyes, the page goes
  // along; with the head of the list in sight the page stands still, and the new one is seen. (The page has places here, and
  // loses them as Safari's does: small_page.js's `lay`)
  async stays({ phone }) {
    const p = frame()(phone, '#/tasks'), page = p.real({ view: '' }), { body } = page, id = n => `d-000000000${n}`;
    const rows = [1, 2, 3, 4, 5, 6, 7].map(n => row({ id: id(n), title: `Thing ${n}` })), more = [row({ id: id(9), title: 'One more' }), ...rows];
    p.load(MINE); p.state({ tasks: [] });
    await p.answer('/api/todo', list(rows)); p.run('render()');
    page.lay('.page');
    const m = body.querySelector('.page'), l = body.querySelector('.td-l'), y = n => l.querySelector(`[data-td-row="${id(n)}"]`).getBoundingClientRect().top;
    const read = async (all, n) => { const f = p.run('tdLoad(true)'); await p.quiet(); await p.answer('/api/todo', list(all, n)); await f; p.run('render()'); };
    const high = y(2) - y(1);
    m.scrollTop = 1e6;
    for (const [all, n, by] of [[more, 2, high], [rows, 3, -high]]) {
      const [top, was] = [m.scrollTop, y(7)];
      await read(all, n);
      assert.deepStrictEqual([m.scrollTop, y(7)], [top + by, was]);
    }
    m.scrollTop += l.getBoundingClientRect().top - m.getBoundingClientRect().top;
    const top = m.scrollTop;
    assert(top > 0);
    await read(more, 4);
    assert.deepStrictEqual([m.scrollTop, y(1) - y(9)], [top, high]);
  },
  // The agents' list opened at its address: the person's is read for it, so that a task taken over already says so; the
  // button only puts it on the list, and does not open the task; and what was asked for that page is not written into
  // another one gone to meanwhile
  async agents() {
    const p = frame()(false, '#/tasks/agents'), page = p.real({ view: '' }), { body } = page;
    p.load(MINE); p.state({ tasks: [NOTED, { ...NOTED, id: 't-0a1b2d' }] });
    const told = toasts(p), can = () => body.querySelectorAll('[data-td-take]').map(b => b.dataset.tdTake);
    assert.strictEqual(p.waiting('/api/todo'), 1);
    await p.answer('/api/todo', list([row({ src: 't-0a1b2d' })]));
    assert.deepStrictEqual([can(), body.querySelectorAll('.task-do.on').length], [['t-0a1b2c'], 1]);
    p.asked.length = 0;
    page.press(body.querySelector('[data-td-take]'));
    await p.quiet();
    assert.deepStrictEqual(p.asked, ['/api/todo']);
    const id = 'd-00000000ff', sent = await p.answer('add', { ok: true, id, view: list([row({ src: 't-0a1b2d' }), row({ id, src: 't-0a1b2c' })], 2) });
    assert.deepStrictEqual([sent.src, sent.to], ['t-0a1b2c', 'week']);
    assert.deepStrictEqual([can(), body.querySelectorAll('.task-do.on').length], [[], 2]);
    // (a click on the row itself opens the task as ever)
    p.asked.length = 0;
    page.press(body.querySelector('[data-task="t-0a1b2c"]'));
    await p.quiet();
    assert.deepStrictEqual(p.asked, ['/api/task?id=t-0a1b2c']);
    // (asked for the ones that are over, and gone to the other page before the answer)
    const late = p.run('TF.show = "closed"; taskFetch()');
    await go(p, '#/tasks');
    await p.answer('/api/tasks', { tasks: [NOTED] });
    await late;
    assert(!!body.querySelector('#tdIn-page') && !body.querySelector('#taskList'));
    told();
  },
  // The agents' list left while it showed the archived ones, and opened again: they are read again, and shown
  async archived({ phone }) {
    const p = frame()(phone, '#/tasks/agents'), page = p.real({ view: '' }), { body } = page, old = { ...NOTED, title: 'Long over', shown: 'done', archived: true };
    p.load(MINE); p.state();
    p.run('build(); render()');
    const shown = () => body.querySelectorAll('[data-task]').map(r => r.dataset.task);
    page.press(body.querySelector('[data-task-show="archived"]'));
    await p.quiet(); await p.answer('/api/tasks', { tasks: [old] });
    assert.deepStrictEqual(shown(), [old.id]);
    await go(p, '#/tasks'); assert(body.querySelector('#tdIn-page') && !shown().length);
    await go(p, '#/tasks/agents');
    assert.strictEqual(p.waiting('/api/tasks'), 1, String(p.asked)); await p.answer('/api/tasks', { tasks: [old] });
    p.run('render(); render()');
    assert.deepStrictEqual([shown(), p.run('TF.show'), p.waiting('/api/tasks')], [[old.id], 'archived', 0]);
    // (another list, or other words, asked for before that one is there: what was asked for last is what is shown, whichever comes last)
    const over = { ...NOTED, id: 't-0a1b2d', title: 'Over', shown: 'done' }, found = { ...NOTED, id: 't-0a1b2e', title: 'Found' };
    await go(p, '#/tasks'); await go(p, '#/tasks/agents');
    page.press(body.querySelector('[data-task-show="closed"]')); await p.quiet();
    assert.deepStrictEqual(p.urls('/api/tasks').map(u => u.includes('archived=1')), [true, false]);
    await p.answer('/api/tasks', { tasks: [over] }, 1); await p.answer('/api/tasks', { tasks: [old] });
    p.run('render(); render()');
    assert.deepStrictEqual([shown(), p.run('TF.show')], [[over.id], 'closed']);
    const type = async q => { p.world.setTimeout = f => { f(); }; const el = body.querySelector('#taskQ'); el.value = q; page.fire('input', el); p.world.setTimeout = () => {}; await p.quiet(); };
    await type('Fou'); await type('');
    await p.answer('/api/tasks', { tasks: [over] }, 1); await p.answer('/api/tasks', { tasks: [found] });
    assert.deepStrictEqual([shown(), p.waiting('/api/tasks')], [[over.id], 0]);
  },
  // On a phone the form of a new session has the folder of the task's project: read first, when it is not known yet; not
  // found, it has none, and nothing is started in the folder used last
  async phone_form() {
    const p = frame()(true, '#/tasks', { kept: { 'deck.newCwd': '"/w/previous"' } }), { body } = p.real({ view: '', newSess: '<div id="newBody"></div>' });
    const form = body.querySelector('#newSess'), field = id => body.querySelector(id), at = matter => row({ matter, where: 'Other' });
    form.hidden = true;
    p.load(MINE); p.state();
    const told = toasts(p);
    await p.answer('/api/todo', list([at('m-other')]));
    const open = async (x, projects) => {
      p.run('closeOverlays()');
      const opened = p.run(`tdNewSession(${JSON.stringify(x)}, '')`);
      await p.quiet();
      await p.answer('/api/todo', { ok: true, matter: x.matter || '', day: '', brief: 'Buy milk' });
      if (projects) { assert.strictEqual(form.hidden, true); await p.answer('/api/agents', { ok: true, agents: [], projects }); }
      await opened;
      assert.strictEqual(form.hidden, false);
      return [field('#nsCwd').value, field('#nsPrompt').value];
    };
    assert.strictEqual(p.run('AG.j'), null);
    assert.deepStrictEqual(await open(at('m-other'), [{ id: 'm-other', title: 'Other', path: '/w/other' }]), ['/w/other', 'Buy milk']);
    // (known by now: not asked again)
    p.asked.length = 0;
    assert.deepStrictEqual(await open(at('m-other')), ['/w/other', 'Buy milk']);
    assert(!p.asked.some(x => x.startsWith('/api/agents')), String(p.asked));
    told();
    assert.deepStrictEqual(await open(at('m-gone'), []), ['', 'Buy milk']);
    assert(told().some(x => x.includes('没找到这个项目的目录')));
    if (field('#nsGroup')) field('#nsGroup').value = 'g';
    await p.run('submitNew()');
    assert(!p.asked.includes('/api/new'), String(p.asked));
    assert.deepStrictEqual(told(), ['先选一个目录']);
    // (one of no project: the folder used last, as from anywhere else)
    assert.deepStrictEqual(await open(row()), ['/w/previous', 'Buy milk']);
  },
  // A phone's form closed while its session is being started, and opened for another task: the session is of the task it
  // was started for, and the second form stays as it is
  async phone_twice() {
    const p = frame()(true, '#/tasks'), { body } = p.real({ view: '', newSess: '<div id="newBody"></div>' }), field = id => body.querySelector(id);
    const A = row({ id: 'd-1111111111', title: 'A' }), B = row({ id: 'd-2222222222', title: 'B' });
    p.load(MINE); p.state();
    await p.answer('/api/todo', list([A, B]));
    const open = async x => {
      const opened = p.run(`tdNewSession(${JSON.stringify(x)}, '')`);
      await p.quiet();
      await p.answer('/api/todo', { ok: true, matter: '', day: '', brief: `${x.title}\n\namail todo ready ${x.id} "…"` });
      await opened;
      if (field('#nsGroup')) field('#nsGroup').value = 'g';
    };
    await open(A);
    const starting = p.run('submitNew()');
    await p.quiet();
    p.run('closeOverlays()');
    await open(B);
    field('#nsName').value = 'being written';
    const sent = await p.answer('/api/new', { ok: true, kept: 's-a' });
    assert(sent.prompt.startsWith('A\n'), sent.prompt);
    await starting;
    const g = await p.answer('give', { ok: true, view: list([A, B], 2) });
    assert.deepStrictEqual([g.id, g.kept, p.waiting('give')], ['d-1111111111', 's-a', 0]);
    assert.deepStrictEqual([body.querySelector('#newSess').hidden, field('#nsName').value, field('#nsGo').disabled], [false, 'being written', false]);
    assert(field('#nsPrompt').value.startsWith('B\n'));
  },
  // Two asked for one after the other, and the first one's words come last: the form that is open by then stays as it is.
  // And words that only quote the line an agent runs, written by the person, give a task to nobody
  async phone_late({ project }) {
    const p = frame()(true, '#/tasks'), page = p.real({ view: '', newSess: '<div id="newBody"></div>' }), { body } = page, field = id => body.querySelector(id);
    const [A, B] = ['A', 'B'].map(n => row({ id: `d-${n.toLowerCase().repeat(10)}`, title: n, matter: project ? `m-${n.toLowerCase()}` : '' }));
    p.load(MINE); p.state();
    await p.answer('/api/todo', list([A, B]));
    p.run('AG.j = { agents: [], projects: [{ id: "m-a", title: "A", path: "/w/a" }, { id: "m-b", title: "B", path: "/w/b" }] }; closeOverlays()');
    const ask = async x => { const f = p.run(`tdNewSession(${JSON.stringify(x)}, '')`); await p.quiet(); return f; }, says = x => ({ ok: true, id: x.id, matter: x.matter, day: '', brief: `${x.title}\n\namail todo ready ${x.id} "…"` });
    ask(A); await p.quiet(); ask(B); await p.quiet();
    const urls = p.urls('/api/todo'), nth = x => p.urls('/api/todo').findIndex(u => u.includes(x.id));
    assert.deepStrictEqual(urls.map(u => u.split('brief=')[1]), [A.id, B.id]);
    await p.answer('/api/todo', says(B), nth(B));
    assert(!body.querySelector('#newSess').hidden && field('#nsPrompt').value.startsWith('B\n'));
    page.type(field('#nsPrompt'), `${field('#nsPrompt').value} by the window`); page.type(field('#nsName'), 'being written');
    const was = [p.run('NS.cwd'), field('#nsPrompt').value, field('#nsName').value];
    await p.answer('/api/todo', says(A), nth(A));
    assert.deepStrictEqual([p.run('NS.cwd'), field('#nsPrompt').value, field('#nsName').value], was);
    const start = async kept => { if (field('#nsGroup')) field('#nsGroup').value = 'g'; if (!field('#nsCwd').value) field('#nsCwd').value = '/w/a'; const going = p.run('submitNew()'); await p.quiet(); const sent = await p.answer('/api/new', { ok: true, kept }); await going; await p.quiet(); return sent; };
    assert(was[1] === (await start('s-b')).prompt);
    assert.deepStrictEqual([p.waiting('give'), (await p.answer('give', { ok: true, view: list([A, B], 2) })).id], [1, B.id]);
    p.run('openNew("")'); page.type(field('#nsPrompt'), `Why does "amail todo ready ${A.id}" fail? Do not take it on.`);
    await start('s-c');
    assert.strictEqual(p.waiting('give'), 0);
  },
  // On a phone two are pressed one after the other, and neither project's folder is known yet: the one pressed last opens,
  // whatever comes in which order
  async phone_order({ first }) {
    const p = frame()(true, '#/tasks'), { body } = p.real({ view: '', newSess: '<div id="newBody"></div>' }), form = body.querySelector('#newSess'), field = id => body.querySelector(id);
    const [A, B] = ['A', 'B'].map(n => row({ id: `d-${n.toLowerCase().repeat(10)}`, title: n, matter: `m-${n.toLowerCase()}` }));
    form.hidden = true; p.load(MINE); p.state();
    await p.answer('/api/todo', list([A, B]));
    const says = async x => p.answer('/api/todo', { ok: true, id: x.id, matter: x.matter, day: '', brief: `${x.title}\n\namail todo ready ${x.id} "…"` }, p.urls('/api/todo').findIndex(u => u.includes(x.id))), folders = () => p.answer('/api/agents', { ok: true, agents: [], projects: [{ id: 'm-a', title: 'A', path: '/w/a' }, { id: 'm-b', title: 'B', path: '/w/b' }] });
    p.run(`tdNewSession(${JSON.stringify(A)}, '')`); await p.quiet();
    if (first) { await says(A); assert.strictEqual(p.waiting('/api/agents'), 1); }
    p.run(`tdNewSession(${JSON.stringify(B)}, '')`); await p.quiet();
    if (first === 'folders') { await folders(); assert.strictEqual(form.hidden, true, 'the first one opened'); }
    await says(B);
    if (!first) await says(A);
    while (p.waiting('/api/agents')) await folders();
    assert.deepStrictEqual([form.hidden, p.run('NS.cwd'), field('#nsPrompt').value.slice(0, 2)], [false, '/w/b', 'B\n']);
  },
  // One that repeats, started on a phone; its form is shut, its day is over meanwhile, and it is started for the next one
  // too: each session has the day it was started for, however late the first one is there
  async phone_next() {
    const p = frame()(true, '#/tasks'), { body } = p.real({ view: '', newSess: '<div id="newBody"></div>' }), field = id => body.querySelector(id), told = toasts(p);
    const on = (day, note = '') => row({ every: 'day', day, note, at: day.endsWith('23') ? 'today' : 'again' });
    p.load(MINE); p.state(); await p.answer('/api/todo', list([on('2026-12-23')]));
    const open = async x => { const opened = p.run(`tdNewSession(${JSON.stringify(x)}, ${JSON.stringify(x.day)})`); await p.quiet(); await p.answer('/api/todo', { ok: true, matter: '', day: x.day, brief: `${x.title}${x.note && '\n\n' + x.note}\n\namail todo ready ${x.id} "…"` }); await opened; if (field('#nsGroup')) field('#nsGroup').value = 'g'; if (!field('#nsCwd').value) field('#nsCwd').value = '/w/a'; };
    await open(on('2026-12-23')); const first = p.run('submitNew()'); await p.quiet(); p.run('closeOverlays()');
    const next = on('2026-12-24', 'the new ones only'), read = p.run('tdLoad(true)'); await p.quiet(); await p.answer('/api/todo', list([next], 2)); await read;
    await open(next); const was = field('#nsPrompt').value; assert(was.includes('the new ones only'));
    await p.answer('/api/new', { ok: true, kept: 's-first' }); await first;
    const late = await p.answer('give', { ok: false, msg: 'that one is over', view: list([next], 2) });
    assert.deepStrictEqual([late.kept, late.day, field('#nsPrompt').value, told().filter(x => x.includes('that one is over')).length], ['s-first', '2026-12-23', was, 1]);
    const second = p.run('submitNew()'); await p.quiet(); const sent = await p.answer('/api/new', { ok: true, kept: 's-next' }); await second;
    const g = await p.answer('give', { ok: true, view: list([next], 3) });
    assert.deepStrictEqual([sent.prompt, g.kept, g.day, p.waiting('give')], [was, 's-next', '2026-12-24', 0]);
  },
  // The page's form left with one task's words in it, and opened for another: it has the second's words alone, and what
  // the person had written there before either; the session is the second's. `same`: both are of one project. Of two, each
  // has a form of its own, and what is written in the one is not in the other
  async wide_form({ same }) {
    const p = frame()(false, '#/tasks'), page = p.real({ view: '', ks: '', crumbs: '', toasts: '', rail: '', side: '', conn: '<span></span>' }, true), text = () => page.body.querySelector('#knText');
    const two = same ? 'm-one' : 'm-two', dir = same ? '/w/one' : '/w/two', put = same ? 1 : 0;
    p.load(MINE); p.state();
    const told = toasts(p), all = (n = 1) => list([row({ id: 'd-1111111111', title: 'A', matter: 'm-one' }), row({ id: 'd-2222222222', title: 'B', matter: two })], n);
    // (the list, each time the page asks for it)
    const lists = async () => { for (let n; await p.quiet(), (n = p.urls('/api/todo').findIndex(u => !u.includes('brief='))) >= 0;) await p.answer('/api/todo', all(), n); };
    await lists();
    p.run('AG.j = { agents: [], projects: [{ id: "m-one", title: "One", path: "/w/one" }, { id: "m-two", title: "Two", path: "/w/two" }] }');
    const open = async (matter, title, id) => {
      const opened = p.run(`tdNewSession(${JSON.stringify(row({ matter, title, id }))}, '')`);
      await lists();
      await p.answer('/api/todo', { ok: true, matter, day: '', brief: `${title}\n\namail todo ready ${id} "…"` });
      await opened;
      p.tell('hashchange', {}); await p.quiet();
      return text().value;
    };
    // (started: what was sent, and which task its session then has, if any)
    const start = async kept => {
      const started = p.run('kStart()');
      await p.quiet();
      const sent = await p.answer('/api/new', { ok: true, kept });
      while (p.waiting('/api/state')) await p.answer('/api/state', p.run('S'), 0, 304);
      await started; p.tell('hashchange', {}); await p.quiet();  // (its page is gone to)
      return [sent, p.waiting('give') ? await p.answer('give', { ok: true, view: all(2) }) : null, p.waiting('give')];
    };
    p.run('kWordsFor(""); KV.words = "words for no project"; kWordsFor("m-one"); KV.words = "my own words"');
    assert.strictEqual(await open('m-one', 'A', 'd-1111111111'), 'my own words\nA\n\namail todo ready d-1111111111 "…"');
    await go(p, '#/tasks');
    const words = await open(two, 'B', 'd-2222222222'), own = same ? 'my own words\n' : '';
    assert.strictEqual(words, `${own}B\n\namail todo ready d-2222222222 "…"`);
    assert.deepStrictEqual([p.run('KN.on'), p.run('KN.dir')], [two, dir]);
    const [sent, g, more] = await start('s-b');
    assert.deepStrictEqual([sent.prompt, sent.matter, sent.cwd], [words, two, dir]);
    assert.deepStrictEqual([g.id, g.kept, more, told()], ['d-2222222222', 's-b', 0, []]);
    // (written on, left, and opened for another: that one has its own words alone, it is said where the others are, and
    // they are there when the first one's form is opened again, whose session it then is)
    const type = t => page.type(text(), t), mine = 'A, with a picture\n\namail todo ready d-1111111111 "…"';
    assert.strictEqual(await open('m-one', 'A', 'd-1111111111'), `${same ? '' : 'my own words\n'}A\n\namail todo ready d-1111111111 "…"`);
    type(mine); await go(p, '#/tasks');
    assert.strictEqual(await open(two, 'B', 'd-2222222222'), 'B\n\namail todo ready d-2222222222 "…"');
    assert.strictEqual(told().filter(x => x.includes('改过的话先收着')).length, put);
    await go(p, '#/tasks');
    assert.strictEqual(await open('m-one', 'A', 'd-1111111111'), mine);
    const [again, of] = await start('s-a');
    assert.deepStrictEqual([again.prompt, again.matter, of.id, of.kept], [mine, 'm-one', 'd-1111111111', 's-a']);
    // (the line an agent runs, only quoted by the person: nobody is given anything)
    await go(p, '#/new/m-one'); type('Why does "amail todo ready d-1111111111 …" fail? Do not take it on.');
    assert.strictEqual((await start('s-c'))[1], null);
    // (its last line written over, or taken out: whose words they are is known all the same)
    for (const [last, has] of [['amail todo ready d-1111111111 "the table"', 's-a'], ['', null]]) {
      await go(p, '#/tasks'); await open('m-one', 'A', 'd-1111111111'); const mine = `A, for one side only${last && '\n\n' + last}`; type(mine); told();
      await go(p, '#/tasks'); assert.strictEqual(await open(two, 'B', 'd-2222222222'), 'B\n\namail todo ready d-2222222222 "…"');
      assert.strictEqual(told().filter(x => x.includes('改过的话先收着')).length, put);
      const [b, ofB] = await start('s-b'); assert.deepStrictEqual([b.prompt.includes('one side'), ofB.id, ofB.kept], [false, 'd-2222222222', 's-b']);
      await go(p, '#/tasks'); assert.strictEqual(await open('m-one', 'A', 'd-1111111111'), mine);
      const [a, ofA] = await start('s-a'); assert.deepStrictEqual([a.prompt, ofA && ofA.kept], [mine, has]);
      // (it was sent: the next form for it begins with the task's words)
      await go(p, '#/tasks'); assert.strictEqual(await open('m-one', 'A', 'd-1111111111'), 'A\n\namail todo ready d-1111111111 "…"'); type('');
    }
    // (emptied, the box holds nobody's words: what is written then is the person's, and stays above those of the next task)
    await go(p, '#/tasks'); await open('m-one', 'A', 'd-1111111111'); type(''); type('something else'); told();
    await go(p, '#/tasks'); assert.strictEqual(await open(two, 'B', 'd-2222222222'), `${same ? 'something else\n' : ''}B\n\namail todo ready d-2222222222 "…"`);
    if (!same) { await go(p, '#/tasks'); assert.strictEqual(await open('m-one', 'A', 'd-1111111111'), 'something else\nA\n\namail todo ready d-1111111111 "…"'); }
    assert.deepStrictEqual(told(), []);
    // (and all along what was begun for no project is in the form for none)
    await go(p, '#/'); assert.strictEqual(text().value, 'words for no project');
  },
};

let over = false;
process.on('exit', code => { if (code || over) return; console.error(`${JSON.stringify(input)}\nsomething in it waits, and nothing more comes`); process.exitCode = 1; });
SCENES[input.scene](input).then(() => { over = true; console.log('ok'); process.exit(0); }, e => { console.error(`${JSON.stringify(input)}\n${e.stack}`); process.exit(1); });
