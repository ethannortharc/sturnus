// Draws the page of the agents (web/agents.js, whole) from what the deck answered, and does on it what a person does.
// For tests/kept.rs, `the_page_of_the_agents_shows_what_the_deck_says`: the models there are to choose from; which
// sessions are ticked by themselves; what each click and each choice sends; the menu of a session's model in its three
// states; what the form for a new session says it will use; sessions that sessions start; and no title, no project's
// name and no words of the person's reaching the page as markup. (The page's second half, the rules: rules_page.js.)
//
// stdin: {"web": the page's folder, "page": GET /api/agents, "kept", "spaces", "sessions": as /api/state has them,
//         "project": the project something was set for, "folder": its folder, "raw": what must never come out as it is}
//
// The small functions agents.js uses are taken out of app.js and kept.js by their first words; what else it names is
// given here, and a name it uses that is not given is an error.

const fs = require('fs');
const assert = require('node:assert/strict');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const at = (src, begins) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  return [ls, i];
};
const line = (src, begins) => { const [ls, i] = at(src, begins); return ls[i]; };
const block = (src, begins) => { const [ls, i] = at(src, begins), j = ls.findIndex((l, k) => k > i && l === '}'); return ls.slice(i, j + 1).join('\n'); };
const stmt = (src, begins) => { const [ls, i] = at(src, begins), j = ls.findIndex((l, k) => k >= i && /;(\s*\/\/.*)?$/.test(l)); return ls.slice(i, j + 1).join('\n'); };
const app = read('app.js'), kept = read('kept.js');
const real = [
  line(app, 'const FULL = '), line(app, 'const esc = '), line(app, 'const tt = '), stmt(app, 'const I = {'), stmt(app, 'const MARK = {'),
  block(app, 'function mark('), line(app, 'const chev = '), line(app, 'let downAt = '), line(app, 'function underPress('), line(app, 'function draw('), line(app, 'const asking = '), line(app, 'const sayHow = '),
  line(app, 'const AT_REST = '), block(app, 'function attention('), block(app, 'function standing('), line(app, 'const wsOf = '), line(app, 'const t = '), line(app, 'const stopLine = '),
  block(app, 'function ago('), line(app, 'const agoT = '), line(kept, 'const kOf = '), line(kept, 'const kSpace = '), line(kept, 'const kLive = '), line(kept, 'const kTitle = '), line(kept, 'const kStand = '), line(kept, 'const kHref = '),
  line(kept, 'const kAt = '), line(kept, 'const kModelName = '), line(kept, 'const kFast = '), line(kept, 'const verNewer = '),
  line(app, 'const MODEL_HINTS = '), line(app, 'const MB = '), line(app, 'const mlabel = '), line(app, 'const mnow = '), block(app, 'function modelBlock('),
  line(read('rules.js'), 'const rlHref = '), line(read('rules.js'), 'const agTabs = '), read('agents.js').replace(/^'use strict';$/m, ''),
].join('\n');

