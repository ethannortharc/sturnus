// When the pages were before the person, at random, for tests/active.rs: the usage plugin's page script as the browser
// runs it (usage_world.js), one page or two (of one sign-in or of two), each on a machine of its own, beside a deck.
//
// A page is looked at, worked in, left for another window, hidden, closed (hidden or not) and opened anew; what scrolls
// by itself under a pointer that stands still goes on. Its machine sleeps now and then (its steady clock standing still
// meanwhile, or not), its clock is hours off and is set anew. What it sends is on its way for a moment or for many
// seconds, comes in another order, does not come at all, or its answer gets lost. The deck is started anew, has the
// plugin switched off for a while (which its record hears of, or not), has its counts cleared, from elsewhere or from
// the page (which may fail), and refuses a sign-in that sends too much. At last the way is clear again, and the person
// goes on working, only looks, is in another window, or has the page hidden until it is closed.
//
// The deck here answers as the real one does (tests/active.rs plays what came to it to the real part, in the order it
// came, and compares). Times in seconds from the run's beginning, by the deck's clock, which is right.
//
// What is right is not asked of the page: when the person was before it is from what they did, by that right clock, and
// what the page can know of the deck's clock from the answers it got (the quickest, for ten minutes: `told` below).
//
// stdin: {"web": …, "usage_js": …, "runs": N}
// stdout: {"runs": [{
//   "deck": what came to the deck, in order: {at, by, views, there, taken, kept} (a batch, and what the answer said of
//           its views and its times), {at, off, lost} (LOST: its record never heard of it), {at, on}, {at, anew} (a new
//           process), {at, clear},
//   "might": the times that may be kept: [from, to], as wide as they can come to be told,
//   "must":  those that have to be, had nothing been switched off or cleared: [from, to, slack, hole]: each end may be
//           told SLACK off, and within it nothing longer than HOLE may be missing}],
//  "seen": {what of all this happened, how often}}

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const world = require('./usage_world.js')(input);

const BASE = 1_773_144_000;   // (the deck's clock at the beginning, seconds)
const BEAT = 5100;            // (a page looks at its clocks every five seconds)
const ROUND = 60;             // (what it tells is rounded to a tenth of a second,
const SHORT = 100;            // and a stretch shorter than that may come to nothing)
const seen = {};
const note = (what, n = 1) => { seen[what] = (seen[what] || 0) + n; };

// ---------- times, [from, to], in milliseconds ----------
const joined = list => {
  const out = [];
  for (const t of [...list].sort((a, b) => a[0] - b[0])) { const l = out[out.length - 1]; if (l && t[0] <= l[1]) l[1] = Math.max(l[1], t[1]); else out.push([...t]); }
  return out;
};
const minus = (list, away) => away.reduce((l, [a, b]) => l.flatMap(([c, d]) => [[c, Math.min(d, a)], [Math.max(c, b), d]].filter(t => t[0] < t[1])), list);
const within = (list, a, b) => list.map(t => [Math.max(t[0], a), Math.min(t[1], b)]).filter(t => t[0] < t[1]);

