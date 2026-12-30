// The usage plugin's clock (crates/usage/web/usage.js) in scenes of one page each, for tests/mend2.rs: what it sends
// when the deck refuses a batch, takes only part of one or cannot be reached, by which clock it says when that was, and
// what it takes for the person doing something. (At random: usage_times.js. The page's world: usage_world.js.)
//
// stdin: {"web": the page's folder, "usage_js": the plugin's script}
// stdout: {scene: what came of it}; times in seconds from the scene's beginning, by the deck's clock, which is right.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const world = require('./usage_world.js')(input);

const DECK = 1_773_144_000;   // (the deck's clock at the beginning, seconds)
// A page, and the deck asked: ANSWER(body) → what it says (`takes`), null for no answer at all, or {there, back, a}: so
// many milliseconds on the way there and back. The page's clock on the wall is `c.off` wrong, its steady one `c.slept`
// behind. CLEARS: what comes of clearing the counts from it ({ok, ms}: said after so long; OK null: no answer).
function scene(answer, clears = { ok: true, ms: 0 }) {
  const c = { t: 0, off: 0, slept: 0, closed: false }, due = [], once = [], sent = [];
  const fetch = (url, opts) => {
    const body = JSON.parse(opts.body), from = c.t;
    const one = { at: c.t / 1000, views: body.views, there: body.there.map(t => t.map(x => +(x - DECK).toFixed(1))) };
    sent.push(one);
    const way = answer(body, sent.length);
    one.took = way !== null;
    // (of a page that is closed the batch still goes, but nothing of it runs on when the answer comes)
    if (c.closed) return new Promise(() => {});
    if (way === null) return Promise.reject(new Error('no answer'));
    const { there = 0, back = 0, a = way } = way.a ? way : {};
    if (typeof a.now === 'number') a.now = DECK + (from + there) / 1000;
    return new Promise(done => (there + back ? due.push({ t: c.t + there + back, done: () => done({ json: async () => a }) }) : done({ json: async () => a })));
  };
  let beat = 0;
  const w = world({
    wall: () => 1_700_000_000_000 + c.t + c.off, own: () => c.t - c.slept, fetch, timer: () => { beat = c.t + 5000; },
    later: (ms, f) => once.push({ t: c.t + ms, done: f }),
    api: () => new Promise((done, no) => due.push({ t: c.t + clears.ms, done: () => (clears.ok === null ? no(new Error('no answer')) : done({ ok: clears.ok })) })),
  });
  const turn = () => new Promise(done => setImmediate(done));
  // (MS go by, with the page's beat every five seconds and what is on its way; something done every EVERY ms when EVERY)
  w.go = async (ms, every) => {
    const end = c.t + ms;
    let act = every ? c.t + every : Infinity;
    for (;;) {
      const next = Math.min(end, act, w.beat ? beat : Infinity, ...due.map(d => d.t), ...once.map(d => d.t));
      c.t = next;
      const from = [due, once].find(l => l.some(d => d.t === next));
      if (from) from.splice(from.findIndex(d => d.t === next), 1)[0].done();
      else if (next === act) { w.fire('keydown'); act += every; }
      else if (w.beat && next === beat) { beat += 5000; w.beat(); }
      else break;
      await turn();
    }
    await turn();
  };
  // (the machine asleep for MS, its steady clock standing still, and nothing on it going on)
  w.sleep = ms => { c.t += ms; c.slept += ms; beat += ms; for (const o of once) o.t += ms; };
  // (hidden, and seen again, as a tab or a window is; and closed)
  w.away = () => { w.focus(false); w.show(false); return turn(); };
  w.back = () => { w.focus(true); w.show(true); return turn(); };
  w.close = () => { c.closed = true; if (!w.doc.hidden) { w.focus(false); w.show(false); } w.fire('pagehide'); return turn(); };
  return Object.assign(w, { c, sent, turn });
}
const takes = (b, views = b.views.length, there = b.there.length) => ({ ok: true, taken: views, there, now: 0 });
// (all the times told in SENT from the I-th batch on, one that goes on from another as one)
const told = (sent, i = 0) => {
  const out = [];
  for (const t of sent.slice(i).flatMap(s => s.there)) { const l = out[out.length - 1]; if (l && t[0] === l[1]) l[1] = t[1]; else out.push([...t]); }
  return out;
};