const held = () => (input.held ? new Promise(go => input.held.push(go)) : null);
const heard = {}, calls = [], toasts = [], answers = [], waits = [];  // (WAITS: what the page does a moment later)
const node = () => ({ innerHTML: '', contains: () => false, classList: { toggle() {} } });
const nodes = { '#view': node(), '#agList': node(), '#agMvs': node() };
const given = {
  window: {}, location: { hash: '' }, sig: {}, EN: {}, LANG: 'zh', KV: { full: {} }, KN: {}, route: { name: 'agents' },
  S: { kept: input.kept, spaces: input.spaces, sessions: input.sessions },
  document: { hidden: false, activeElement: null, addEventListener: (what, f) => { heard[what] = f; }, querySelector: () => null, querySelectorAll: () => [] },
  $: sel => nodes[sel] || null, setInterval() {}, setTimeout: f => waits.push(f), clearTimeout() {}, render() {}, load: async () => {}, confirm: () => true,
  toast: (msg, ok) => toasts.push([msg, ok]), kAgentsHtml: () => '', kAgentsSig: () => null,
  // (HELD: what is asked for now is answered when it is let go, with what was so when it was asked)
  fetch: async url => { if (input.deaf) throw new Error('no answer'); const page = JSON.stringify(input.page); await held(); return { ok: true, status: 200, json: async () => (url === '/api/agents' ? JSON.parse(page) : (calls.push([url]), answers.shift())) }; },
  api: async (what, body) => { calls.push([what, JSON.parse(JSON.stringify(body))]); await held(); return answers.shift() || { ok: true }; },
  __late: async () => { for (const f of waits.splice(0)) await f(); }, __waits: () => waits.length,
  __in: input, __assert: assert, __heard: heard, __calls: calls, __toasts: toasts, __answers: answers, __nodes: nodes,
};
const world = new Proxy(given, {
  has: (t, k) => typeof k === 'string' && (k in t || !(k in globalThis)),
  get: (t, k) => {
    if (k === Symbol.unscopables) return undefined;
    if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
    return t[k];
  },
  set: (t, k, v) => { t[k] = v; return true; },
});

