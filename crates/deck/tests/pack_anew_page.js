// A project's package pages drawn anew (web/pack.js on the whole page), over what the deck's own code answers, for
// tests/package.rs: what is filled in after the page itself, the table of interfaces and what stands beside the map, is
// there again, where it was scrolled to, and nothing is moved into sight a second time.
//
// stdin: {"root": the repository, "on", "off": what GET /api/pack answers with packages switched on, and off, "part",
//         "other": two parts of it that stand on the map}
// stdout: one object: each case's name → what was there
'use strict';

const input = JSON.parse(require('fs').readFileSync(0, 'utf8')), out = {}, id = encodeURIComponent(input.on.matter.id);
const frame = require('./whole_page.js')({ root: input.root, plugins: [] });

async function open(tab) {
  const p = frame(false, `#/m/${id}/pack/${tab}`), E = p.world.Element.prototype, was = E.querySelector;
  let seen = 0;
  // (a part picked on the map has its box there, and may be brought into sight)
  E.querySelector = function (s) { return s === '.pk-box.is-on' ? new p.world.Element() : was.call(this, s); };
  E.scrollIntoView = () => { seen++; };
  p.state();
  const comes = async v => { if (!p.waiting('/api/pack')) p.run('pkLoad(route.id, true)'); while (p.waiting('/api/pack')) await p.answer('/api/pack', v); };
  await comes(input.on);
  p.ids.pk.dataset.for = `${input.on.matter.id}|${tab.split('/')[0]}`;  // (the mark its markup gives it: another part picked is no other page)
  return { ...p, comes, seen: () => seen, go: hash => { p.world.location.hash = hash; p.tell('hashchange', {}); } };
}

(async () => {
  {
    const p = await open('api'), table = () => (p.ids.pkApiT.html.match(/<tr/g) || []).length, rows = table();
    out.rows = rows > 1;
    await p.comes(input.off);
    out.table = table() === rows;
    // (come while the mouse is down: drawn, and filled in, once it is up)
    p.down(); await p.comes(input.on);
    out.table_held = table() === rows;
    p.up();
    out.table_let_go = table() === rows;
  }
  {
    const p = await open(`arch/${input.part}`), side = () => p.ids.pkSide, first = side().html;
    side().scrollTop = 120;
    out.side = [first.length > 0, p.seen()];
    await p.comes(input.off);
    out.side_anew = [side().html === first, side().scrollTop, p.seen()];
    p.go(`#/m/${id}/pack/arch/${input.other}`);
    out.other = [side().html !== first && side().html.length > 0, side().scrollTop, p.seen()];
  }
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
