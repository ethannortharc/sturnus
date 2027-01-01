// Where a matter's product is, typed into its card on the desk and on its own page (web/desk.js on the whole page), over
// what the deck's own code answers, for tests/matters.rs: what is typed is there whatever comes meanwhile, a press on the
// button is never lost, and what was kept is what is shown.
//
// stdin: {"root": the repository, "none", "has", "two", "put": what the matter's product is with no page, with one, with
//         another given after it, and with that one's address changed, "found": what looking for its pages answers, "kept", "refused": what giving an address does}
// stdout: one object: each case's name → what was there
'use strict';

const input = JSON.parse(require('fs').readFileSync(0, 'utf8')), out = {}, id = input.none.id, first = input.has.url;
const frame = require('./whole_page.js')({ root: input.root, plugins: [] });
const READ = '/api/product', state = `dkProdState(${JSON.stringify(id)})`;

// (the page open at HASH; MARKUP: which of its elements are real ones)
function open(hash, markup, more) {
  const p = frame(false, hash, more), page = p.real(markup);
  p.state();
  // (read again, as it is every few seconds)
  return { ...p, page, at: s => page.body.querySelector(s), draw: () => p.run('render()'), again: () => p.run(`${state}.at = 0; render()`) };
}
// (its card on the desk, asked for, with no page yet. Of the desk the cards alone are drawn, in the pile given here)
async function card() {
  const p = open('#/desk', { dkSurf: `<section class="dk-pile"><article class="dk-sc" data-card="prod:${id}"><div class="dk-scb"></div></article></section>` });
  p.run(`dkDrawDesk = dkDrawSurf; dkSurfBuild = () => {}; DK.surf = { piles: [['prod:' + ${JSON.stringify(id)}]], on: 0, pins: [] }; render()`);
  await p.answer(READ, input.none);
  const field = p.at('[name=url]'), button = p.at('[type=submit]'), picks = () => p.page.body.querySelectorAll('.dk-pick').length;
  return { ...p, field, button, picks, form: () => [p.at('[name=url]') === field && p.at('[type=submit]') === button, field.value, p.page.active === field], shows: () => (p.at('.dk-cprod') ? p.at('.dk-cprod .a').textContent : '') };
}

(async () => {
  {
    // (the search ends while an address is typed; what it found is there once the keyboard is off the field)
    const c = await card();
    c.page.type(c.field, 'http://127');
    await c.answer('product_find', input.found);
    out.typing = [c.form(), c.picks()];
    c.field.blur(); c.draw();
    out.left = [c.form(), c.picks()];
  }
  {
    // (… and while 「打开」 is held down: the press is a press, and what was typed is what is sent)
    const c = await card();
    c.page.type(c.field, first); c.down(c.button); c.button.focus();
    await c.answer('product_find', input.found);
    out.held = [c.form(), c.picks()];
    c.up(c.button, () => c.page.press(c.button));
    out.sent = (await c.answer('product', input.kept)).url;
    await c.answer(READ, input.has);
    out.shown = c.shows();
  }
  {
    // (sent with Enter while a reading from before is on its way: that one is not what stays)
    const c = await card();
    c.again(); c.page.type(c.field, first); c.page.enter(c.field);
    await c.answer('product', input.kept);
    await c.answer(READ, input.none);
    await c.answer(READ, input.has);
    out.later = [c.shows(), c.waiting(READ)];
  }
  {
    // (an address the deck refuses is still there, to be put right)
    const c = await card();
    c.page.type(c.field, 'nowhere'); c.page.enter(c.field);
    await c.answer('product', input.refused);
    await c.answer(READ, input.none);
    out.refused = c.form();
  }
  {
    // (a session gives it a page meanwhile: shown when the keyboard is off the field)
    const c = await card();
    c.page.type(c.field, 'http://127'); c.again();
    await c.answer(READ, input.has);
    out.given = [c.form(), c.shows()];
    c.field.blur(); c.draw();
    out.given_left = c.shows();
  }
  {
    // (the same on its own page, where the address of the page in view is written over)
    const p = open(`#/m/${encodeURIComponent(id)}/product`, { dkPHead: '' }), typed = 'http://127.0.0.1:59', field = () => p.at('#dkPUrl');
    await p.answer(READ, input.has);
    const was = field();
    out.page = was.value;
    p.page.type(was, typed); p.run(`${state}.mark = true; render()`); p.again();
    await p.answer(READ, input.two);
    out.page_typing = [field() === was, was.value, p.page.active === was];
    was.blur(); p.draw();
    out.page_left = field().value;
    // (drawn anew for the page it was of: what is typed stays, and so does the keyboard's place)
    p.page.type(field(), typed); field().blur(); p.run(`${state}.mark = false; render()`);
    out.page_anew = [field() === was, field().value, p.page.active === field()];
    p.at('#dkPName').focus(); p.at('#dkPName').setSelectionRange(1, 2); p.run(`${state}.mark = true; render()`);
    out.page_keyboard = [p.page.active === p.at('#dkPName'), p.at('#dkPName').selectionStart, p.at('#dkPName').selectionEnd, field().value];
    p.page.enter(field()); field().focus();
    const sent = await p.answer('product', input.kept);
    while (p.waiting(READ)) await p.answer(READ, input.put);
    out.page_sent = [sent.url, sent.name === input.two.page, sent.was === input.two.page];
    out.page_put = [field().value, field().defaultValue];
  }
  {
    // (signed in for this time only: the page is loaded, on its own page and on its card, once it is let in here, and then
    // on both; a session's word that it is to be asked about first comes before that)
    const p = open(`#/m/${encodeURIComponent(id)}/product`, { dkPHead: '', dkPNone: '', dkPins: '', dkPNotes: '' }, { brief: true });
    const far = 'https://shop.example/', card = p.page.body.querySelector('#dkPins'), held = () => p.page.body.querySelectorAll('[data-framed]').length;
    const shows = () => { p.run(`dkWebMount(document.querySelector('#dkPins'), ${JSON.stringify(far)})`); const n = card.querySelectorAll('[data-framed]').length; card.innerHTML = ''; card._sig = ''; return n; };
    await p.answer(READ, JSON.parse(JSON.stringify(input.has).replaceAll(first, far)));
    out.brief = [p.ids.dkPFrame.dataset.url, held(), !!p.at('[data-dk-pmark]'), shows()];
    p.page.press(p.at('[data-framed]'));
    out.brief_in = [p.ids.dkPFrame.dataset.url === p.run(`dkWebSrc(${JSON.stringify(far)})`), held(), !!p.at('[data-dk-pmark]'), shows()];
  }
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
