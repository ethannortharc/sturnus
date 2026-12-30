// A file that is open on a matter's page 「页面和文件」 (web/files.js on the whole page), saved to the person's Drive, over
// what the deck's own code answers at each step, for tests/files.rs: what can be picked, what each press sends, how a
// copy on its way stands, what is asked, what is said when it was not made, and that the keyboard stays where it was.
//
// stdin: {"root": the repository, "id": the matter, "item": the file, "lists": {how it stands: what GET /api/files
//         answers then}, "acts": [[what is sent, what the deck answers], …] in this order}
// stdout: one object: each case's name → what was there
'use strict';

const input = JSON.parse(require('fs').readFileSync(0, 'utf8')), out = {}, { id, item, lists } = input;
const frame = require('./whole_page.js')({ root: input.root, plugins: [] });
const LIST = '/api/files', DRIVE = 'file_drive';

(async () => {
  const p = frame(false, `#/m/${id}/files/${item}`), page = p.real({ view: '' });
  // (what a browser has and the small page does not)
  const El = Object.getPrototypeOf(page.body);
  El.addEventListener = () => {};
  El.getBoundingClientRect = () => ({ top: 0, bottom: 0, left: 0, width: 0, height: 0 });
  p.document.createElement = tag => page.make(tag);  // (what the file is drawn into: that is asked for, and not answered here)
  p.state();
  const said = [], copied = [];
  p.world.testSaid = (msg, ok) => said.push(ok === false ? 'no: ' + msg : msg);
  p.world.testCopied = text => { copied.push(text); return Promise.resolve(true); };
  p.run('toast = testSaid; toClipboard = testCopied; for (const k in sig) delete sig[k]; route = parseRoute(); build(); render()');
  // (the keyboard is put by the page on what a selector of its own finds)
  const was = p.document.querySelector;
  p.document.querySelector = s => (s.startsWith('[data-fl-') ? page.body.querySelector(s) : was(s));
  // (what the page puts off until later is done when the test says so)
  let later = [];
  p.world.setTimeout = (f, ms) => { later.push([f, ms]); return later.length; };
  const tick = () => { const due = later; later = []; for (const [f] of due) f(); };
  const at = s => page.body.querySelector(s), all = s => page.body.querySelectorAll(s), text = x => (x ? x.textContent.replace(/\s+/g, ' ').trim() : '');
  // (the day and the time a copy was saved are the reader's own: only that they are there)
  const lines = () => all('.fl-dv').map(x => [text(x.querySelector('.w')).replace(/(已存到 Drive ·) .+ (· )/, '$1 WHEN $2'), x.querySelectorAll('.b a, .b button').map(text), /\b(go|ask|no)\b/.exec(x.attrs.class)?.[1] || '']);
  const row = () => text(at(`.fl-row[data-item="${item}"] .meta`)).split(' · ').pop();
  const on = () => { const d = page.active.dataset; return page.active.id || ['flDrive', 'agreed'].filter(k => k in d).join('+'); };
  const button = () => at('.sv [data-fl-drive]');
  const come = async name => {
    if (!lists[name]) throw new Error('no such list: ' + name);
    await p.answer(LIST, lists[name]);
    if (at('xss') || at('script')) throw new Error(`${name}: a name is markup`);
  };
  // (the page sends what the deck was sent, and is given what it answered)
  const next = async () => {
    const [sent, answer] = input.acts.shift(), got = await p.answer(DRIVE, answer), of = o => JSON.stringify(Object.keys(o).sort().map(k => [k, o[k]]));
    if (of(got) !== of(sent)) throw new Error(`sent ${of(got)}, not ${of(sent)}`);
  };
  const press = s => { const el = typeof s === 'string' ? at(s) : s; if (!el) throw new Error('not there: ' + s); page.press(el); };

  // (built twice here: the list asked for by the first is asked for again by the second)
  await p.answer(LIST, lists.fresh);
  await come('fresh');
  const pick = () => all('#flAs option').map(o => [o.attrs.value, text(o)]);
  out.fresh = [pick(), at('#flAs').value, text(button()), lines(), row().includes('Drive')];
  // (what a form loses is said once it is picked, and no longer where the best one is picked again)
  out.lost = ['google', 'raw', 'pdf'].map(f => { page.choose(at('#flAs'), f); return [at('#flAs').value, text(at('.fl-dvs')), on()]; });
  // pressed: it is said at once, and a second press sends nothing
  press(button());
  await next();
  out.pressed = [lines(), row(), button().getAttribute('aria-disabled'), on()];
  press(button());
  out.twice = p.waiting(DRIVE);
  // on its way: each step in its words, asked after again and again, one question at a time
  out.way = [];
  for (const stand of ['prints', 'makes', 'sends']) {
    await come(stand);
    out.way.push([lines().map(l => l[0]), later.filter(l => l[1] < 5000).length, p.waiting(LIST), on()]);
    tick();
  }
  await come('done');
  out.done = [lines(), row(), text(button()), button().getAttribute('aria-disabled'), later.filter(l => l[1] < 5000).length, on()];
  const links = all('.fl-dv .b a').map(a => [a.getAttribute('href'), a.getAttribute('target'), a.getAttribute('rel')]);
  press('[data-fl-copy]');
  await new Promise(f => setImmediate(f));
  out.links = [links, copied, said.splice(0)];
  // others can see its folder: asked, with whom, and saved on the person's word for just these
  press(button());
  await next(); await come('looks');
  out.looks = lines().map(l => l[0]);
  tick();
  await come('asks');
  out.asks = [lines()[0], row(), lines().length, at('#flAs').value];
  // another form picked, with the button of the mouse still down on the list of them: the question is over here, also
  // when the list is read again, and the button saves that one at once
  p.down(at('#flAs'));
  page.choose(at('#flAs'), 'raw');
  out.picked = [[lines().map(l => l[0]), at('#flAs').value, text(at('.fl-dvs')), on()]];
  p.up(at('#flAs'));
  p.run(`flLoad(${JSON.stringify(id)}, true)`); await come('asks');
  out.picked.push([lines().map(l => l[0]), row()]);
  press(button());
  await next();
  // (what was picked is this page's own: another one opened now knows only what the deck tells)
  p.run(`delete FS.as[${JSON.stringify(item)}]`);
  await come('asks raw');
  out['asks raw'] = [lines()[0], at('#flAs').value, text(at('.fl-dvs'))];
  press('[data-agreed]');
  await next(); await come('shared');
  out.shared = [lines(), on()];
  // another version read while the mouse is down on the button
  said.length = 0;
  const b = button();
  p.down(b);
  p.run(`flLoad(${JSON.stringify(id)}, true)`); await come('old');
  out.under = [lines().length, !!at('.fl-dv .old')];
  p.up(b, () => press(b));
  await next(); await come('old');
  out.under.push(said.splice(0));
  page.choose(at('#flAs'), 'pdf');
  out.old = [lines()[0][0], row(), all('.fl-dv .old').length];
  // no way to Drive: which it is, and the way to mend it (the page 「工具」, where that plugin knows of the lack)
  out.unlinked = [];
  for (const link of ['sign', 'bad', 'none']) {
    press(button());
    await next(); await come(link);
    const way = () => { const a = at('.fl-dv.no .b a'); return [a.getAttribute('href'), a.getAttribute('target')]; }, one = [lines()[0], way()];
    p.run("globalThis.was = DKX.reach; DKX.reach = of => (of === 'google drive' ? { say: 'x', tip: '', warn: true, href: '#/tools/connector%3Agoogle-drive' } : null); render()");
    one.push(way());
    p.run('DKX.reach = was; render()');
    out.unlinked.push(one);
  }
  // not made: in the deck's words, which are no markup; tried again as it was, or put away
  press('.fl-dv.no [data-as]');
  await next(); await come('failed');
  out.failed = [lines()[0], row()];
  press('[data-fl-driveoff]');
  await next();
  out.off = [lines().map(l => l[2]), on()];
  await come('put away');
  // refused again, and put away. The next is saved at once, not only once that is answered; and a name that is written
  // by then goes on being written
  press(button());
  await next(); await come('failed again');
  press('[data-fl-driveoff]');
  press(button());
  out.meanwhile = [p.waiting(DRIVE)];
  press('[data-fl-edit]');
  const name = () => at('.fl-edit input[name="name"]');
  page.type(name(), '周报');
  name().setSelectionRange(1, 1);
  await next();
  out.meanwhile.push(page.active === name() ? `name: ${page.active.value}, ${page.active.selectionStart}` : on(), lines().map(l => l[2]), p.waiting(DRIVE));
  await come('put away');
  press('[data-fl-editx]');
  // sent, and not known to be there; there, with something to say of it
  for (const name of ['unsure', 'also', 'not written']) {
    await next(); await come(name);
    out[name] = [lines()[0], row(), at('.fl-dv .b a').getAttribute('href')];
    press(name === 'unsure' ? '.fl-dv.no [data-as]' : button());
  }
  // refused at once: in the deck's words, and nothing is on its way
  said.length = 0;
  await next();
  out.refused = [said.splice(0), lines().map(l => l[2]), button().getAttribute('aria-disabled')];
  p.run(`delete FS.as[${JSON.stringify(item)}]`);
  await come('unprinted');
  out.unprinted = [pick(), text(at('.fl-dvs'))];
  out.left = [input.acts.length, p.waiting(DRIVE)];
  // a file that is not there any more, and a page: nothing to press
  p.run(`flLoad(${JSON.stringify(id)}, true)`); await come('bare');
  out.bare = [all('.sv').length, all('.fl-dv').length];
  console.log(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
