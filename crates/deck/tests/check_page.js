// The access check as the page has it (web/check.js), run as a browser runs it for tests/access_check.rs, on what the
// server itself answered.
//
// stdin: {"web": the page's folder, "said": {name: an answer of GET /api/check}}
// stdout: {scene: what came of it}
'use strict';
const fs = require('fs'), vm = require('vm');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const src = fs.readFileSync(input.web + '/check.js', 'utf8');

// (a function of the runtime's own, and one that is not)
const own = Math.max, other = () => 1;
const tag = (localName, attrs = {}, ns = 'http://www.w3.org/1999/xhtml') => ({
  localName, id: attrs.id || '', className: attrs.class || '', namespaceURI: ns, children: [],
  attributes: Object.keys(attrs).map(name => ({ name })), getAttribute: k => attrs[k] ?? null,
});
function world(said, o = {}) {
  const on = {}, calls = [], timers = [], html = { v: '' };
  const root = tag('html', { lang: 'zh-CN', 'data-theme': 'light', ...o.root }), head = tag('head'), body = tag('body', o.body), all = [root, head, body, ...(o.all || [])];
  root.children = [head, body, ...(o.beside || [])]; body.children = o.in_body || [];
  root.querySelector = s => (s === '[_msttexthash]' && o.edge ? {} : null);
  const box = { get innerHTML() { return html.v; }, set innerHTML(v) { html.v = v; } };
  const kept = new Map(Object.entries(o.kept || {}));
  class XMLHttpRequest {} class EventTarget {}
  XMLHttpRequest.prototype.open = o.xhr || own; XMLHttpRequest.prototype.send = own; EventTarget.prototype.addEventListener = own;
  const g = {
    LANG: o.lang || 'zh', BRIEF: !!o.brief, S: { version: '1.2.3' }, WORDS: { clear: () => calls.push('words cleared') }, heldOnce: 1, TABS: { addEventListener: (_, f) => { on.told = f; } }, posting: 0, addEventListener: (k, f) => { on[k] = f; }, signedAs: 'as-zq', pane: '',
    navigator: { userAgent: o.ua || 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/156.0.0.0 Safari/537.36', maxTouchPoints: 0, webdriver: !!o.driven },
    performance: { getEntriesByType: () => [{ nextHopProtocol: o.hop === undefined ? 'h2' : o.hop }] }, Notification: { permission: o.notify ? 'granted' : 'default' },
    XMLHttpRequest, EventTarget, WebSocket: own, FETCH_FIRST: o.fetch || own, location: { reload: () => calls.push('reload') },
    store: { get: (k, d) => (kept.has(k) ? kept.get(k) : d) }, unsent: () => !!o.unsent, forgetHere: still => calls.push(still ? 'kept no more' : 'forgot'), typedAt: 0, tabsTell: m => calls.push(['tabs', m.anew, m.as]),
    esc: s => String(s).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`), ago: () => 'zq ago', t: (s, v) => s.replace('{t}', (v || {}).t), toast: (m, ok) => calls.push(['toast', !!ok]), toClipboard: async x => { calls.push(['copied', x]); return true; },
    api: async (what, b) => { calls.push([what, b.do, b.keys || b.key || b.as || null, ...(body.inert ? ['held still'] : [])]); if (o.writes) { g.typedAt++; o.unsent = true; } return { ok: !o.refused, gone: (b.keys || []).length }; }, drawAccess: () => calls.push('list drawn'), openSettings: () => calls.push(['opened', g.pane]), render: () => calls.push('drawn anew'),
    document: { documentElement: root, head, body, hidden: false, querySelectorAll: s => (s === '*' ? all : s.includes('data-ck-use') ? o.list || [] : []), addEventListener: (k, f) => { on[k] = f; } }, $: s => (s === '#ckBox' ? box : null),
    fetch: async url => { calls.push(['asked', url]); if (o.cut) throw new Error('cut'); return { json: async () => said }; }, AbortController,
    setTimeout: f => timers.push(f), clearTimeout: () => {}, setInterval: () => 0, Date, Math, JSON, Set, Map, Object, String, Error, Promise,
  };
  if (o.old) { g.performance = {}; delete g.Notification; delete g.WebSocket; body.children = null; }
  g.window = g; g.tt = (zh, en) => (g.LANG === 'en' ? en : zh);
  vm.runInContext(src + '\nthis.its = { CK, look: ckLook, all: ckAll, head: () => ckHead(ckAll()), cmd: () => ckCmd(CK.j), live: ckLive, pill: ckPill, anew: ckAnew };', vm.createContext(g));
  // (a press on what carries this mark)
  const press = async (mark, el = {}) => {
    Object.assign(el, { dataset: el.dataset || {}, matches: s => s === mark, closest: s => (s.includes(mark) ? el : null) });
    await on.click({ target: el }); return el;
  };
  return { its: g.its, calls, html, press, timers, g, o, body, on };
}
const rows = w => w.its.all().map(i => [i.id, i.level]);

(async () => {
  const out = {}, { said } = input;
  const seen = async (name, a, o) => {
    const w = world(a, o); await w.its.look(true);
    out[name] = { head: w.its.head(), rows: rows(w), html: w.html.v, bad: w.its.CK.bad, live: w.its.live(false), pill: w.its.pill(), calls: w.calls }; return w;
  };
  for (const k of Object.keys(said)) await seen(k, said[k]);
  await seen('brief', said.far, { brief: true });
  await seen('english', said.far, { lang: 'en' });
  await seen('hop', said.far, { hop: 'http/1.1' });
  await seen('no hop', said.far, { hop: '' });
  await seen('hop here', said.here, { hop: 'http/1.1' });
  await seen('notify', said.far, { notify: true, kept: { 'deck.kNotify': true } });
  await seen('behind', { ...said.far, brief: true });
  await seen('driven', said.far, { driven: true });
  await seen('translated', said.far, { root: { class: 'dk-on translated-ltr' } });
  await seen('translated by edge', said.far, { edge: true });
  await seen('fetch put in its place', said.far, { fetch: other });
  await seen('xhr put in its place', said.far, { xhr: other });
  await seen('foreign', said.far, { all: [tag('zq-panel'), tag('x-show'), tag('font-face', {}, 'http://www.w3.org/2000/svg'), tag('script', { src: 'chrome-extension://zqzq/in.js' }), tag('a', { href: 'chrome-extension://said/in-a-session' })] });
  await seen('foreign beside', said.far, { beside: [tag('div', { id: 'zq-beside' })] });
  await seen('foreign mark', said.far, { body: { 'data-zq-mark': '1', class: 'x' } });
  await seen('phone', said.far, { ua: 'Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1' });
  await seen('cut', said.far, { cut: true });
  // (names of others are words on the page and nothing else)
  const odd = JSON.parse(JSON.stringify(said.far)); odd.from.name = '<img src=x>'; odd.items[0].say = '<b>zq</b>';
  await seen('odd', odd, { all: [tag('zq-<i>')] });
  // (what was found bad is said beside "Live" and on the desk; once, and until it is gone)
  const w = world(said.between); await w.its.look(true); await w.its.look(true); out.redrawn = w.calls.filter(c => c === 'drawn anew').length;
  await w.its.look(); out.asked = w.calls.filter(c => c[0] === 'asked').length;  // (looked at just now: not asked again)
  await w.press('[data-ck-open]'); out.opened = w.calls.find(c => c[0] === 'opened');

  const l = world(said.between, {}); await l.its.look(true); l.o.cut = true; await l.its.look(true);
  out['reached, then not'] = { head: l.its.head(), rows: rows(l), bad: l.its.CK.bad, busy: !!l.its.CK.busy };
  const e = world(said.far); await e.its.look(true); e.g.LANG = 'en'; const none = rows(e), again = e.its.look(); out['another language'] = [none, e.its.head()[0]]; await again; out['another language'].push(e.calls.filter(x => x[0] === 'asked').length);
  const f = await seen('an old browser', said.far, { old: true }); await f.its.look(true); Object.assign(out['an old browser'], { busy: !!f.its.CK.busy, again: f.calls.filter(x => x[0] === 'asked').length });

  const c = world(said.far); await c.its.look(true); await c.press('[data-ck-copy]'); out.copied = c.calls.find(x => x[0] === 'copied')[1];
  const d = world(said.stale); await d.its.look(true); await d.press('[data-ck-drop]'); out.dropped = d.calls.filter(x => x[0] === 'access').concat(d.calls.filter(x => x === 'list drawn'));
  const n = world(said.far, { unsent: true }), went = [n.its.anew(), n.its.anew()]; n.o.unsent = false; out.anew = [went, n.its.anew(), n.calls];
  const h = world(said.stale); await h.its.look(true); const on = h.its.look(true); out['drop while looking'] = /data-ck-drop disabled/.test(h.html.v); await on;
  // (the list of who is signed in shows what the last look found, and nothing of an older one)
  const key = said.stale.uses[0].key, name = { dataset: {}, textContent: 'zq-device' }, row = { dataset: { ckUse: key }, textContent: ' · zq before', closest: () => ({ querySelector: () => name }) };
  const u = world({ ...said.stale, uses: [{ key, open: true, device: 'zq-by-address' }] }, { list: [row] }), as = () => [row.textContent, name.textContent];
  await u.its.look(true); out.uses = [as()]; u.o.cut = true; await u.its.look(true); out.uses.push(as());
  // (the language changed while it was being looked at: what is bad stays marked, and it is looked at in the new one)
  const s = world(said.between); await s.its.look(true); const going = s.its.look(true); s.g.LANG = 'en'; await going;
  out['another language meanwhile'] = [s.its.CK.bad, s.its.head()[0], s.its.CK.lang, s.calls.filter(x => x[0] === 'asked').length];
  // (pressed in another tab: this one goes too, but not over what is on its way, which may come back, nor what came back)
  const b = world(said.far), hears = () => { b.on.told({ data: { anew: true, as: 'as-zq' } }); return b.calls.slice(); };
  b.on.told({ data: { anew: true, as: 'as-other' } }); b.g.posting = 1; out.heard = [hears()]; b.g.posting = 0; b.o.unsent = true; out.heard.push(hears()); b.o.unsent = false; out.heard.push(hears());
  // (pressed while something is on its way: held still until that has an answer, and what came back is asked about)
  const p = world(said.far); await p.its.look(true); p.calls.length = 0; p.g.posting = 1; const el = {}, on1 = p.press('[data-ck-brief]', el), held = !!p.body.inert;
  const tick = async () => { for (const f of p.timers.splice(0)) f(); await new Promise(ok => setImmediate(ok)); };
  await tick(); p.g.posting = 0; p.o.unsent = true; await tick(); await on1; out.sending = [held, p.calls.slice(), !!p.body.inert, !!el.disabled];
  await p.press('[data-ck-brief]', el); out.sending.push(p.calls.length);
  // (and one that has no answer for long: nothing is changed)
  const q = world(said.far); await q.its.look(true); q.calls.length = 0; q.g.posting = 1; const on2 = q.press('[data-ck-brief]', {}); let over = false; on2.then(() => { over = true; });
  for (let n = 0; n < 200 && !over; n++) { for (const f of q.timers.splice(0)) f(); await new Promise(ok => setImmediate(ok)); }
  out['sending for long'] = [over, q.calls, !!q.body.inert];
  const pressed = async o => { const v = world(said.far, o); await v.its.look(true); v.calls.length = 0; const el = await v.press('[data-ck-brief]'), first = v.calls.slice(); el.closest = s => (s.includes('[data-ck-brief]') ? el : null); await v.press('[data-ck-brief]', el); return { first, both: v.calls, off: !!el.disabled, still: !!v.body.inert }; };;
  // (and a browser that does not hold the page still: what was written while it was asked for is not lost)
  const z = world(said.far, { writes: true }); await z.its.look(true); z.calls.length = 0; await z.press('[data-ck-brief]'); out['written meanwhile'] = [z.calls.slice(), !!z.body.inert]; z.o.unsent = false; z.its.anew(); out['written meanwhile'].push(z.calls.slice(-1));
  out.over = await pressed({}); out['over unsent'] = await pressed({ unsent: true }); out['over refused'] = await pressed({ refused: true });
  process.stdout.write(JSON.stringify(out));
})();
