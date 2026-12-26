// What is typed over a section of a file goes with that very section (web/rules.js, `rlFollow`, `rlDid`), whatever is
// done to the file from the page and by somebody else, in any order: for tests/kept.rs,
// `what_is_typed_is_saved_over_its_own_section_only`. The page's own code over a made-up deck with one file. Each section
// there has a number nobody but this test sees, so that it can say which one a draft was begun on; many say the same.
// Somebody else puts in what was nowhere before, changes, takes out, puts elsewhere, and takes back what they did last;
// what is said twice is written from the page.
//
// stdin: {"root": the repository, "from": the first seed, "rounds": how many files}
// stdout: {how often each of what was to be tried came up}
'use strict';

const a = require('node:assert/strict'), { createHash } = require('node:crypto');
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const p = require('./whole_page.js')({ root: input.root, plugins: [] })(false, '#/rules'), w = p.world, RL = p.run('RL');
const sha = s => createHash('sha1').update(s).digest('hex').slice(0, 20);
const seen = {}, count = x => { seen[x] = (seen[x] || 0) + 1; };

// ---------- the deck ----------
let seed, file, log, theirs, new_, writing, between, mine, others, clock = 0;
const any = n => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t ^= t + Math.imul(t ^ (t >>> 7), 61 | t); return ((t ^ (t >>> 14)) >>> 0) % n; };
const one = all => all[any(all.length)];
const text = s => `## ${s.title}\n\n${s.body}\n`, mark = all => sha(all.map(text).join('\n'));
const pieces = all => all.map((s, i) => ({ id: `${s.title}#${all.slice(0, i).filter(x => x.title === s.title).length}`, of: '', what: 'text', show: 'f', title: s.title, line: i + 1, sum: sha(text(s)), mark: mark(all) }));
const made = (title, body) => ({ uid: ++new_, title, body });
function act(b) {
  const now = mark(file), last = log[log.length - 1];
  if (b.do === 'undo') {
    if (!last || last.now !== now) return { ok: false, msg: 'changed' };
    file = last.was; log.pop(); mine++; count('undone');
    return { ok: true, at: last.at };
  }
  const k = pieces(file).findIndex(x => x.id === b.piece);
  if (k < 0 || b.mark !== now) return { ok: false, msg: 'changed' };
  // (what is saved is the draft over this one: the section it was begun on, or the one in its place in the very same file)
  if (writing) a.ok(file[k].uid === writing.uid || writing.places.get(now) === k, `it was typed over ${writing.uid}, and is saved over ${file[k].uid}`);
  const parts = b.do === 'drop' ? [] : b.text.split(/^(?=## )/m).map(t => t.match(/^## (.*)\n\n([^]*?)\n*$/)), was = file, at = ++clock;
  const put = parts.length && b.text.trim() === text(file[k]).trim() ? [file[k]] : parts.map(([, title, body]) => made(title, body));
  file = [...file.slice(0, k), ...put, ...file.slice(k + 1)];
  log.push({ was, now: mark(file), at }); mine++;
  return { ok: true, at, mark: mark(file) };
}
Object.assign(w, {
  render() {}, toast() {}, agAsk: async () => {},
  api: async (_, b) => { const j = act(b); if (j.ok && between) between(); return j; },
  fetch: async () => { const v = JSON.stringify({ ok: true, of: '', scopes: [], pieces: pieces(file) }); return { ok: true, status: 200, text: async () => v }; },
});
// (somebody else: a section taken out, put elsewhere, changed, something new put in, or the last of these taken back.
// Nothing is put elsewhere while several say the same: no reader of the file could tell then which of them is which)
function somebody() {
  others++;
  if (theirs && theirs.now === file && !any(3)) { file = theirs.was; theirs = null; count('taken back'); return true; }
  const was = file, k = any(file.length + 1), what = any(6), apart = all => new Set(all.map(text)).size === all.length;
  if (what < 2 && file.length) file = file.filter((_, i) => i !== k);
  else if (what === 2 && k < file.length && apart(was) && apart(shown)) { const rest = file.filter((_, i) => i !== k), to = any(file.length); file = [...rest.slice(0, to), was[k], ...rest.slice(to)]; }
  else if (what < 5 && k < file.length) file = file.map((s, i) => (i === k ? made(any(2) ? s.title : `New ${new_}`, `New ${new_}.`) : s));
  else file = [...file.slice(0, k), made(any(2) ? 'Same' : `New ${new_}`, `New ${new_}.`), ...file.slice(k)];
  theirs = { was, now: file };
  return false;
}

// ---------- the page, and what is to hold of it ----------
const drafts = () => Object.values(RL.edit);
// (`own`, by draft: the number and the text of the section it was begun on, its place in each file where it could be
// saved, and whether it could not when last looked at; `shown`: the file as it was read then)
let own, shown;
function look() {
  const how = mine ? others ? 'both' : 'here' : 'there', had = shown, now = pieces(file), m = mark(file), ids = new Set();
  a.deepEqual(Object.keys(RL.edit).sort(), Object.keys(own).sort());
  if (file.length) a.equal(RL.files.f.mark, m);
  for (const x of drafts()) {
    const o = own[x.n], k = now.findIndex(q => q.id === x.id), there = file.some(s => s.uid === o.uid), alone = all => all.filter(s => text(s) === o.text).length === 1;
    // (it is seen: by itself, or alone in a row that is there and stands open)
    if (x.lone) { a.ok(x.lost); count('by itself'); } else { a.ok(k >= 0 && !ids.has(x.id) && RL.open.has(`|${x.id}`), `it is seen (${how})`); ids.add(x.id); }
    if (!x.lost) {
      a.ok(file[k].uid === o.uid || o.places.get(m) === k, `begun on ${o.uid}, it stands over ${file[k].uid} (${how})`);
      if (o.lost) count('found again');
      // (in the very same file it is the one in its place)
      o.uid = file[k].uid;
    }
    // (and no more is lost than has to be: nothing by a change from the page, but of the section itself; nor where a
    // section alone says what it does, or the file is as it was)
    if (x.base.mark === m && !drafts().some(y => y !== x && !y.lost && y.id === x.was)) a.ok(!x.lost, `the file is as it was (${how})`);
    if (!o.lost && there && (how === 'here' || how === 'there' && alone(had) && alone(file))) a.ok(!x.lost, `nothing was done to it (${how})`);
    if (x.lost) count(o.lost ? 'still lost' : 'lost'); else o.places.set(m, k);
    o.lost = x.lost;
  }
  shown = file; mine = others = 0;
}
async function round(from) {
  seed = from; new_ = mine = others = 0; log = []; theirs = null; own = {}; writing = between = null;
  Object.assign(RL, { of: '', by: {}, text: {}, open: new Set(), whole: {}, edit: {}, files: {}, did: [], going: 0, doing: 0, at: 0 });
  file = Array.from({ length: 2 + any(5) }, () => (any(3) ? made('Same', one(['One.', 'One.', 'Two.'])) : made(`Part ${new_}`, 'Three.')));
  await w.rlAsk(true); look();
  for (let n = 0; n < 14; n++) {
    // (what is pressed is what is shown: the file may be another by now)
    const now = shown.length ? RL.by[''].pieces : [], free = now.filter(q => !drafts().some(x => !x.lone && x.id === q.id)), q = free.length ? one(free) : null, k = now.indexOf(q);
    // (while a change from here is on its way back, somebody else may change the file too)
    between = any(6) ? null : () => { somebody(); count('both at once'); };
    const x = any(12), what = x < 3 ? 'type' : x < 4 ? 'drop' : x < 6 ? 'write' : x < 7 ? 'undo' : x < 9 ? 'save' : 'somebody';
    if (what === 'type' && q) {
      RL.open.add(`|${q.id}`);
      const s = shown[k], d = w.rlBegin(q, { mark: q.mark, head: `## ${s.title}\n\n`, text: `${s.body}\n` }, '');
      own[d.n] = { uid: s.uid, text: text(s), places: new Map([[q.mark, k]]), lost: false };
      d.text = `## ${any(4) ? s.title : `Mine ${new_}`}\n\nTyped ${new_}.\n`;
      if (now.filter(y => y.sum === q.sum).length > 1) count('over one of several that say the same');
    } else if (what === 'drop' && q) { await w.rlFile(() => ({ do: 'drop', piece: q.id, mark: q.mark })); look(); }
    else if (what === 'write' && q) {
      // (what another section says, once or more; or something else)
      const said = one(shown), t = any(3) ? text(said) : `## Same\n\nWritten ${new_}.\n`;
      await w.rlFile(() => ({ do: 'write', piece: q.id, mark: q.mark, text: any(4) ? t : `${t}\n${text(said)}` })); look();
    } else if (what === 'undo') { await w.rlFile(() => ({ do: 'undo' })); look(); }
    else if (what === 'save' && drafts().some(y => !y.lost)) {
      const y = drafts().find(z => !z.lost);
      writing = own[y.n]; await w.rlSave(y.n); writing = null;
      if (!RL.edit[y.n]) { delete own[y.n]; count('saved'); }
      look();
    } else if (what === 'somebody') {
      // (what they took back is seen before they go on: one that says the same put back and the other taken out at once
      // is as if nothing had been done)
      let back = false;
      for (let i = any(3); i >= 0 && !back; i--) back = somebody();
      if (back || any(4)) { await w.rlAsk(true); look(); } else count('not seen');
    }
  }
}

(async () => {
  for (let n = 0; n < input.rounds; n++) {
    await round(input.from + n).catch(e => { console.error(`the file of seed ${input.from + n}:`); throw e; });
  }
  console.log(JSON.stringify(seen));
})().catch(e => { console.error(e && e.stack || e); process.exit(1); });
