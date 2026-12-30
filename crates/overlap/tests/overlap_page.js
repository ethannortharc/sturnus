// The overlap plugin's page (crates/overlap/web/overlap.js) run in node as the browser runs it, with the page's own
// `esc` and `tt` (app.js) and stand-ins for the rest of the frame it uses, for tests/page.rs. What is printed: the
// section drawn for a project's page in each case below, what was asked of the deck, and the sections registered.
//
// stdin: {"web": the page's folder, "js": the plugin's script, "answer": what GET /api/overlap answered (made hostile by
// the test), "key": the project open}
// stdout: {"drawn": {case: html}, "asked": [path, ...], "askedSoon": n, "open": [...], "renders": n, "parts": [...]}

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const app = fs.readFileSync(input.web + '/app.js', 'utf8');
const line = begins => {
  const l = app.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
const env = { asked: [], listener: null, now: 1000000, answer: null, renders: 0 };
const body = `
${line('const esc = ')}
${line('const tt = ')}
let LANG = 'zh';
const route = { name: 'project', key: ${JSON.stringify(input.key)}, tab: 'overview' };
const plKeys = () => route.keys || [route.key];  // (of a project's page, whichever address it has: place.js)
const S = { sessions: [{ id: 'claude:a', title: 'A <b>title</b>' }], projects: { 'p-demo': { name: 'demo' }, 'p-two': { name: 'two <b>1</b>' } } };
const DKPLUG = { tabs: [], here: [], cards: [], parts: [], rows: {} };
const chev = open => '<chev ' + (open ? 'open' : 'shut') + '>';
const titleOf = s => s.title;
const agoT = t0 => 'AGO(' + t0 + ')';
const render = () => { env.renders += 1; };
const dkGet = async path => { env.asked.push(path); return env.answer; };
const document = { addEventListener: (kind, f) => { if (kind === 'click') env.listener = f; } };
const Date = { now: () => env.now };
${fs.readFileSync(input.js, 'utf8')}
return { DKPLUG, LAP, route, setLang: l => { LANG = l; } };
`;
const w = new Function('env', body)(env);
const click = lap => env.listener({ target: { closest: sel => (sel === '[data-lap]' ? { dataset: { lap } } : null) } });
(async () => {
  const part = w.DKPLUG.parts[0];
  const drawn = {};
  drawn.before = part.html();
  env.answer = input.answer;
  await part.load();
  drawn.shut = part.html();
  // (asked again only after half a minute)
  await part.load();
  const askedSoon = env.asked.length;
  env.now += 31000;
  await part.load();
  // (opened by a click on the line, by its id)
  click(input.answer.repos[input.key][0].id);
  drawn.open = part.html();
  w.setLang('en');
  drawn.open_en = part.html();
  w.setLang('zh');
  // (a word that is no id of the shape opens nothing)
  click('nope');
  // (another project's page: nothing)
  w.route.key = 'p-other';
  drawn.other = part.html();
  w.route.key = input.key;
  // (a project of several repositories: each one's lines, by its name)
  w.route.keys = [input.key, 'p-two', 'p-none'];
  drawn.several = part.html();
  delete w.route.keys;
  // (an answer that is no answer keeps what was drawn from the last good one)
  env.answer = { ok: false };
  env.now += 31000;
  await part.load();
  drawn.after_bad = part.html();
  // (the overlap gone: the line with it)
  env.answer = { ok: true, at: 2, repos: {} };
  env.now += 31000;
  await part.load();
  drawn.gone = part.html();
  process.stdout.write(JSON.stringify({ drawn, asked: env.asked, askedSoon, open: [...w.LAP.open], renders: env.renders, parts: w.DKPLUG.parts.map(p => ({ view: p.view, key: p.key })) }));
})().catch(e => { console.error(e); process.exit(1); });