(async () => {
  const out = {};
  // ---------- the deck refuses the first batch and the second, takes one entry of two, then everything ----------
  {
    const w = scene((b, n) => (n <= 2 ? takes(b, 0, 0) : n === 3 ? takes(b, 1) : takes(b)));
    w.fire('keydown');
    // (the desk opened as the script loads: the first beat sends it, and the deck refuses it)
    await w.go(5000);
    const first = w.sent.length;
    // (at work on: the next batch, after the pause, holds what was put back)
    await w.go(45_000, 5000);
    // (another view: the deck takes one entry of two, then all)
    w.given.route = { name: 'over' }; w.fire('hashchange');
    await w.go(120_000, 10_000);
    out.refused = { sent: w.sent, first };
  }
  // ---------- the first refused, and the tab hidden five seconds later: left so, seen again at once, or closed ----------
  for (const [key, then] of [['left', w => w.go(300_000)], ['back', w => w.back()], ['closed', w => w.close()]]) {
    const w = scene((b, n) => (n === 1 ? takes(b, 0, 0) : takes(b)));
    w.fire('keydown'); await w.go(10_000); await w.away();
    const n = w.sent.length;
    await then(w);
    out['refused_' + key] = { hidden: n, then: w.sent.slice(n).map(s => [s.at, s.there]) };
  }
  // ---------- six seconds at the page and no answer; the tab hidden for an hour, the deck back; back at it ----------
  {
    const w = scene((b, n) => (n === 1 ? null : takes(b)));
    w.fire('keydown');
    await w.go(6000); await w.away();
    await w.go(3_600_000);
    await w.back();
    await w.go(40_000); await w.away();
    out.lost = w.sent.map(s => [s.at, s.there]);
  }
  // ---------- at work in two views for forty minutes with no answer from the deck, then a minute with one ----------
  {
    let up = false;
    const w = scene(b => (up ? takes(b) : null));
    w.fire('keydown');
    await w.go(1_500_000, 10_000);
    w.given.route = { name: 'over' }; w.fire('hashchange');
    await w.go(900_000, 10_000);
    up = true; const before = w.sent.length;
    await w.go(60_000, 10_000);
    out.long = w.sent.slice(before).flatMap(s => s.there);
  }
  // ---------- twenty minutes at work out of the deck's reach, then in another window: nothing more is done ----------
  {
    let up = true;
    const w = scene(b => (up ? takes(b) : null));
    w.fire('keydown'); await w.go(10_000);
    up = false; await w.go(1_190_000, 10_000);
    w.focus(false);
    const before = w.sent.length;
    up = true; await w.go(120_000);
    out.after = { told: told(w.sent), later: w.sent.slice(before).map(s => s.at), left: w.US.there.length + w.US.raw.length };
  }
  // ---------- two hours out of its reach, half a minute at a time: fifteen seconds here, fifteen elsewhere ----------
  {
    let up = true;
    const w = scene(b => (up ? takes(b) : null));
    w.fire('keydown'); await w.go(5000);
    up = false;
    for (let i = 0; i < 240; i++) { w.focus(false); await w.go(15_000); w.focus(true); w.fire('pointerdown'); await w.go(15_000); }
    w.focus(false);
    const before = w.sent.length;
    up = true; await w.go(200_000);
    const all = w.sent.slice(before).flatMap(s => s.there);
    out.many = { sizes: w.sent.slice(before).map(s => s.there.length), first: all[0], last: all[all.length - 1], secs: Math.round(all.reduce((n, t) => n + t[1] - t[0], 0)), in_order: all.every((t, i) => !i || t[0] >= all[i - 1][1]), left: w.US.there.length };
  }
  // ---------- batches that are long on their way: the page's idea of the deck's clock ----------
  for (const [key, ways] of [
    // (quick, then slow: the quick one's holds; slow, then quick: put right by the next; too slow says nothing)
    ['quick_slow', [[10, 10], [4800, 0]]], ['slow_quick', [[4800, 0], [10, 10]]], ['too_slow', [[6000, 0], [0, 6000], [10, 10]]],
  ]) {
    const w = scene((b, n) => { const [there, back] = ways[Math.min(n, ways.length) - 1]; return { there, back, a: takes(b) }; });
    w.fire('keydown');
    await w.go(150_000, 10_000);
    // (when each batch was sent, and to when it tells of: that moment, by the deck's clock)
    out[key] = w.sent.map(s => [s.at, s.there.length ? s.there[s.there.length - 1][1] : null]);
  }
  // ---------- the machine's clock set back by an hour after the first batch failed; and forward ----------
  for (const [key, by] of [['set_back', -3_600_000], ['set_forward', 3_600_000]]) {
    const w = scene((b, n) => (n === 1 ? null : takes(b)));
    w.fire('keydown');
    await w.go(20_000, 5000); w.c.off += by;
    await w.go(70_000, 5000);
    // (it had no answer yet by which to know when the first twenty seconds were)
    out[key] = { at: w.sent.map(s => s.at), told: told(w.sent) };
  }
  {
    const w = scene(b => takes(b));
    w.fire('keydown');
    await w.go(20_000, 5000); w.c.off -= 3_600_000;
    await w.go(70_000, 5000); w.show(false); await w.turn();
    out.set_later = told(w.sent);
  }
  // ---------- asleep for an hour as the first batch was going out, which left the machine as it woke ----------
  {
    const w = scene((b, n) => (n === 1 ? { there: 3_600_100, back: 10, a: takes(b) } : takes(b)));
    w.fire('keydown');
    await w.go(5000); w.sleep(3_600_000);
    w.fire('keydown'); await w.go(40_000, 5000); w.show(false); await w.turn();
    // (the quick answer says the time of after it, by its own clock: the five seconds of before cannot be placed)
    out.asleep = told(w.sent);
  }
  // ---------- at work for ten seconds, the machine asleep for an hour or for half a minute, and nobody there after ----------
  for (const [key, frame, ms] of [['asleep_left', false, 3_600_000], ['asleep_frame', true, 3_600_000], ['asleep_short', false, 30_000]]) {
    const w = scene(b => takes(b));
    w.fire('keydown'); await w.go(10_000, 5000);
    if (frame) w.doc.activeElement = { tagName: 'IFRAME', isConnected: true };
    w.sleep(ms); await w.go(700_000); await w.close();
    out[key] = told(w.sent);
  }
  // ---------- the tab hidden, the machine asleep for an hour, then a look of three seconds; and another, awake ----------
  {
    const w = scene(b => takes(b));
    w.fire('keydown'); await w.go(10_000, 5000); await w.away();
    w.sleep(3_600_000); await w.back(); await w.go(3000); await w.away();
    const n = w.sent.length;
    await w.go(100_000); await w.back();
    out.short_look = { told: told(w.sent), asked: w.sent.length - n };
  }
  // ---------- out of the deck's reach for twenty minutes, in some way, and closed soon after it is there again ----------
  for (const [key, before, after] of [
    // (the machine slept as the network went: what is told by the deck's clock has to be asked for anew first)
    ['wifi', w => w.sleep(1_800_000), async w => { await w.away(); await w.go(300_000); }],
    // (the last try failed as the machine fell asleep)
    ['wakes', () => {}, async w => { await w.away(); w.sleep(3_600_000); }],
    ['hidden', () => {}, async w => { await w.away(); await w.go(300_000); }],
  ]) {
    let up = true;
    const w = scene(b => (up ? takes(b) : null));
    w.fire('keydown'); await w.go(10_000, 5000);
    up = false; before(w);
    w.fire('keydown'); await w.go(1_200_000, 5000); await after(w);
    up = true;
    // (seen again for two seconds, or hidden still and not for long)
    if (key === 'hidden') await w.go(70_000); else { await w.back(); await w.go(2000); }
    await w.close();
    out['closed_' + key] = { told: told(w.sent.filter(s => s.took)), left: w.US.there.length + w.US.raw.length };
  }
  // ---------- an hour out of its reach, half a minute at a time; hidden, the deck there again, and closed ----------
  {
    let up = true;
    const w = scene(b => (up ? takes(b) : null));
    w.fire('keydown'); await w.go(5000);
    up = false;
    for (let i = 0; i < 120; i++) { w.focus(false); await w.go(15_000); w.focus(true); w.fire('pointerdown'); await w.go(15_000); }
    await w.away(); up = true; await w.close();
    out.many_closed = { sizes: w.sent.filter(s => s.took).map(s => s.there.length), left: w.US.there.length };
  }
  // ---------- the network there again, said by the browser a moment after a try failed ----------
  {
    let up = true;
    const w = scene(b => (up ? takes(b) : null));
    w.fire('keydown'); await w.go(10_000, 5000);
    up = false; await w.go(26_000, 5000);
    const n = w.sent.length;
    up = true; w.fire('online'); await w.turn();
    out.online = [n, w.sent.length, w.US.there.length];
  }
  // ---------- one thing done, then a page that scrolls by itself under a pointer that stands still ----------
  {
    const w = scene(b => takes(b)), still = { screenX: 40, screenY: 50 };
    w.fire('pointermove', still);
    for (let i = 0; i < 60; i++) { await w.go(5000); w.fire('scroll'); w.fire('pointermove', still); }
    // (then it is moved)
    w.fire('pointermove', { screenX: 41, screenY: 50 }); await w.go(10_000); w.show(false); await w.turn();
    out.itself = told(w.sent);
  }
  // ---------- the counts cleared from this page while the deck takes nothing: soon, late, not, or nobody knows ----------
  for (const [key, clears] of [['soon', { ok: true, ms: 100 }], ['late', { ok: true, ms: 45_000 }], ['refused', { ok: false, ms: 100 }], ['unknown', { ok: null, ms: 45_000 }], ['never', null]]) {
    let up = true;
    const w = scene(b => (up ? takes(b) : null), clears || undefined);
    w.fire('keydown'); await w.go(5000, 5000);
    up = false; await w.go(55_000, 5000);
    if (clears) w.clear();
    await w.go(60_000, 5000);
    const n = w.sent.length;
    up = true; await w.go(60_000, 5000); await w.close();
    const after = w.sent.slice(n);
    out['cleared_' + key] = { asked: w.cleared, there: told(after), secs: Math.round(after.flatMap(s => s.views).reduce((a, v) => a + v.s, 0)) };
  }
  // ---------- the person works inside a frame of the view for twelve minutes; the same with no frame ----------
  for (const [key, frame] of [['frame', true], ['no_frame', false]]) {
    const w = scene(b => takes(b));
    w.fire('pointermove');
    // (the focus goes into a page shown within: the page hears nothing more of the person)
    if (frame) w.doc.activeElement = { tagName: 'IFRAME', isConnected: true };
    await w.go(12 * 60_000);
    // (the tab hidden: what is counted is sent)
    w.show(false); await w.turn();
    out[key] = { secs: w.sent.flatMap(s => s.views).reduce((a, v) => a + v.s, 0), there: told(w.sent) };
  }
  process.stdout.write(JSON.stringify(out), () => process.exit(0));
})().catch(e => { console.error(e); process.exit(1); });