async function random(seed) {
  let s = seed;
  const r = () => { s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const among = (a, b) => Math.round((a + r() * (b - a)) * 1000), of = list => list[Math.floor(r() * list.length)];

  // ---------- time: what is to happen, in order ----------
  let now = 0, count = 0;
  const queue = [], at = (t, f) => queue.push({ t, n: count++, f }), wait = ms => new Promise(done => at(now + ms, done));
  const turn = () => new Promise(done => setImmediate(done));
  const play = async () => {
    while (queue.length) {
      let k = 0;
      for (let i = 1; i < queue.length; i++) if (queue[i].t < queue[k].t || (queue[i].t === queue[k].t && queue[i].n < queue[k].n)) k = i;
      const [x] = queue.splice(k, 1);
      now = x.t; x.f(); await turn();
    }
  };

  // ---------- the deck ----------
  // (BAD: when it last took nothing)
  const log = [], deck = { up: true, on: true, had: new Map(), bad: 0 }, slow = r() < .5;
  const came = by => (deck.had.get(by) || []).filter(t => now - t < 60_000);
  const takes = (by, body) => {
    if (!deck.up) return null;
    if (!deck.on) return { ok: false };
    const had = came(by), full = had.length >= 8, there = body.there.map(t => t.map(x => +(x - BASE).toFixed(3)));
    if (full) deck.bad = now; else had.push(now);
    deck.had.set(by, had);
    const [taken, kept] = full ? [0, 0] : [body.views.length, there.length];
    log.push({ at: now / 1000, by, views: body.views, there, taken, kept });
    if (full) note('refused');
    return { ok: true, taken, there: kept, now: BASE + now / 1000 };
  };
  const END = among(1200, 6000);
  for (let t = among(100, 1500); t < END - 300_000 && r() < .8; t += among(200, 2500)) {
    const x = r();
    if (x < .5) {
      const long = r() < .5, on = t + (long ? among(50, 900) : among(1, 50)), lost = r() < .4;
      at(t, () => { log.push({ at: now / 1000, off: true, lost }); deck.on = false; note(long ? 'off' : 'off_short'); if (lost) note('off_lost'); });
      at(on, () => { log.push({ at: now / 1000, on: true }); deck.on = true; deck.bad = now; deck.had.clear(); });
      t = on;
    } else if (x < .75) {
      const up = t + among(.3, 20);
      at(t, () => { deck.up = false; note('anew'); });
      at(up, () => { log.push({ at: now / 1000, anew: true }); deck.up = true; deck.bad = now; deck.had.clear(); });
      t = up;
    } else at(t, () => { log.push({ at: now / 1000, clear: true }); note('cleared'); });
  }

  const pages = r() < .5 ? 2 : 1, one = r() < .6, might = [], must = [];
  // ---------- a page on a machine of its own, and who is at it ----------
  const at_page = async (who, begins) => {
    await wait(begins);
    // (its clock is hours off; its steady one stands still while it sleeps, or does not. BREAKS: when what is between
    // the two changed; EDGES: about the ends of a sleep, where a time may be told five seconds wrong, or not at all)
    const m = { off: r() < .5 ? among(-9000, 9000) : among(-1, 1), stands: r() < .6, slept: 0, dozed: 0, sleeps: [], asleep: null, woken: [], breaks: [], edges: [], ahead: [], small: false, still: 0, way: 'clear', since: 0, came: 0 };
    const own = () => now - m.slept - (m.asleep !== null && m.stands ? now - m.asleep : 0);
    const then = (ms, f) => at(now + ms, () => (m.asleep !== null ? m.woken.push(f) : f()));
    const by = one ? 'one' : who;
    let p = null;
    // (how the way to the deck is, by turns; clear at last. The browser says when there is a network again, or does not)
    const last = END + among(20, 200);
    const awake = () => now - m.dozed - (m.asleep !== null ? now - m.asleep : 0);
    const way = to => { const was = m.way; m.way = to; m.since = awake(); if (was === 'none' && to !== 'none' && p && p.w && m.asleep === null && r() < .5) { note('online'); p.w.fire('online'); } };
    (async () => {
      while (now < last) { way(of(slow ? ['clear', 'slow', 'poor', 'none'] : ['clear', 'clear', 'poor', 'none'])); await wait(Math.min(last - now, r() < .3 ? among(600, 2600) : among(20, 600))); }
      way('clear');
    })();
    const hangs = () => (r() < .5 ? among(.01, 2) : among(2, 75));
    const send = (p, body) => new Promise((done, no) => {
      const way = m.way, sent = now, began = own(), gone = m.breaks.length;
      const fails = why => then(hangs(), () => { note(why); no(new Error(why)); });
      p.sent.push(now);
      if (body.there.length === 100) note('full');
      if (way === 'none' || (way === 'poor' && r() < .3)) return fails('not_there');
      // (what is sent as the machine falls asleep may leave it only as it wakes)
      const long = way === 'slow' && r() < .7, goes = r() < .5 ? then : (ms, f) => at(now + ms, f);
      goes(long ? among(.05, 40) : among(.005, .15), () => {
        const a = takes(by, body);
        if (now - sent > 5000) note('late');
        if (sent < m.came) note('overtaken'); else m.came = sent;
        if (!a) return fails('deck_down');
        if (way === 'poor' && r() < .4) return fails('answer_lost');
        then(long ? among(.05, 40) : among(.005, .15), () => {
          // (an answer the page can know the deck's clock by: in five seconds, none of its clocks changed meanwhile. The
          // quickest is what it goes by, for ten minutes)
          const took = own() - began, had = p.told.get(gone) || [], l = had[had.length - 1];
          if (a.now && took <= 5000 && gone === m.breaks.length && (!l || took <= l.took || now - l.at >= 600_000)) p.told.set(gone, [...had, { at: now, took }]);
          done({ ok: true, json: async () => a });
        });
      });
    });
    // (the counts cleared from this page: which may not get there, or not be answered)
    const clears = p => new Promise((done, no) => {
      const fails = () => then(hangs(), () => { note('clear_failed'); no(new Error('no answer')); });
      if (m.way === 'none' || r() < .3) return fails();
      then(among(.005, 30), () => {
        if (!deck.up || !deck.on) return fails();
        log.push({ at: now / 1000, clear: true }); note('cleared_here');
        if (r() < .2) fails(); else then(among(.005, 30), () => done({ ok: true }));
      });
    });
    const open = () => {
      const p = { acts: [], front: [], told: new Map(), sent: [], born: now, from: m.breaks.length, x: 0, spot: null };
      const began = own();
      const w = p.w = world({
        wall: () => 1_773_144_000_000 + now + m.off, own: () => own() - began,
        fetch: (url, opts) => send(p, JSON.parse(opts.body)), api: () => clears(p),
        timer: id => { const beat = () => then(5000, () => { if (p.w ? p.w.timer === id : false) { p.w.beat(); beat(); } }); beat(); },
        later: (ms, f) => then(ms, () => { if (p.w) f(); }),
      });
      p.acts.push(now); p.front.push([now, Infinity]);
      return p;
    };
    p = open();
    const away = () => { const l = p.front[p.front.length - 1]; if (l[1] === Infinity) l[1] = now; };
    const did = () => {
      const type = of(['pointermove', 'pointermove', 'keydown', 'wheel', 'pointerdown', 'touchstart']);
      p.acts.push(now);
      if (type === 'pointermove') p.spot = { screenX: ++p.x, screenY: 7 };
      p.w.fire(type, type === 'pointermove' ? p.spot : {});
    };
    // (what is nobody's doing: the page scrolls as words come in, and the pointer is over something else then)
    const itself = () => { note('itself'); p.w.fire('scroll'); if (p.spot) p.w.fire('pointermove', p.spot); };
    const stays = async (ms, often) => {
      const end = now + ms;
      for (;;) {
        const next = often ? 1 + Math.ceil(r() * 2 * often) : among(5, 30);
        if (now + next >= end) return wait(end - now);
        await wait(next);
        if (often) did(); else itself();
      }
    };
    const focus = on => { if (on) p.front.push([now, Infinity]); else away(); p.w.focus(on); };
    const show = on => { if (on) { p.front.push([now, Infinity]); p.acts.push(now); } else away(); p.w.show(on); };
    // (its clock set, or woken: not both within the five seconds in which a page looks at its clocks but once)
    const looked = async () => { if (now < m.still) await wait(m.still - now); };
    const sleep = async ms => {
      await looked();
      m.asleep = now; await wait(ms); m.still = now + BEAT;
      m.sleeps.push([m.asleep, now]); m.dozed += now - m.asleep; note('slept');
      if (m.stands) { m.slept += now - m.asleep; m.breaks.push(now); m.edges.push([m.asleep - BEAT, m.asleep], [now - BEAT, now]); }
      m.asleep = null;
      for (const f of m.woken.splice(0)) f();
    };
    // (what a page has not told as it is closed is lost: here it could tell all. The way was clear for long enough, the
    // deck took what came, and both the page and its sign-in may still send)
    const could = () => m.way === 'clear' && awake() - m.since > 200_000 && deck.up && deck.on && now - deck.bad > 100_000 && p.sent.filter(t => now - t < 60_000).length < 3 && came(by).length < 4;
    const closed = () => {
      p.w.fire('pagehide'); away();
      // (when it was before them: something done in the minute before, and it in front. The machine asleep, it was not,
      // which a page whose clock went on cannot know)
      const minutes = p.acts.flatMap(x => within(p.front, x, x + 60_000));
      const was = minus(joined(minutes), m.stands ? m.sleeps : []);
      // (a clock set ahead is to the page as a sleep is: nothing more of that minute counts)
      const ahead = m.ahead.map(t => [t - BEAT, Math.min(t + 60_000, ...p.acts.filter(x => x > t))]);
      const lost = [...m.edges, ...ahead];
      // (by which answer what was before the page is told: from one break of its clocks to the next by one that came
      // between them, the first for all before it too; none, and nothing of it can be told. The last five seconds of each
      // may be told by the next)
      const ends = [p.born, ...m.breaks.slice(p.from), now], by_which = [];
      for (let i = 0; i + 1 < ends.length; i++) {
        const had = p.told.get(p.from + i) || [];
        if (!had.length) { by_which.push({ from: ends[i], to: ends[i + 1], off: null }); if (ends[i + 1] - ends[i] > 60_000) note('unknown'); }
        had.forEach((h, k) => by_which.push({ from: k ? h.at : ends[i], to: k + 1 < had.length ? had[k + 1].at : ends[i + 1], off: h.took / 2 + ROUND }));
      }
      by_which.forEach(({ from, to, off }, i) => {
        const next = by_which[i + 1], cut = Math.max(from, next ? to - BEAT : to), wide = Math.max(off || 0, next ? next.off || 0 : 0, off === null ? 2500 + ROUND : 0);
        for (const t of within(was, from, cut)) might.push([t[0] - (off === null ? wide : off), t[1] + (off === null ? wide : off)]);
        for (const t of within(was, cut, to)) might.push([t[0] - wide, t[1] + wide]);
        for (const t of within(joined(m.edges), from - 2 * BEAT, to)) might.push([t[0] - 2500 - ROUND, t[1] + 2500 + ROUND]);
        if (off === null) return;
        // (the deck ends at once what is not over yet by its clock: as much as the page's is ahead of it is missing then)
        for (const t of minus(within(was, from, cut), lost)) must.push([...t, off + SHORT, off + 2 * SHORT]);
        if (next && next.off !== null) for (const t of minus(within(was, cut, to), lost)) must.push([...t, wide + SHORT, 2 * (wide + SHORT)]);
      });
      p.w = null;
    };
    while (now < last) {
      const x = r();
      if (x < .42) await stays(among(1, 90), r() < .75 ? among(1, 40) : 0);
      else if (x < .5) await stays(among(50, 300), 0);
      else if (x < .62) { focus(false); await stays(among(.2, 100), r() < .3 ? 9000 : 0); focus(true); }
      else if (x < .74) {
        show(false); await wait(among(.2, r() < .5 ? 80 : 1200));
        // (closed without being looked at again, or after a moment of it)
        const how = r();
        if (how < .5 && could()) { note('closed_hidden'); closed(); await wait(among(.5, 100)); p = open(); }
        else show(true);
      } else if (x < .8) p.w.turn(p.w.given.route.name === 'desk' ? 'over' : 'desk');
      else if (x < .85) {
        // (from window to window, a few seconds each)
        const n = r() < .25 ? 140 : among(5, 40) / 1000; note('to_and_fro');
        for (let i = 0; i < n && now < last; i++) { did(); await wait(among(.5, 5)); focus(false); await wait(among(.3, 6)); focus(true); }
      } else if (x < .91) await sleep(r() < .5 ? among(5, 60) : among(60, 3000));
      else if (x < .94) {
        // (its clock set: by hours or by a moment, which is no matter)
        await looked(); m.still = now + BEAT;
        if (r() < .3 && !m.small) { m.small = true; m.off += of([-1, 1]) * among(.1, 1.4); }
        else { const by = of([-1, 1]) * among(4, 8000); m.off += by; m.breaks.push(now); if (by > 0) m.ahead.push(now); note('clock_set'); }
      } else if (x < .955) { note('clears'); p.w.clear(); }
      else if (x < .97) {
        // (another tab of that sign-in sends more than the deck takes)
        if (now < END - 100_000) { deck.bad = now; for (let i = 0; i < 8; i++) takes(by, { views: [{ n: 'desk', d: 'wide', o: 1, s: 0 }], there: [] }); }
      } else if (could()) { note('closed'); closed(); await wait(among(.5, 100)); p = open(); }
    }
    // (the way is clear from here on)
    const how = of(['works', 'looks', 'elsewhere', 'hidden']);
    note(how);
    if (how === 'works') await stays(among(420, 600), 15_000);
    else if (how === 'looks') await stays(among(420, 600), 0);
    else if (how === 'elsewhere') { focus(false); await stays(among(420, 600), 0); }
    else { show(false); await wait(among(300, 900)); }
    closed();
  };
  const all = [at_page('a', 0)];
  if (pages > 1) { note('two_pages'); all.push(at_page('b', among(0, 300))); }
  await play(); await Promise.all(all);
  const secs = list => list.map(t => t.map(x => x / 1000));
  return { deck: log, might: secs(joined(might)), must: secs(must) };
}

(async () => {
  const runs = [];
  for (let i = 1; i <= input.runs; i++) runs.push(await random(i + (input.from || 0)));
  // (all of it written before the end: a pipe takes no more than it holds at a time)
  process.stdout.write(JSON.stringify({ runs, seen }), () => process.exit(0));
})().catch(e => { console.error(e); process.exit(1); });