const driver = `
__done = (async () => {
  const a = __assert, N = __nodes, P = __in.project;
  const settle = () => new Promise(r => setImmediate(r));
  const kids = Object.fromEntries(S.kept.map(k => [k.name || k.conv, k]));
  const safe = html => { for (const raw of [...__in.raw, '[object', 'undefined', 'NaN', '>null<']) a.ok(!html.includes(raw), raw + ' in ' + html); return html; };
  const press = async (key, value = '', more = {}) => { const el = { dataset: { [key]: value, ...more }, disabled: false }, at = '[data-' + key.replace(/[A-Z]/g, c => '-' + c.toLowerCase()) + ']';
    await __heard.click({ target: { closest: x => (x === at || x === 'button' ? el : null) } }); };
  const choose = async (key, value, v, more = {}) => { __heard.change({ target: { dataset: { [key]: value }, value: v, blur() {}, ...more } }); await settle(); await settle(); };
  const sent = () => __calls.splice(0);
  for (const lang of ['zh', 'en']) {
    LANG = lang; AG.pick.clear(); AG.target = {}; for (const k of Object.keys(sig)) delete sig[k];
    kBuildAgents(); await agAsk(true); kDrawAgents();
    a.match(safe(N['#view'].innerHTML), /<a href="#\\/agents" class="on" aria-current="page">[^<]+<\\/a><a href="#\\/rules">/);
    // what is set, as the list of models has it (the first choice says what stands where nothing is chosen)
    const all = safe(agSelects('claude', AG.j.prefs.all.claude, { model: 'As <b>it</b> is', effort: '' }, 'data-x'));
    a.ok(all.includes('<option value="">As &lt;b&gt;it&lt;/b&gt; is</option>'), all);
    // (a name that follows the newest version says which that is now; each version stands by its own name, one that wants
    // a newer program is not to be chosen, one no longer to be had is only there where it is what is set)
    a.match(all, lang === 'zh' ? /<optgroup label="总用最新版[^>]*><option value="fable">Fable 最新版（5\\.2）/ : /<optgroup label="Always the newest[^>]*><option value="fable">newest Fable \\(5\\.2\\)/);
    a.match(all, lang === 'zh' ? /<option value="opus" selected>Opus 最新版（5\\.6）/ : /<option value="opus" selected>newest Opus \\(5\\.6\\)/);
    a.match(all, lang === 'zh' ? /<option value="haiku">Haiku 最新版</ : /<option value="haiku">newest Haiku</);
    a.match(all, /<option value="claude-opus-5-6">Opus 5\\.6</); a.ok(!all.includes('claude-sonnet-4-6'), all);
    { const g = AG.j.agents.find(x => x.kind === 'claude'), was = g.version; g.version = ''; a.deepEqual([agFull('claude', 'fable'), agName('claude', 'fable')], [lang === 'zh' ? 'Fable 最新版（9.1.0 起是 5.2）' : 'newest Fable (5.2 from 9.1.0 on)', 'Fable'], 'the program’s version is not known'); g.version = '2.1.0'; const h = safe(agModelOpts('claude', 'claude-sonnet-4-6', null)), late = [agFull('claude', 'fable'), agName('claude', 'fable'), agNewest('fable')]; g.version = was;
      a.deepEqual(late, [lang === 'zh' ? 'Fable 最新版（更新到 9.1.0 后是 5.2）' : 'newest Fable (5.2 once updated to 9.1.0)', 'Fable', null], 'an older program takes the name for one it knows');
      a.match(h, /<option value="claude-opus-5-5" disabled>Opus 5\\.5[^<]*9\\.1\\.0/); a.match(h, lang === 'zh' ? /claude-sonnet-4-6" selected>Sonnet 4\\.6（已停用）/ : /claude-sonnet-4-6" selected>Sonnet 4\\.6 \\(retired\\)/);
      a.match(agModelOpts('claude', 'claude-new-1', null), /<option value="claude-new-1" selected>New 1</); }
    // (the same in the settings: what a role runs on now, in full; one version chosen; a name written by hand; another agent)
    S.models = { summary: { source: 'claude', model: 'opus', label: 'opus · Claude Code' }, bot: { source: 'claude', model: 'claude-opus-5-6', label: 'x', sources: ['claude', 'codex'] } };
    { const one = safe(modelBlock('summary', 'T', 'W')); a.match(one, lang === 'zh' ? /现在用的：<b>Opus 最新版（5\\.6） · Claude Code/ : /newest Opus \\(5\\.6\\) · Claude Code/); a.match(one, /<select class="field" data-f="model" data-mpick>.*value="opus" selected.*value="\\+"/s);
      const two = safe(modelBlock('bot', 'T', 'W')); a.match(two, /value="claude-opus-5-6" selected>Opus 5\\.6</); a.match(two, /Opus 5\\.6 · Claude Code/);
      MB.bot = { source: 'claude', typed: true }; a.match(modelBlock('bot', 'T', 'W'), /<input class="field" data-f="model" value="claude-opus-5-6"/);
      MB.bot = { source: 'codex' }; a.match(safe(modelBlock('bot', 'T', 'W')), /<option value="" selected>.*<option value="gpt-6\\.3-astra">GPT-6\\.3-Astra</s); delete MB.bot; }
    a.match(all, /<option value="max" selected>max/);
    sent();

    // the sessions: ticked by themselves are those that run and would change; one that cannot is said why
    const box = (html, name) => { const at = html.indexOf('data-ag-pick="' + kids[name].id + '"'); a.ok(at > 0, name + ' not listed in ' + html); return html.slice(at, html.indexOf('>', at)); };
    const rows = safe(N['#agMvs'].innerHTML);
    a.match(box(rows, 'older'), / checked /); a.ok(!/ checked /.test(box(rows, 'already')), rows);
    a.match(box(rows, 'inside'), / disabled /);
    a.ok(!rows.includes('data-ag-pick="' + kids.rested.id + '"'), 'one not running stands behind the fold');
    AG.rest = true; kDrawAgents(); const more = safe(N['#agMvs'].innerHTML);
    a.ok(!/ checked /.test(box(more, 'rested')), 'one not running is never ticked by itself');
    await choose('agPick', kids.rested.id, '', { checked: true });
    AG.rest = false; kDrawAgents();
    a.match(N['#agMvs'].innerHTML, lang === 'zh' ? />换 2 条</ : />Change 2</);
    await press('agGo');
    a.deepEqual(sent(), [['move', { do: 'start', ids: [kids.older.id, kids.rested.id], model: 'opus', effort: 'max' }]]);
    a.equal(AG.pick.size, 0);
    // (another model asked for: every session that runs would change; the effort alone, only those with another)
    await choose('agTarget', 'claude:model', 'sonnet'); a.ok(agTicked(kids.already)); a.ok(!agTicked(kids.inside));
    await choose('agTarget', 'claude:model', ''); a.deepEqual([agTicked(kids.already), agTicked(kids.older)], [false, false]);
    { const was = AG.j.old; AG.j.old = [kids.older.id]; a.ok(agTicked(kids.older), 'the same model, on the newer program'); AG.j.old = was; }
    await choose('agTarget', 'claude:effort', 'low'); a.ok(agTicked(kids.already));
    AG.target = {};
    // (nothing set anywhere, by the person or in the agent's own settings: the same model, so only an older program counts)
    { const was = [AG.j.prefs, AG.j.agents, AG.j.old]; AG.j.prefs = {}; AG.j.agents = AG.j.agents.map(x => ({ ...x, own: {} })); AG.j.old = [kids.already.id];
      a.deepEqual([agTo('claude').model, agTicked(kids.older), agTicked(kids.already)], ['', false, true]); [AG.j.prefs, AG.j.agents, AG.j.old] = was; }
    // (brought over and not yet answered: it counts as on what it was given, which its row says)
    { const on = { ...kids.older, next: { model: 'opus', effort: 'max' }, moving: { stage: 'up', why: '', model: 'opus', effort: 'max' } };
      a.ok(agTicked(kids.older)); a.ok(!agTicked(on)); a.match(agRow(on), /class="to"[^>]*>.*Opus 5\\.6 · max/s); a.ok(!agRow(kids.older).includes('class="to"')); }

    // the menu in a session's head: typed where it can be; brought over where it runs the older program; said why not
    const menu = k => safe(kModelMenu(k, kLive(k), k.model || {})), can = html => (html.match(/data-kmset="model:[^>]*?" (?!disabled)/g) || []).length;
    const typed = menu(kids.already); a.match(typed, /\\/model/); a.ok(agTyped(kids.already, kLive(kids.already))); a.ok(can(typed) >= 2);
    a.match(typed, /aria-checked="true" data-kmset="model:opus" disabled[^>]*>.*?Opus 5\\.6/); a.match(typed, /<details class="kmodel-old">.*data-kmset="model:claude-opus-5-5"/s);
    a.ok(!typed.includes('data-kmset="model:claude-opus-5-6"') && !typed.includes('claude-sonnet-4-6'), 'the newest stands once, one retired not at all');
    // (on an older one of its family, the newest known here can be chosen, by its number)
    { const it = menu({ ...kids.already, model: kids.older.model }); a.match(it, /aria-checked="false" data-kmset="model:opus"  class="[^>]*>.*?Opus 5\\.6/); a.match(it, /aria-checked="true" data-kmset="model:claude-opus-5-5"/); a.ok(!it.includes('kmodel-old'), 'the older one it runs on stands with the newest'); }
    const was = AG.j.old; AG.j.old = [kids.already.id];
    a.ok(!agTyped(kids.already, kLive(kids.already)), 'an older program does not know the new model: nothing is typed');
    a.match(menu(kids.already), lang === 'zh' ? /它跑的是旧版程序/ : /It runs the older program/); AG.j.old = was;
    a.equal(can(menu(kids.inside)), 0); a.ok(!agTyped(kids.rested, null)); a.match(menu(kids.rested), lang === 'zh' ? /没有在跑/ : /not running/);

    // the line in its head while it is brought over, and the ways out of it
    const mv = (stage, more = {}) => ({ ...kids.older, moving: { stage, why: '<i>why</i>', model: 'opus', effort: 'max', now: false, asked: 1800000000.123456, ...more } });
    a.equal(agHeadLine(kids.older), ''); a.equal(agHeadLine(mv('up')), '');
    a.match(safe(agHeadLine(mv('wait'))), /&lt;i&gt;why.*data-ag-now.*data-ag-drop/s); a.ok(!agHeadLine(mv('wait', { now: true })).includes('data-ag-now'));
    a.ok(!agHeadLine(mv('ending')).includes('data-ag-drop')); a.match(agHeadLine(mv('failed')), /data-ag-drop/);
    // (each click says which asking it is of, as the page had it)
    a.equal((agHeadLine(mv('wait')).match(/data-ag-asked="1800000000\\.123456"/g) || []).length, 2); a.equal((agRow(mv('wait')).match(/data-ag-(now|drop)="[^"]*" data-ag-asked="1800000000\\.123456"/g) || []).length, 2);
    await press('agNow', 'k1', { agAsked: '1800000000.123456' }); await press('agDrop', 'k1', { agAsked: '1800000000.123456' });
    a.deepEqual(sent(), [['move', { do: 'now', id: 'k1', asked: 1800000000.123456 }], ['move', { do: 'drop', id: 'k1', asked: 1800000000.123456 }]]);

    // the form for a new session: what the deck says one begun there would run on, and where that comes from
    const forms = async (cwd, said) => { const before = agNewHtml('claude', cwd); __answers.push({ ok: true, ...said }); await __late(); const now = safe(agNewHtml('claude', cwd)); return [before, now]; };
    { const [before, now] = await forms('~/app', { model: 'fable', effort: 'max', by: { model: 'set', effort: 'own' }, of: 'p:' + P });
      a.ok(!/Fable (最新版|\\()/.test(before.split('<option value="fable"')[0]) && before.includes(lang === 'zh' ? '>默认<' : '>Default<'), 'nothing is said before the deck has answered');
      a.match(now, lang === 'zh' ? /按你设的：Fable 最新版/ : /As you set it: newest Fable/); a.match(now, lang === 'zh' ? /它自己的设置：max/ : /Its own setting: max/); a.ok(now.includes('href="#/rules/p/' + P + '/~model"'));
      a.deepEqual(sent(), [['/api/agents?kind=claude&cwd=~%2Fapp']]);
      agNewHtml('claude', '~/app'); a.equal(__waits(), 0, 'one that is known is not asked for at every look'); }
    { const [, now] = await forms('/elsewhere', { model: 'haiku', effort: '', by: { model: 'launch', effort: '' }, of: '' });
      a.match(now, lang === 'zh' ? /启动命令里写的：Haiku/ : /In the start command: newest Haiku/); a.match(now, lang === 'zh' ? /它自己的默认/ : /Its own default/); a.ok(now.includes('href="#/rules/~model"')); }
    { const [before] = await forms('/third', {}); a.ok(!before.includes('Haiku 最新版<') || !/启动命令|start command/.test(before), 'what was said of another folder is not this one’s'); }
    sent();
    a.equal(agNewHtml('pi', __in.folder), '');
    await choose('agUse', 'claude:effort', 'low'); a.deepEqual(JSON.parse(JSON.stringify(KN.use)), { kind: 'claude', effort: 'low' });
    await choose('agUse', 'codex:model', 'gpt-x'); a.deepEqual(JSON.parse(JSON.stringify(KN.use)), { kind: 'codex', model: 'gpt-x' }, 'one agent’s choice is not another’s');

    // sessions that sessions start: the switch, who started how many in a day, each of them with the way to it, the most
    // there may be; and what switched off, or held by another switch, means
    const starts = (more = {}) => { const was = AG.j.starts; AG.j.starts = { ...was, ...more }; const h = agStartsHtml(); AG.j.starts = was; return safe(h); };
    { const h = starts(), zh = lang === 'zh';
      a.match(h, /<input type="checkbox" data-ag-starts checked/); a.ok(!/<details class="ag-day" open/.test(h));
      a.match(h, zh ? /最近 24 小时开了 3 条：[^<]* 2 个，&lt;i&gt;why&lt;.i&gt; 1 个</ : /3 in the last 24 hours, by [^<]* 2, &lt;i&gt;why&lt;.i&gt; 1</);
      const li = h.split('<li ').slice(1); a.equal(li.length, 3);
      a.ok(li[0].includes('&lt;i&gt;why&lt;/i&gt;') && li[0].includes('href="' + kHref(kids.inside) + '"') && !li[0].includes('href="#/k/"'), li[0]);
      a.deepEqual(li.map(x => (x.match(zh ? /做完回答启动它的会话|交给它自己做|转给它的项目/ : /answers the one that started it|its own work now|passed on to its project/) || [''])[0]), zh ? ['转给它的项目', '交给它自己做', '做完回答启动它的会话'] : ['passed on to its project', 'its own work now', 'answers the one that started it']);
      a.ok(li[2].includes('href="' + kHref(kids.older) + '"') && li[2].includes('href="' + kHref(kids.already) + '"'), li[2]);
      a.match(h, zh ? /一条会话一天最多开 6 条，全部一天最多 20 条；同时在做的，一个项目最多 2 条，全部最多 4 条/ : /At most 6 a day from one session and 20 from all; at once 2 on a project and 4 in all/);
      a.ok(!h.includes(zh ? '项目档案' : 'Packages')); a.match(starts({ held: true }), zh ? /「项目档案」关着/ : /“Packages” is off/);
      const off = starts({ on: false, held: true, day: [] }); a.ok(!/data-ag-starts checked/.test(off) && !/最多|At most|项目档案|Packages/.test(off), off); a.match(off, zh ? /已关掉：[^<]*组队/ : /Off: [^<]*a team/); a.match(off, zh ? /没有会话开过新会话/ : /No session started one/); }
    // (pulled open, it is so when it is drawn again)
    { const d = { open: false }, tap = () => __heard.click({ target: { closest: x => (x === '[data-ag-day]' ? { dataset: {}, closest: () => d } : null) } });
      await tap(); a.ok(/<details class="ag-day" open/.test(starts())); d.open = true; await tap(); a.ok(!/<details class="ag-day" open/.test(starts())); }
    // (each switch: it shows what the deck has once it was asked again; where that brings no answer, what was done, or
    // where nothing was, what it had last)
    const switched = async (name, what, has, put) => {
      const was = has(__in.page), box = { dataset: { [name]: '' }, checked: false, blur() {} };
      const go = async (on, deck, deaf, answer) => { put(__in.page, deck); __in.deaf = deaf; if (answer) __answers.push(answer); box.checked = on; __toasts.length = 0; __heard.change({ target: box }); await settle(); await settle(); a.deepEqual(sent(), [['agents', { do: what, on }]]); return [box.checked, has(AG.j), __toasts.length]; };
      sent();
      a.deepEqual(await go(false, false, false), [false, false, 1], what + ': done');
      a.deepEqual(await go(true, true, false), [true, true, 1]);
      a.deepEqual(await go(false, true, false, { ok: false, msg: 'no' }), [true, true, 1], 'refused, it stands as it was');
      a.deepEqual(await go(false, false, true), [false, false, 1], 'done, and not read again');
      a.deepEqual(await go(true, false, true, { ok: false, msg: 'no' }), [false, false, 1], 'refused, and not read again');
      // (pressed twice: the second goes out once the first is done and was asked about, and is what holds at the end)
      const rest = async () => { for (let i = 0; i < 12; i++) await settle(); }, press2 = on => { box.checked = on; __heard.change({ target: box }); };
      for (const deaf of [false, true]) {
        put(__in.page, true); __in.deaf = false; AG.at = 0; await agAsk(true); __in.deaf = deaf; __in.held = [];
        press2(false); await rest(); press2(true); await rest(); a.deepEqual(sent(), [['agents', { do: what, on: false }]]);
        put(__in.page, false); while (__in.held.length) { __in.held.shift()(); await rest(); if (__calls.length) break; }
        a.deepEqual(sent(), [['agents', { do: what, on: true }]]); put(__in.page, true); while (__in.held.length) { __in.held.shift()(); await rest(); }
        a.deepEqual([box.checked, has(AG.j)], [true, true], 'the last of two');
      }
      // (what was asked for before it was done says what was, and comes last)
      __in.deaf = false; AG.at = 0; __in.held = []; press2(false); await rest(); AG.busy = false; agAsk(true); await rest(); const [done, old] = __in.held.splice(0);
      __in.held = null; put(__in.page, false); done(); await rest(); a.deepEqual([box.checked, has(AG.j)], [false, false]); old(); await rest(); a.deepEqual([box.checked, has(AG.j)], [false, false], 'an older answer');
      sent();
      put(__in.page, was); __in.deaf = false; AG.at = 0; await agAsk(true); a.equal(has(AG.j), was);
    };
    await switched('agStarts', 'starts', j => j.starts.on, (j, on) => { j.starts.on = on; });
    // (whether a folder is trusted where a session is opened: what each means, and the switch)
    { const said = on => { const was = AG.j.trust; AG.j.trust = on; const h = agTrustHtml(); AG.j.trust = was; return safe(h); }, zh = lang === 'zh', h = said(true), off = said(false);
      a.match(h, /<input type="checkbox" data-ag-trust checked/); a.ok(h.includes('hooks') && /Claude Code[^<]*Codex/.test(h), h); a.match(h, zh ? /只在你信任过的地方/ : /only where you have trusted/);
      a.ok(!/data-ag-trust checked/.test(off) && !off.includes('hooks'), off); a.match(off, zh ? /自己决定问不问；[^<]*等你确认/ : /decide themselves whether to ask; [^<]*until you have answered/);
      await switched('agTrust', 'trust', j => j.trust, (j, on) => { j.trust = on; }); }

    // an update: where others would be cut off the deck asks first, and only a yes goes on
    a.ok(!agUpHtml({ kind: 'claude', here: false })); a.match(safe(agUpHtml({ kind: 'claude', here: true, version: '2.0.0' })), /data-ag-update="claude"/);
    AG.j.agents.find(x => x.kind === 'claude').update = { running: false, ok: false, out: '<b>no</b>' };
    a.match(safe(agUpHtml({ kind: 'claude', here: true, version: '2.0.0' })), /&lt;b&gt;no/);
    { const g = AG.j.agents.find(x => x.kind === 'claude'), up = (from, to) => { g.update = { running: false, ok: true, from, to, out: 'Start it <b>anew' }; const h = safe(agUpHtml({ kind: 'claude', here: true, version: '2.0.0' })); a.ok(h.includes('&lt;b&gt;anew'), h); return h; };
      a.match(up('2.0.0', '2.1.0'), lang === 'zh' ? /已从 2\\.0\\.0 更新到 2\\.1\\.0/ : /Updated from 2\\.0\\.0 to 2\\.1\\.0/); a.match(up('2.1.0', '2.1.0'), lang === 'zh' ? /已经是最新的/ : /newest already/);
      const h = up('2.0.0', ''); a.match(h, lang === 'zh' ? /更新命令跑完了/ : /The update has run/); a.ok(!/已经是最新的|newest already/.test(h)); }
    __answers.push({ ok: false, ask: true, msg: 'busy' }); await press('agUpdate', 'codex');
    a.deepEqual(sent(), [['agents', { do: 'update', kind: 'codex' }], ['agents', { do: 'update', kind: 'codex', anyway: true }]]);
    confirm = () => false; __answers.push({ ok: false, ask: true, msg: 'busy' }); await press('agUpdate', 'codex');
    a.equal(sent().length, 1); confirm = () => true;
  }
})();
`;
given.__text = "'use strict';\n" + real + '\n' + driver;
with (world) { eval(__text); }
given.__done.then(() => console.log('ok'), e => { console.error(e && e.stack || e); process.exit(1); });
