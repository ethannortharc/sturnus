// The page of the rules (web/rules.js on the whole page) as its tests drive it (rules_page.js, rules_draft.js): what it asks
// for is answered as the deck stands now, and what it sends is to be what was done to the deck, whose own answer it is
// given.
//
// require('./rules_frame.js')(input), INPUT: {"root": the repository, "now": {"agents": GET /api/agents, "pages": {place:
// GET /api/rules}, "wholes": {piece: GET /api/rules?piece=}}, "steps": [{"what": the action, "sent": what was done
// (null: a file was changed by somebody else), "said": what the deck answered, "now": the same three after it}, …]}
'use strict';

const a = require('node:assert/strict');
const RULES = '/api/rules', AGENTS = '/api/agents';

module.exports = input => {
  const p = require('./whole_page.js')({ root: input.root, plugins: [] })(false, '#/rules'), page = p.real({ view: '' }), steps = input.steps;
  let now = input.now;
  const at = s => page.body.querySelector(s), all = s => page.body.querySelectorAll(s), words = s => { const x = at(s); a.ok(x, `${s} is not on the page`); return x.textContent.replace(/\s+/g, ' ').trim(); };
  const press = s => { const x = typeof s === 'string' ? at(s) : s; a.ok(x, `${s} is not on the page`); a.ok(page.press(x), `${s} cannot be pressed`); };
  // (whatever is drawn: the person's words are text)
  page.drew = el => {
    a.equal(el.querySelector('[onerror]'), null);
    for (const x of ['undefined', 'NaN', '[object']) a.ok(!el.textContent.includes(x), `${x} in ${el.textContent.slice(0, 400)}`);
  };
  // (whichever place or piece it asks about, until it asks for nothing more)
  const serve = async () => {
    for (let n = 0; n < 40; n++) {
      if (!p.waiting(RULES) && !p.waiting(AGENTS)) await p.quiet();
      const [url] = p.urls(RULES);
      if (url) {
        const q = new URL(url, 'http://x').searchParams, v = q.has('piece') ? now.wholes[q.get('piece')] : now.pages[q.get('of')];
        await p.answer(RULES, v || { ok: false, msg: 'none' }, 0, v ? 200 : 404);
      } else if (p.waiting(AGENTS)) await p.answer(AGENTS, now.agents);
      else return;
    }
    throw new Error('the page asks without end');
  };
  const go = async hash => { p.run(`location.hash = ${JSON.stringify(hash)}`); p.tell('hashchange', {}); await serve(); };
  const step = async () => {
    const s = steps.shift(), url = p.urls(s.sent.do)[0];
    a.equal(url, `/api/${s.what}`, `for ${JSON.stringify(s.sent)} the page asked ${url}`);
    a.deepEqual(await p.answer(s.sent.do, s.said), s.sent);
    now = s.now;
    await serve();
  };
  // (what somebody else did: the page finds it when it next asks)
  const behind = () => { const s = steps.shift(); a.equal(s.sent, null); now = s.now; };  // (it has not asked since)
  const outside = async () => { behind(); p.run('RL.at = 0; render()'); await serve(); };
  p.run("var TOLD = []; toast = (m, ok) => TOLD.push([m, !!ok])");
  const toasts = () => JSON.parse(p.run('JSON.stringify(TOLD.splice(0))'));
  return { p, page, at, all, words, press, serve, go, step, outside, behind, steps, toasts, now: () => now };
};
