// The usage plugin's page script (crates/usage/web/usage.js) run as a browser runs it, in a world of a test's own: for
// usage_send.js (scenes) and usage_times.js (runs at random). The page's own lines it leans on are read from the page's
// scripts; a name it uses that is not given here is an error, as in usage_page.js.
//
//   const world = require('./usage_world.js')(input);   // {"web": the page's folder, "usage_js": the plugin's script}
//   const w = world({ wall, own, fetch, timer, later, api });
//
// WALL and OWN: what the page's two clocks say, in milliseconds: the one on the wall (`Date`), which may be wrong and be
// set anew, and its own steady one (`performance`). FETCH: what asks the deck; API: the page's own way to do something
// there, by which the counts are cleared. TIMER(id): told when the page sets its beat; `w.beat` is that beat while it is
// set (`w.timer` its id), played by the test. LATER(ms, f): what the page wants done once, so much later.

const fs = require('fs');

module.exports = input => {
  const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
  const line = (src, begins) => {
    const l = src.split('\n').find(l => l.startsWith(begins));
    if (!l) throw new Error('not found in the page: ' + begins);
    return l;
  };
  const app = read('app.js'), desk = read('desk.js');
  const real = [line(app, 'const esc = '), line(app, 'const tt = '), line(desk, 'const DKPLUG = '), ...desk.split('\n').filter(l => l.startsWith('const DKPLUG_'))].join('\n');
  const text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.usage_js, 'utf8') + '\n__w.US = US;';
  return ({ wall, own, fetch, timer, later, api }) => {
    const w = { beat: null, timer: 0, listeners: [], cleared: 0 }, once = new Map();
    let timers = 0;
    const listen = (type, f) => w.listeners.push({ type, f });
    w.doc = { hidden: false, visibilityState: 'visible', activeElement: null, hasFocus: () => true, addEventListener: listen, querySelector: () => null };
    w.given = {
      window: { addEventListener: listen, drawSettings() {} },
      document: w.doc,
      store: { get: (k, d) => d, set() {} },
      S: {}, route: { name: 'desk' }, pane: 'models', LANG: 'zh', fgShows: () => false,
      phone: () => false, render() {}, drawSettings() {}, toast() {}, acForget() {}, dkGet: async () => null, $: () => ({ hidden: true }),
      api: async (what, body) => { w.cleared += 1; return api ? api(what, body) : { ok: true }; },
      Date: { now: wall }, performance: { now: own },
      setInterval: f => { w.beat = f; w.timer = ++timers; if (timer) timer(w.timer); return w.timer; },
      clearInterval: id => { if (id === w.timer) { w.beat = null; w.timer = 0; } },
      setTimeout: (f, ms) => { const id = ++timers; once.set(id, f); if (later) later(ms, () => { const g = once.get(id); once.delete(id); if (g) g(); }); return id; },
      clearTimeout: id => { once.delete(id); },
      fetch, console,
      __text: text, __w: w,
    };
    const proxy = new Proxy(w.given, {
      has: (t, k) => typeof k === 'string' && (k in t || !(k in globalThis)),
      get: (t, k) => {
        if (k === Symbol.unscopables) return undefined;
        if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
        return t[k];
      },
      set: (t, k, v) => { t[k] = v; return true; },
    });
    with (proxy) { eval(__text); }
    // (an event as the browser gives it: its type, and what else it says)
    w.fire = (type, more) => { for (const l of w.listeners.filter(l => l.type === type)) l.f({ type, ...more }); };
    w.focus = on => { w.doc.hasFocus = () => on; w.fire(on ? 'focus' : 'blur'); };
    w.show = on => { w.doc.hidden = !on; w.doc.visibilityState = on ? 'visible' : 'hidden'; w.fire('visibilitychange'); };
    w.turn = name => { w.given.route = { name }; w.fire('hashchange'); };
    // (the counts cleared from this page: said twice, as it wants it)
    w.clear = () => { for (let i = 0; i < 2; i++) w.fire('click', { target: { closest: () => ({ dataset: { usClear: '' } }) } }); };
    return w;
  };
};
