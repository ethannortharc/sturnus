// A project's material on its own page (web/material.js on the whole page), over what the deck's own code answers, for
// tests/kept.rs: listed, added, changed, taken away and put back; and what is being typed is there whatever is drawn
// meanwhile.
//
// stdin: {"root": the repository, "id": the project, "matter": what GET /api/matter answers for it, "none",
//         "first", "seven": what GET /api/material answers with nothing, one and seven listed, "full": with twelve, "bare": of a matter without a folder, "acts": [[what is sent, what the deck answers], …]
//         in this order; "dropped": the seven after another page took one away, "later": what this one sends then,
//         "held": and what it sends when that came to it under the pressed button; "stale": a line taken away that
//         another page had changed; "joined": the list when another project was made one with this, "one": what is
//         sent of the other's line then, the last once they were parted; "parted": the list when they are, "ours": what
//         is sent then of a line that was the other's; "busy": one of the seven taken away, and put back}
// stdout: one object: each case's name → what was there
'use strict';

const input = JSON.parse(require('fs').readFileSync(0, 'utf8')), out = {}, id = input.id;
const frame = require('./whole_page.js')({ root: input.root, plugins: [] });
const READ = '/api/material';

(async () => {
  const open = async (hash, list) => {
    const p = frame(false, hash), page = p.real({ dkTree: '', dkOrig: '', dkBrief: '' });
    // (what a browser has and the small page does not: where things are)
    const El = Object.getPrototypeOf(page.body);
    p.shown = [];
    El.scrollIntoView = function () { p.shown.push(this.id); };
    El.getBoundingClientRect = () => ({ top: 0, bottom: 0, left: 0, width: 0, height: 0 });
    p.state();
    p.world.matter = input.matter;
    p.run(`DK.m[${JSON.stringify(id)}] = { v: matter, at: Date.now(), busy: false }; render()`);
    if (p.waiting(READ)) await p.answer(READ, list);
    p.page = page;
    p.at = s => page.body.querySelector(s);
    p.all = s => page.body.querySelectorAll(s);
    p.rows = () => p.all('.mt-brief li').filter(x => !x.is('.edit')).map(x => [x.querySelector('.nm').textContent, x.querySelector('small').textContent, x.querySelector('a').getAttribute('href')]);
    p.whats = () => p.rows().map(r => r[0]);
    p.err = () => (p.at('.mt-form .err') || { textContent: '' }).textContent;
    p.on = () => page.active.id || Object.keys(page.active.dataset).map(k => '[data-' + k.replace(/[A-Z]/g, c => '-' + c.toLowerCase()) + ']')[0] || '';
    // (the page sends what the deck was sent, and is given what it answered)
    p.next = async (acts = input.acts) => {
      const [sent, said] = acts.shift(), nth = Object.keys(sent).sort(), got = await p.answer(sent.do, said);
      const same = JSON.stringify(nth.map(k => [k, got[k]])) === JSON.stringify(nth.map(k => [k, sent[k]]));
      if (!same) throw new Error(`sent ${JSON.stringify(got)}, not ${JSON.stringify(sent)}`);
    };
    p.escape = el => p.tell('keydown', { key: 'Escape', target: el, preventDefault() {}, stopPropagation() {} });
    return p;
  };
  const p = await open(`#/m/${id}`, input.none), press = s => p.page.press(p.at(s)), type = (s, t) => p.page.type(p.at(s), t);
  out.none = [p.at('.mt-brief p').textContent.includes('新会话一开始就会知道'), p.rows().length, p.all('[data-mt-add]').length];
  press('[data-mt-add]');
  out.open = [p.on(), p.all('.mt-brief li').length];
  press('.mt-form [type=submit]');
  out.lacks = [p.err(), p.on()];
  type('#mtLink', input.acts[0][0].link); p.page.enter(p.at('#mtLink'));
  out.wordless = [p.err(), p.on(), p.at('#mtLink').value];
  type('#mtWhat', 'Plans'); p.at('#mtWhat').setSelectionRange(2, 4);
  const was = p.at('#mtWhat');
  // (lines put there from another page meanwhile: the list is drawn anew, and what is typed stands as it was)
  const read = list => { p.run(`mtLoad(${JSON.stringify(id)}, true)`); return p.answer(READ, list); };
  await read(input.seven);
  if (p.at('#mtWhat') === was) throw new Error('the page was not drawn anew: the case holds nothing');
  out.anew = [p.at('#mtWhat').value, p.on(), [p.at('#mtWhat').selectionStart, p.at('#mtWhat').selectionEnd]];
  {
    const el = p.at('#mtWhat');
    p.page.fire('compositionstart', el);
    await read(input.none);
    const held = p.at('#mtWhat') === el;
    p.page.fire('compositionend', el);
    p.run('render()');
    out.composing = [held, p.at('#mtWhat') === el];
  }
  type('#mtWhat', input.acts[0][0].what); p.page.enter(p.at('#mtWhat')); await p.next();
  out.added = [p.rows(), p.all('.mt-form').length, p.on()];
  const a = p.at('.mt-brief li a');
  out.row = [a.getAttribute('title').includes(input.first.list[0].what), a.getAttribute('target'), a.getAttribute('rel')];
  press('[data-mt-add]');
  type('#mtLink', input.acts[0][0].link); type('#mtWhat', input.acts[0][0].what); press('.mt-form [type=submit]'); await p.next();
  out.refused = [p.err(), p.at('#mtLink').value, p.at('#mtWhat').value, p.on()];
  type('#mtLink', input.acts[0][0].link); press('.mt-form [type=submit]'); await p.next();
  out.again = p.rows().length;
  press('[data-mt-edit="https://example.com/spec"]');
  out.edit = [p.rows().length, p.at('#mtWhat').value, p.on(), p.at('#mtWhat').selectionStart, p.all('.mt-form small').length];
  p.escape(p.at('#mtWhat'));
  out.left = [p.rows().length, p.all('.mt-form').length];
  press('[data-mt-edit="https://example.com/spec"]');
  type('#mtWhat', input.acts[0][0].what); press('.mt-form [type=submit]'); await p.next();
  out.changed = p.whats()[1];
  press(`[data-mt-drop="${input.acts[0][0].link}"]`); await p.next();
  out.gone = [p.whats(), !!p.at('[data-mt-back]')];
  press('[data-mt-back]'); await p.next();
  out.back = [p.whats(), !!p.at('[data-mt-back]')];
  {
    const q = await open(`#/m/${id}`, input.seven);
    out.seven = [q.rows().length, q.at('[data-mt-wide]').textContent];
    q.page.press(q.at('[data-mt-wide]'));
    out.wide = [q.rows().length, q.all('[data-mt-wide]').length];
  }
  {
    // (what the plugin 「工具」 says of the services these lie with, once each: of none here but Drive)
    const q = await open(`#/m/${id}`, input.seven), notes = () => q.all('.mt-brief .lack').map(x => [x.querySelector('span').textContent, x.querySelector('a').getAttribute('href'), x.is('.warn')]);
    const none = notes().length;
    q.run(`globalThis.asked = []; DKX.reach = (of, n) => { asked.push([of, n]); return of === 'google drive' && globalThis.lack ? { say: 'No <b>way</b> to it', tip: '', warn: true, href: '#/tools/connector%3Agoogle-drive' } : null; }; render()`);
    const fine = notes().length;
    q.run('globalThis.lack = 1; render()');
    out.lack = [none, fine, notes(), JSON.parse(q.run('JSON.stringify([...new Set(asked.map(a => JSON.stringify(a)))])'))];
  }
  {
    // (another page at the same list meanwhile)
    const q = await open(`#/m/${id}`, input.seven), press = s => q.page.press(q.at(s)), type = (s, t) => q.page.type(q.at(s), t), next = () => q.next(input.later);
    const form = () => [q.at('#mtWhat').value, (q.at('.mt-form .note') || { textContent: '' }).textContent, q.at('.mt-form [type=submit]').textContent, q.all('.mt-brief .edit').length];
    const edit = n => { if (q.at('[data-mt-wide]')) press('[data-mt-wide]'); press(`[data-mt-edit="https://example.com/${n}"]`); };
    const done = i => [q.whats()[i], q.all('.mt-form').length], save = '.mt-form [type=submit]';
    edit(1); type('#mtWhat', 'My words');
    q.run(`mtLoad(${JSON.stringify(id)}, true)`); await q.answer(READ, input.dropped);
    out.lost = form();
    press(save); await next();
    out.kept = done(3);
    edit(2); type('#mtWhat', 'Mine'); press(save); await next();
    out.theirs = [...form(), q.err(), q.on()];
    // (on its way again, and the person writes elsewhere on the page meanwhile: the keys stay with them)
    q.page.body.insertAdjacentHTML('beforeend', '<input id="other">');
    press(save); q.at('#other').focus(); await next();
    out.mine = [...done(4), q.on()];
    edit(3); type('#mtWhat', 'First'); press(save); type('#mtWhat', 'First and more'); await next();
    out.part = [...form(), q.on()];
    press(save); await next();
    out.whole = done(5);
  }
  {
    // (what a press does is said of what was shown as it was pressed, whatever came meanwhile)
    const q = await open(`#/m/${id}`, input.seven), press = s => q.page.press(q.at(s)), save = '.mt-form [type=submit]';
    press('[data-mt-wide]');
    press('[data-mt-edit="https://example.com/1"]'); q.page.type(q.at('#mtWhat'), 'My words');
    press('[data-mt-edit="https://example.com/2"]');
    out.draft = [q.at('#mtWhat').value, q.err(), q.on(), q.all('.mt-form').length];
    const b = q.at(save);
    q.down(b);
    q.run(`mtLoad(${JSON.stringify(id)}, true)`); await q.answer(READ, input.dropped);
    const same = q.at(save) === b;
    q.up(b, () => q.page.press(b)); await q.next([input.held]);
    out.held = [same, q.at('#mtWhat').value, q.at('.mt-form .note').textContent, q.at(save).textContent];
    press('[data-mt-close]'); press('[data-mt-edit="https://example.com/2"]');
    out.then = q.at('#mtWhat').value;
    press('[data-mt-close]');
    q.run('globalThis.said = []; window.toast = (t, ok) => said.push([t, ok])');
    press('[data-mt-drop="https://example.com/2"]'); await q.next([input.stale]);
    out.stale = [JSON.parse(q.run('JSON.stringify(said)')), q.whats()[4], !!q.at('[data-mt-back]')];
  }
  {
    // (of projects made one: a line goes with whose it is, and is put back there also when they were parted since)
    const q = await open(`#/m/${id}`, input.joined), press = s => q.page.press(q.at(s)), theirs = 'https://example.com/theirs';
    q.run('globalThis.said = []; window.toast = (t, ok) => said.push([t, ok])');
    press('[data-mt-wide]'); const n = q.rows().length;
    press(`[data-mt-edit="${theirs}"]`); q.page.type(q.at('#mtWhat'), 'Theirs, changed'); press('.mt-form [type=submit]'); await q.next(input.one);
    const last = q.whats()[n - 1];
    press(`[data-mt-drop="${theirs}"]`); await q.next(input.one);
    const gone = q.rows().length;
    press('[data-mt-back]'); await q.next(input.one);
    out.joined = [n, last, gone, q.rows().length, !!q.at('[data-mt-back]'), JSON.parse(q.run('JSON.stringify(said)'))];
  }
  {
    // (parted while one of theirs is being changed: it is said, and what is added then is this project's own)
    const q = await open(`#/m/${id}`, input.joined), press = s => q.page.press(q.at(s));
    press('[data-mt-wide]'); press('[data-mt-edit="https://example.com/theirs"]'); q.page.type(q.at('#mtWhat'), 'Ours');
    q.run(`mtLoad(${JSON.stringify(id)}, true)`); await q.answer(READ, input.parted);
    const note = q.at('.mt-form .note').textContent;
    press('.mt-form [type=submit]'); await q.next(input.ours);
    out.parted = [note, q.whats().slice(-1)[0], q.all('.mt-form').length];
  }
  {
    // (an answer that comes while the person writes in another line's form leaves the keys there)
    const q = await open(`#/m/${id}`, input.seven), press = s => q.page.press(q.at(s)), write = () => { q.page.type(q.at('#mtWhat'), 'Being written'); q.at('#mtWhat').setSelectionRange(3, 3); };
    const where = () => [q.at('#mtWhat').value, q.on(), q.at('#mtWhat').selectionStart];
    press('[data-mt-wide]');
    press('[data-mt-drop="https://example.com/1"]'); press('[data-mt-edit="https://example.com/2"]'); write();
    await q.next(input.busy);
    out.writing = [...where(), !!q.at('[data-mt-back]')];
    press('[data-mt-back]'); q.at('#mtWhat').focus(); write();
    await q.next(input.busy);
    out.written = [...where(), !!q.at('[data-mt-back]')];
  }
  {
    const q = await open(`#/m/${id}`, input.full);
    out.full = [q.all('[data-mt-add]').length, q.at('.mt-brief .all').textContent];
  }
  out.bare = (await open(`#/m/${id}`, input.bare)).all('.mt-brief').length;
  {
    const q = await open(`#/m/${id}/material`, input.first), once = q.shown.length;
    q.run('render()');
    const again = q.shown.length;  // (what is above it came meanwhile: it is brought back)
    q.tell('wheel', { target: q.page.body });
    q.run('render()');
    const left = q.shown.length;  // (the person moved the page: it stays where they are)
    const r = await open(`#/m/${id}/material`, input.first), first = r.shown.length;
    r.run('route.shown -= 5000; render()');
    out.at = [q.shown.every(x => x === 'mtBox'), once, again, left, r.shown.length - first];
  }
  console.log(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
