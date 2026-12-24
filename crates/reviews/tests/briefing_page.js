// 简报 run whole (web/kept.js on the whole page) over what the deck's own code answers, for tests/test_review.rs: when the
// report written last counts as looked at, what is shown of one that could not be written again, and an older answer that
// comes after a newer one.
//
// stdin: {"root": the repository, "day": the day whose report it is, "older": what `view` answers of a day before it,
//         "none", "first", "again", "failed": {"view": what `view` answers of the day, "brief": what `brief` does}, as
//         nothing was written yet, as it was written, as it was written anew, and as writing it anew failed after that}
// stdout: one object: each case's name → what was there
'use strict';

const input = JSON.parse(require('fs').readFileSync(0, 'utf8')), out = {};
const frame = require('../../deck/tests/whole_page.js')({ root: input.root, plugins: [] });

// (the page at HASH, come to from the desk as the deck stands at the moment NAMED, or, COLD, opened there; the report it
// asks for comes when the test says)
function open(hash, named, cold) {
  const kept = {}, p = frame(false, cold ? hash : '#/desk', { kept });
  p.world.localStorage.setItem = (k, v) => { kept[k] = v; };
  p.state({ review: structuredClone(input[named].brief) });
  if (!cold) { p.world.location.hash = hash; p.tell('hashchange', {}); }
  const stands = named => { p.world.brief = structuredClone(input[named].brief); p.run('S.review = brief; render()'); }, asked = () => p.waiting('/api/review');
  return { ...p, comes: (v, nth) => p.answer('/api/review', v, nth), asked, stands, shown: () => p.ids.rvBody.html, seen: () => p.run("store.get('deck.rvSeen', 0)"), dot: () => p.run('dkTabs()').includes('dk-due'),
    // (asked for again: the time it waits before that is over)
    again() { const n = asked(); p.run('RV.at -= 100000; render()'); if (asked() !== n + 1) throw new Error(`asked ${asked() - n} times`); } };
}
const here = `#/review/day/${input.day}`, has = (p, named) => p.shown().includes(input[named].view.body.headline), made = named => input[named].brief.new;

(async () => {
  {
    const p = open(here, 'none');
    await p.comes(input.none.view);
    out.none = [/还没写/.test(p.shown()), p.seen()];
  }
  {
    // (opened at its address: asked for before anything is known of the deck, and again when that is there)
    const p = open(here, 'first', true);
    await p.comes(input.first.view);
    const at_first = [has(p, 'first'), p.seen()];
    while (p.asked()) await p.comes(input.first.view);
    out.cold = [at_first, p.seen() === made('first')];
  }
  {
    // (it comes while the mouse is down: what is under it stays, and it is not looked at until it is drawn)
    const p = open(here, 'first');
    p.down(); await p.comes(input.first.view);
    out.pressed = [has(p, 'first'), p.seen()];
    p.up();
    out.let_go = [has(p, 'first'), p.seen() === made('first')];
  }
  {
    // (gone from before it was drawn)
    const p = open(here, 'first');
    p.down(); await p.comes(input.first.view);
    p.up(undefined, () => { p.world.location.hash = '#/desk'; p.tell('hashchange', {}); });
    out.gone = [p.seen(), p.dot()];
  }
  {
    const p = open(here, 'first');
    p.document.hidden = true; await p.comes(input.first.view);
    out.behind = [has(p, 'first'), p.seen()];
    p.document.hidden = false; p.run('render()');
    out.in_front = p.seen() === made('first');
    // (written anew: the one that was read is not it, until that is read too)
    p.stands('again');
    out.anew = [has(p, 'first'), p.seen() === made('first'), p.asked()];
    await p.comes(input.again.view);
    out.anew_read = [has(p, 'again'), p.seen() === made('again')];
  }
  {
    // (another day's: an older report)
    const p = open(`#/review/day/${input.older.key}`, 'again');
    await p.comes(input.older);
    out.older = [p.shown().includes(input.older.body.headline), p.seen()];
  }
  {
    // (writing it anew failed: the report that is there stands under what is said of that)
    const p = open(here, 'failed');
    await p.comes(input.failed.view);
    out.failed = [has(p, 'failed'), p.shown().includes('没写成'), (p.shown().match(/data-rvdo="anew"/g) || []).length, p.seen() === made('failed')];
  }
  {
    // (asked for twice, the second time once it was written anew, and answered the other way round)
    const p = open(here, 'first');
    p.stands('again'); p.again();
    await p.comes(input.again.view, 1); await p.comes(input.first.view);
    out.late = [has(p, 'again'), has(p, 'first'), p.seen() === made('again')];
  }
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
