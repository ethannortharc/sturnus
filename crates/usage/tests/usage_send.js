// The usage plugin's clock (crates/usage/web/usage.js) as the browser runs it, for tests/mend2.rs: what it sends when the
// deck refuses a batch or takes only part of one, and how much time it counts while the person works inside a frame
// of the view. A clock of the test's own; the page's beat (every five seconds) played by the test; the deck's answers
// given by the test.
//
// stdin: {"web": the page's folder, "usage_js": the plugin's script}
// stdout: {"refused": {...}, "frame": {...}, "no_frame": {...}}
//
// A name the scripts use that is not given here is an error, as in usage_page.js.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const line = (src, begins) => {
  const l = src.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
const app = read('app.js'), desk = read('desk.js');
const real = [line(app, 'const esc = '), line(app, 'const tt = '), line(desk, 'const DKPLUG = '), ...desk.split('\n').filter(l => l.startsWith('const DKPLUG_'))].join('\n');

// One run of usage.js in a world of its own: its clock, its beat, its listeners, and the deck's answers (ANSWER: the
// body sent → what the deck answers, or null for no answer at all).
function world(answer) {
  const w = { clock: 1_700_000_000_000, beat: null, listeners: [], sent: [], answer };
  const doc = { hidden: false, visibilityState: 'visible', activeElement: null, hasFocus: () => true, addEventListener: (type, f) => w.listeners.push({ type, f }), querySelector: () => null };
  w.doc = doc;
  const given = {
    window: { addEventListener: (type, f) => w.listeners.push({ type, f }), drawSettings() {} },
    document: doc,
    store: { get: (k, d) => d, set() {} },
    S: {}, route: { name: 'desk' }, pane: 'models', LANG: 'zh',
    phone: () => false, render() {}, drawSettings() {}, toast() {}, api: async () => ({ ok: true }), dkGet: async () => null, $: () => ({ hidden: true }),
    Date: { now: () => w.clock },
    setInterval: f => { w.beat = f; return 1; },
    clearInterval: () => { w.beat = null; },
    setTimeout: () => 0,
    fetch: (url, opts) => {
      const body = JSON.parse(opts.body);
      w.sent.push({ at: w.clock, body });
      const a = w.answer(body);
      return a === null ? Promise.reject(new Error('no answer')) : Promise.resolve({ ok: true, json: async () => a });
    },
    console,
  };
  w.given = given;
  const proxy = new Proxy(given, {
    has: (t, k) => typeof k === 'string' && (k in t || !(k in globalThis)),
    get: (t, k) => {
      if (k === Symbol.unscopables) return undefined;
      if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
      return t[k];
    },
    set: (t, k, v) => { t[k] = v; return true; },
  });
  given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.usage_js, 'utf8') + '\n__w.US = US;';
  given.__w = w;
  with (proxy) { eval(__text); }
  w.fire = type => { for (const l of w.listeners.filter(l => l.type === type)) l.f({ type }); };
  // (MS of time in beats of five seconds, a turn of the event loop after each, the person doing something every EVERY
  // ms when EVERY)
  w.go = async (ms, every) => {
    const end = w.clock + ms;
    let last = w.clock;
    while (w.clock < end) {
      w.clock = Math.min(end, w.clock + 5000);
      if (every && w.clock - last >= every) { w.fire('pointermove'); last = w.clock; }
      if (w.beat) w.beat();
      await new Promise(r => setImmediate(r));
    }
  };
  return w;
}
const views = b => (b.views || []).map(v => ({ n: v.n, o: v.o, s: v.s }));

(async () => {
  const out = {};
  // ---------- (1) the deck refuses the first batch and the second, takes one entry of two, then everything ----------
  {
    let n = 0;
    const w = world(b => {
      n += 1;
      if (n <= 2) return { ok: true, taken: 0 };
      if (n === 3) return { ok: true, taken: 1 };
      return { ok: true, taken: b.views.length };
    });
    const t0 = w.clock;
    w.fire('keydown');
    // (the desk opened as the script loads: the first beat sends it, and the deck refuses it)
    await w.go(5000, 10000);
    const first = w.sent.length;
    // (five seconds later the tab is hidden: a page sends what it has as it is hidden, but not within 30 s of a refusal)
    w.clock += 5000;
    w.doc.hidden = true; w.doc.visibilityState = 'hidden'; w.fire('visibilitychange');
    await new Promise(r => setImmediate(r));
    const whileHidden = w.sent.length - first;
    // (seen again, the person at work: the next batch, after the pause, holds what was put back)
    w.doc.hidden = false; w.doc.visibilityState = 'visible'; w.fire('visibilitychange');
    await w.go(40000, 10000);
    // (another view: the deck takes one entry of two, then all)
    w.given.route = { name: 'over' };
    w.fire('hashchange');
    await w.go(120000, 10000);
    out.refused = { sent: w.sent.map(s => ({ after: (s.at - t0) / 1000, views: views(s.body) })), first, while_hidden: whileHidden };
  }
  // ---------- (2) the person works inside a frame of the view for twelve minutes; (3) the same with no frame ----------
  for (const [key, frame] of [['frame', true], ['no_frame', false]]) {
    const w = world(b => ({ ok: true, taken: b.views.length }));
    w.fire('pointermove');
    // (the focus goes into a page shown within: the page hears nothing more of the person)
    if (frame) w.doc.activeElement = { tagName: 'IFRAME', isConnected: true };
    await w.go(12 * 60000, 0);
    // (the tab hidden: what is counted is sent)
    w.doc.hidden = true; w.doc.visibilityState = 'hidden'; w.fire('visibilitychange');
    await new Promise(r => setImmediate(r));
    const secs = w.sent.flatMap(s => s.body.views).reduce((a, v) => a + v.s, 0);
    out[key] = { secs };
  }
  console.log(JSON.stringify(out));
  process.exit(0);
})();
