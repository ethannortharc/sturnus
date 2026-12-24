// A person at publish's page while the deck is slow, answers get lost, sessions write the same version and another
// window of the person's changes it: publish.js whole (page_world.js), on a small page of its own (small_page.js), with
// the deck of the test behind it (live.rs): every act and every reading is done by the deck's own code, but when each
// reaches the deck and when its answer reaches the page is in this file's hands.
//
// stdin: a line {"web", "publish_js", "runs": how many random turns of each kind, "seed"}; then a line for each thing asked
// stdout: a line for each thing asked of the deck ({"act"}, {"get"}, {"session"}, {"row"}, … : live.rs),
//         and at the end {"done": what was gone through}
'use strict';

const fs = require('fs');
const inWorld = require('./page_world.js');
const { Page } = require('./small_page.js');

let rest = Buffer.alloc(0);
function readLine() {
  for (;;) {
    const i = rest.indexOf(10);
    if (i >= 0) { const l = rest.subarray(0, i).toString('utf8'); rest = rest.subarray(i + 1); return l; }
    const b = Buffer.alloc(1 << 16);
    let n = 0;
    try { n = fs.readSync(0, b, 0, b.length, null); } catch (e) { if (e.code === 'EAGAIN') continue; throw e; }
    if (!n) throw new Error('the test ended');
    rest = Buffer.concat([rest, b.subarray(0, n)]);
  }
}
const tell = x => fs.writeSync(1, JSON.stringify(x) + '\n');
const deck = ask => { tell(ask); return JSON.parse(readLine()); };
const input = JSON.parse(readLine());
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
let story = [];  // (what was done so far: said when something is wrong)
const must = (is, what, ...more) => { if (!is) throw new Error(`${what} ${more.map(x => JSON.stringify(x)).join(' ')}\n  after: ${story.join('\n         ')}`); };

// ---- a page opened at an address
class Sat {
  constructor(hash) {
    const page = this.page = new Page(), me = this;
    this.wire = []; this.later = []; this.said = []; this.copied = []; this.drawn = []; this.sent = [];
    page.drew = el => { if (el.id === 'pbBody') this.drawn.push(el.innerHTML); };
    const g = this.g = inWorld(input, 'Object.assign(__x, { PB, pbTyping, pbPlat, pbPName });', given => ({
      document: { addEventListener: (t, f) => page.listen(t, f), hidden: true, body: page.body, get activeElement() { return page.active; }, getElementById: id => page.body.querySelector('#' + id) },
      location: { hash }, navigator: { clipboard: { writeText: async t => { me.copied.push(t); } } },
      $: sel => page.body.querySelector(sel), setTimeout: f => { me.later.push(f); },
      toast: (m, ok) => me.said.push([m, ok]),
      api: (name, body) => new Promise((ok, no) => { const act = JSON.parse(JSON.stringify(body)); me.sent.push(act); me.wire.push({ act, ok, no, seen: me.drawn.length }); }),
      dkGet: get => new Promise((ok, no) => me.wire.push({ get, ok, no })),
      build: () => given.window.build(), render: () => given.window.render(), parseRoute: () => given.window.parseRoute(), dkLoad() {}, __x: {},
    }));
    this.PB = g.__x.PB;
  }
  // (what is under way in the page itself runs to its end: its promises, then what it put off)
  async settle() { for (;;) { await new Promise(r => setImmediate(r)); const due = this.later.splice(0); if (!due.length) return; for (const f of due) f(); } }
  arrive(w) { if (!('came' in w)) w.came = deck(w.act ? { act: w.act } : { get: w.get }); return w.came; }
  async land(w) { this.arrive(w); this.wire.splice(this.wire.indexOf(w), 1); w.ok(w.came); await this.settle(); }
  async lose(w) { this.wire.splice(this.wire.indexOf(w), 1); w.no(new Error('lost')); await this.settle(); }
  async through() { await this.settle(); while (this.wire.length) await this.land(this.wire[0]); }
  acts() { return this.wire.filter(w => w.act); }
  async act(what) { const w = this.acts()[0]; must(w && (!what || w.act.do === what), 'not on its way:', what, this.acts().map(w => w.act)); await this.land(w); return w; }
  at(sel) { return this.page.body.querySelector(sel); }
  need(sel) { const el = this.at(sel); must(el, 'not on the page:', sel, this.drawn[this.drawn.length - 1]); return el; }
  field(f) { return this.need(`[data-pb-ver] [data-pb-f=${f}]`); }
  async type(sel, text) { this.page.type(typeof sel === 'string' ? this.need(sel) : sel, text); await this.settle(); }
  async press(sel) { const el = typeof sel === 'string' ? this.need(sel) : sel; must(this.page.press(el), 'cannot be pressed:', sel); await this.settle(); }
  async leave() { this.page.active.blur && this.page.active !== this.page.body && this.page.active.blur(); await this.settle(); }
  async go(hash) { await this.leave(); this.g.location.hash = hash; this.g.route = this.g.window.parseRoute(); this.g.build(); this.g.render(); await this.settle(); }
  async tick() { this.g.render(); await this.settle(); }
  // (the page's own reading, every few seconds)
  async reads() { this.PB.at = 0; this.g.document.hidden = false; await this.tick(); this.g.document.hidden = true; }
  // (the files with a tick, by name, in the order the page says they go out in)
  files() { return this.page.body.querySelectorAll('[data-pb-ver] .pb-file').filter(l => l.querySelector('input').checked).map(l => [+(l.querySelector('.i') || { textContent: 1 }).textContent, l.querySelector('span').textContent]).sort((a, b) => a[0] - b[0]).map(x => x[1]); }
  html() { return this.need('#pbBody').innerHTML; }
}
const row = id => deck({ row: id });
const done = ask => { const r = deck({ act: ask }); must(r.ok, 'the deck refused', ask, r); return r; };
// (a piece of the person's with a version for PLATFORM, and a page with that version open)
async function open(platform, fields, files) {
  const piece = done({ do: 'piece_add', matter: input.matter, title: 'A piece', say: 'Say', files: files || [] }).id;
  const vid = done({ do: 'version_add', id: piece, platform }).id;
  if (fields) done({ do: 'version_set', id: vid, ...fields });
  const p = new Sat('#/publish');
  await p.through();
  await p.press(`[data-pb-cell="${vid}"]`);
  return Object.assign(p, { piece, vid });
}
const gone = p => done({ do: 'piece_drop', id: p.piece });
// (done in another window of the person's, which shows the version as it is there now)
const elsewhere = (what, vid, more) => done({ do: what, id: vid, at: row(vid).at, ...more });
const fields = act => Object.keys(act).filter(k => !['do', 'id', 'at'].includes(k));

// ---------- one after the other, each as it was found ----------
const CASES = {
  async 'kept, and the reading after it lost: what is typed next is all that is sent'(){
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('title'), 'New'); await p.press('[data-pb-save]'); await p.act('version_set');
    for (const w of [...p.wire]) await p.lose(w);
    must(p.field('title').value === 'New', 'not drawn as it was kept', p.html());
    await p.type(p.field('text'), 'More'); await p.press('[data-pb-save]');
    must(same(fields(p.acts()[0].act), ['text']), 'sent besides', p.acts()[0].act);
    await p.through();
    must(same([row(p.vid).title, row(p.vid).text], ['New', 'More']), 'kept', row(p.vid));
  },
  async 'typed on as it was being kept, and right after'() {
    const p = await open('hn', { title: 'Old' });
    await p.type(p.field('title'), 'One'); await p.press('[data-pb-save]');
    await p.type(p.field('title'), 'Two'); await p.act('version_set');
    must(p.field('title').value === 'Two' && row(p.vid).title === 'One', 'lost', p.html());
    await p.press('[data-pb-save]'); must((await p.act('version_set')).came.ok, 'its own saving taken for another’s');
    await p.type(p.field('title'), 'Three'); await p.press('[data-pb-save]');
    must((await p.act('version_set')).came.ok && !p.at('.pb-clash'), 'its own saving taken for another’s');
    await p.through(); must(row(p.vid).title === 'Three' && same(p.PB.edit, {}), 'kept', row(p.vid), p.PB.edit);
  },
  async 'another field changed by another: both are kept, nothing to choose'() {
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('title'), 'Mine');
    done({ do: 'version_set', id: p.vid, text: 'Theirs' });
    await p.press('[data-pb-save]'); must(!(await p.act('version_set')).came.ok, 'went over what was not seen');
    await p.through(); must(!p.at('.pb-clash') && p.field('text').value === 'Theirs' && p.field('title').value === 'Mine', 'drawn', p.html());
    await p.press('[data-pb-save]'); await p.through();
    must(same([row(p.vid).title, row(p.vid).text], ['Mine', 'Theirs']), 'kept', row(p.vid));
  },
  async 'one field changed by both: the person chooses, and only of that one'() {
    for (const mine of [true, false]) {
      const p = await open('hn', null);
      deck({ session: ['bot', 'version', { piece: p.piece, to: 'hn', title: 'Bot one', text: 'Bot text' }] });
      p.g.render(); p.PB.at = 0; await p.go('#/publish'); await p.through();
      await p.type(p.field('title'), 'Mine'); await p.type(p.field('text'), 'My text');
      const r = deck({ session: ['bot', 'version', { piece: p.piece, to: 'hn', title: 'Bot two', text: 'Bot text' }] });
      must(r[0] === 0, 'the session could not write', r);
      await p.press('[data-pb-save]'); await p.through();
      const box = p.need('.pb-clash');
      must(box.textContent.includes('Bot two') && !box.textContent.includes('Bot text') && box.textContent.includes('会话 bot 写的') && p.field('title').value === 'Mine', 'drawn', p.html());
      must(!p.sent.some(a => a.do === 'version_set' && !fields(a).length), 'sent', p.sent);
      await p.press(mine ? '[data-pb-mine]' : '[data-pb-theirs]');
      must(!p.at('.pb-clash') && p.field('title').value === (mine ? 'Mine' : 'Bot two') && p.field('text').value === 'My text', 'chosen', p.html());
      await p.press('[data-pb-save]'); await p.through();
      must(same([row(p.vid).title, row(p.vid).text], [mine ? 'Mine' : 'Bot two', 'My text']), 'kept', row(p.vid));
      gone(p);
    }
  },
  async 'pictures picked by both: the names of both are shown'() {
    const [a, b] = [deck({ file: ['f-00000071', 'one.png'] }), deck({ file: ['f-00000072', 'two.png'] })];
    const p = await open('xiaohongshu', { title: 'T', files: [a] }, [a, b]);
    const box = id => p.need(`[data-pb-file="${id}"]`);
    p.page.tick(box(b)); await p.settle();
    done({ do: 'version_set', id: p.vid, files: [] });
    await p.press('[data-pb-save]'); await p.through();
    const said = p.need('.pb-clash').textContent;
    must(said.includes('（没有选）') && said.includes('你选的：one.png、two.png'), 'said', said);
    await p.press('[data-pb-mine]'); await p.press('[data-pb-save]'); await p.through();
    must(same(row(p.vid).files, [a, b]), 'kept', row(p.vid));
  },
  async 'dropped elsewhere meanwhile: what was typed is shown until it is let go of'() {
    const p = await open('hn', { title: 'Old' });
    await p.type(p.field('title'), 'Not <kept> yet');
    elsewhere('version_drop', p.vid);
    await p.press('[data-pb-save]'); await p.through();
    const box = p.need('.pb-clash');
    must(box.textContent.includes('Not <kept> yet') && box.textContent.includes('「Hacker News」那一版不在了'), 'shown', box.textContent);
    await p.press('.pb-clash [data-pb-copy]'); must(same(p.copied, ['Not <kept> yet']), 'copied', p.copied);
    await p.press('[data-pb-forget]'); must(!p.at('.pb-clash') && same(p.PB.edit, {}), 'still there', p.html());
  },
  async 'dropped by the person’s own press: nothing is kept of it'() {
    const p = await open('hn', { title: 'Old' });
    await p.type(p.field('title'), 'Typed'); await p.press('[data-pb-drop]'); await p.through();
    must(!p.at('.pb-clash') && same(p.PB.edit, {}) && row(p.vid) === null, 'left', p.html());
  },
  async 'made final: with what was typed, once, and its fields wait meanwhile'() {
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('title'), 'Final words');
    const button = p.need('[data-pb-ready]');
    await p.press(button); p.page.press(button); await p.settle();
    must(p.field('title').readOnly && p.need('[data-pb-ready]').disabled && p.need('[data-pb-save]').disabled, 'open meanwhile', p.html());
    await p.tick(); await p.through();
    must(same(p.sent.map(a => a.do), ['version_set', 'version_ready']) && !p.said.length, 'sent', p.sent, p.said);
    must(row(p.vid).state === 'ready' && row(p.vid).title === 'Final words' && p.at('[data-pb-fill]'), 'final', row(p.vid));
    must(p.page.active.dataset.pbV === p.vid, 'the keyboard is lost', p.page.active.tagName);
  },
  async 'a press that leaves the keyboard in the field: it takes no more words, and those typed before go with the press'() {
    for (const [press, state] of [['[data-pb-ready]', 'ready'], ['[data-pb-drop]', undefined]]) {
      const p = await open('hn', { title: 'Old', text: 'Words' });
      await p.type(p.field('title'), 'Typed'); p.page.fire('click', p.need(press)); await p.settle();
      must(p.field('title').readOnly && p.field('text').readOnly && p.page.active === p.page.body, 'it still takes words', p.html());
      await p.through();
      const v = row(p.vid);
      must((v ? v.state : undefined) === state && (!v || v.title === 'Typed') && same(p.PB.edit, {}), 'came to', v, p.html());
    }
  },
  async 'made final elsewhere while it was typed into: the words are shown beside it, and are in their field again with the draft'() {
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('text'), 'Late words'); elsewhere('version_ready', p.vid);
    await p.press('[data-pb-save]'); await p.through();
    must(row(p.vid).state === 'ready' && p.field('text').value === 'Words' && p.need('.pb-clash').textContent.includes('Late words'), 'lost', p.html());
    await p.press('[data-pb-back]'); await p.through();
    must(!p.at('.pb-clash') && p.field('text').value === 'Late words', 'not in its field again', p.html());
  },
  async 'nothing typed, nothing sent: the model’s draft stays the model’s'() {
    const p = await open('hn', null);
    deck({ session: ['bot', 'version', { piece: p.piece, to: 'hn', title: 'Bot one' }] }); await p.reads(); await p.through();
    const was = row(p.vid); must(was.by === 'bot', 'written by', was);
    await p.press('[data-pb-save]'); await p.through();
    must(!p.sent.length && same(row(p.vid), was) && p.said.length === 1, 'sent', p.sent, row(p.vid));
    // (typed, and put back as it was)
    await p.type(p.field('title'), 'Other'); await p.type(p.field('title'), 'Bot one'); await p.press('[data-pb-save]'); await p.through();
    must(same(row(p.vid), was) && same(p.PB.edit, {}), 'the person’s now', row(p.vid));
  },
  async 'kept as the deck writes it, the answer lost: nobody chooses between their own words'() {
    for (const [platform, f, typed, kept] of [['reddit', 'where', ' r/rust ', 'rust'], ['x', 'tags', '#猫，狗', '猫, 狗'], ['hn', 'title', ' Two  words ', 'Two words']]) {
      const p = await open(platform, { title: 'T', text: 'Words' });
      await p.type(p.field(f), typed); await p.press('[data-pb-save]');
      p.arrive(p.acts()[0]); await p.lose(p.acts()[0]); await p.through();
      must(!p.at('.pb-clash') && same(p.PB.edit, {}) && p.field(f).value === kept, 'to choose', f, p.html());
      // (typed the same in two windows, and kept by the other)
      await p.type(p.field(f), typed.replace(/rust|猫|Two/, '$&x')); done({ do: 'version_set', id: p.vid, [f]: typed.replace(/rust|猫|Two/, '$&x') });
      await p.press('[data-pb-save]'); await p.through();
      must(!p.at('.pb-clash') && same(p.PB.edit, {}) && p.field(f).value === kept.replace(/rust|猫|Two/, '$&x'), 'to choose', f, p.html());
    }
  },
  async 'a file taken off the piece is the version’s until it is taken off there: shown, said, and in the order it goes out in'() {
    const [a, b] = [deck({ file: ['f-00000081', 'one.png'] }), deck({ file: ['f-00000082', 'two.png'] })];
    const p = await open('xiaohongshu', { title: 'T', text: 'Words', files: [a, b] }, [a, b]);
    const box = id => p.need(`[data-pb-file="${id}"]`), tick = async id => { must(!box(id).disabled, 'cannot be ticked', p.html()); p.page.tick(box(id)); await p.settle(); };
    const save = async () => { await p.press('[data-pb-save]'); await p.through(); return row(p.vid).files; };
    must(same(p.files(), ['one.png', 'two.png']), 'shown', p.html());
    done({ do: 'piece_set', id: p.piece, files: [b] }); await p.reads(); await p.through();
    must(same(p.files(), ['one.png', 'two.png']) && box(a).closest('label').textContent.includes('这篇稿里已经拿掉了') && !box(b).closest('label').textContent.includes('拿掉'), 'shown', p.html());
    // (unticked and ticked again it goes last, and that is what is kept)
    await tick(a); must(same(p.files(), ['two.png']) && !box(a).disabled, 'shown', p.html());
    await tick(a); must(same(p.files(), ['two.png', 'one.png']) && p.page.active === box(a), 'shown', p.html(), p.page.active.dataset);
    must(same(await save(), [b, a]) && same(p.files(), ['two.png', 'one.png']), 'kept', row(p.vid));
    await tick(a); must(same(await save(), [b]) && !p.at(`[data-pb-file="${a}"]`), 'kept', row(p.vid), p.html());
    // (gone from 「页面和文件」: said, and to be taken off, never to be put on again)
    await p.press('[data-pb-ready]'); await p.through(); deck({ unfile: b });
    await p.press('[data-pb-fill]'); await p.through();
    must(row(p.vid).state === 'ready' && p.said.length === 1 && p.said[0][0].includes('there no more') && same(p.files(), ['（不在了）']), 'handed over', p.said, p.html());
    await p.press('[data-pb-back]'); await p.through(); await tick(b);
    must(box(b).disabled && !box(b).checked && same(await save(), []), 'kept', row(p.vid), p.html());
  },
  async 'handed to a session with what is said beside the button, or not at all'() {
    const ours = more => deck({ own: ['ours', JSON.stringify({ ...JSON.parse(fs.readFileSync(input.publish_js.replace('web/publish.js', 'platforms/hn.json'), 'utf8')), id: 'ours', name: 'Ours', name_zh: 'Ours', ...more })] });
    ours({ fill: 'First steps. Do not press the button.' });
    const p = await open('ours', { title: 'T', text: 'Words' }), before = deck({ started: 1 }), who = () => p.need('.pb-fillwhat').textContent, link = 'https://example.invalid/other';
    await p.press('[data-pb-ready]'); await p.through();
    must(who().includes('由 Claude Code 来填') && who().includes('账号没有写') && who().includes('First steps'), 'said', who());
    for (const [change, shown] of [
      [() => done({ do: 'piece_set', id: p.piece, link }), () => p.field('link').value === link],
      [() => done({ do: 'account_set', platform: 'ours', account: '@theirs' }), () => who().includes('账号是 @theirs')],
      [() => done({ do: 'fill_set', agent: 'claude', model: 'opus', effort: 'high' }), () => who().includes('由 Claude Code（opus，high）来填')],
      [() => done({ do: 'fill_set', agent: 'codex' }), () => who().includes('由 Codex 来填')],
      [() => ours({ fill: 'Second steps. Do not press the button.' }), () => who().includes('Second steps') && !who().includes('First steps')],
      [() => ours({ fill: 'Second steps. Do not press the button.', compose: 'https://news.example.invalid/submit' }), () => who().includes('news.example.invalid')],
    ]) {
      change(); p.said.length = 0; await p.press('[data-pb-fill]'); await p.through();
      must(deck({ started: 1 }) === before && row(p.vid).state === 'ready' && p.said.length === 1 && !p.said[0][1], 'handed over unseen', String(change), p.said);
      must(shown(), 'not shown anew', String(change), who());
    }
    await p.press('[data-pb-fill]'); await p.through();
    const h = deck({ handed: 1 });
    must(deck({ started: 1 }) === before + 1 && h.agent === 'codex' && [link, '@theirs', 'Second steps', 'https://news.example.invalid/submit'].every(x => h.prompt.includes(x)), 'handed over', h);
  },
  async 'made final with the link that is shown, or not at all'() {
    const p = await open('hn', { title: 'T', text: 'Words' }), link = 'https://example.invalid/other';
    done({ do: 'piece_set', id: p.piece, link }); await p.press('[data-pb-ready]'); await p.through();
    must(row(p.vid).state === 'draft' && p.said.length === 1 && p.field('link').value === link, 'final unseen', p.said, p.html());
    await p.press('[data-pb-ready]'); await p.through(); must(row(p.vid).state === 'ready', 'not final', p.said);
    await p.press('[data-pb-copy=link]'); must(same(p.copied, [link]), 'copied', p.copied);
  },
  async 'taken back, dropped, or said not to be posted as it was drawn: another window’s newer one is left alone'() {
    const url = 'https://news.ycombinator.com/item?id=', p = await open('hn', { title: 'Approved', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    elsewhere('version_back', p.vid); done({ do: 'version_set', id: p.vid, title: 'Other' }); elsewhere('version_ready', p.vid);
    await p.press('[data-pb-back]'); p.field('title').focus(); await p.through();
    must(row(p.vid).state === 'ready' && p.field('title').value === 'Approved', 'taken back', row(p.vid), p.html());
    // (nothing is drawn over the field it stands in: what is copied is what the field says)
    p.page.fire('click', p.need('[data-pb-copy=title]')); await p.settle(); must(same(p.copied, ['Approved']), 'copied', p.copied);
    await p.leave(); must(p.field('title').value === 'Other', 'not drawn anew', p.html());
    await p.press('[data-pb-back]'); await p.through(); must(row(p.vid).state === 'draft', 'not taken back', row(p.vid));
    done({ do: 'version_set', id: p.vid, title: 'New final' }); elsewhere('version_ready', p.vid);
    await p.press('[data-pb-drop]'); await p.through();
    must(row(p.vid) && row(p.vid).state === 'ready' && p.field('title').value === 'New final', 'dropped', row(p.vid), p.html());
    elsewhere('posted', p.vid, { url: url + 1 }); await p.reads(); await p.through();
    elsewhere('unposted', p.vid); elsewhere('posted', p.vid, { url: url + 2 });
    await p.press('[data-pb-unpost]'); await p.through();
    must(row(p.vid).state === 'posted' && p.need('.pb-post a').getAttribute('href') === url + 2, 'its record is gone', row(p.vid), p.html());
    await p.press('[data-pb-unpost]'); await p.through(); must(row(p.vid).state !== 'posted', 'still posted', row(p.vid));
  },
  async 'pressed while what was read since waits to be drawn: it is done to what was drawn, or not at all'() {
    const url = 'https://news.ycombinator.com/item?id=', set = p => done({ do: 'version_set', id: p.vid, title: 'Newer' });
    const again = p => { elsewhere('version_back', p.vid); set(p); elsewhere('version_ready', p.vid); };
    for (const [button, change, before] of [
      ['drop', set], ['ready', set], ['ready', p => done({ do: 'piece_set', id: p.piece, link: 'https://example.invalid/Newer' })],
      ['back', again, ['version_ready']], ['fill', again, ['version_ready']], ['fill', () => done({ do: 'account_set', platform: 'hn', account: '@Newer' }), ['version_ready']],
      ['unpost', p => { elsewhere('unposted', p.vid); elsewhere('posted', p.vid, { url: url + 2 }); }, ['version_ready', 'posted']],
    ]) {
      const p = await open('hn', { title: 'Old', text: 'Words' }); done({ do: 'account_set', platform: 'hn', account: '' });
      for (const what of before || []) elsewhere(what, p.vid, { url: url + 1 });
      await p.reads(); await p.through();
      p.field('title').focus(); change(p); await p.reads(); await p.through();
      must(p.PB.redraw && !/Newer|id=2/.test(p.html()), 'drawn over the field it stands in', button, p.html());
      const was = row(p.vid), started = deck({ started: 1 });
      await p.press(`[data-pb-${button}]`); await p.through();
      must(same(row(p.vid), was) && deck({ started: 1 }) === started && p.said.length === 1 && !p.said[0][1], 'done to what was not shown', button, was, row(p.vid), p.said);
      must(/Newer|id=2/.test(p.html()), 'not drawn anew', button, p.html());
    }
  },
  async 'while it is being handed over its address waits too'() {
    const p = await open('hn', { title: 'T', text: 'Words' }), url = '[data-pb-urlform] [name=url]';
    await p.press('[data-pb-ready]'); await p.through(); await p.press('[data-pb-fill]');
    await p.type(url, 'https://news.ycombinator.com/item?id=5');
    must(p.need('[data-pb-urlform] button').disabled, 'can be sent', p.html());
    p.page.enter(p.page.active); await p.settle(); must(p.acts().length === 1, 'sent', p.sent);
    await p.through(); must(row(p.vid).state === 'filling' && p.need(url).value.endsWith('id=5'), 'gone', p.html());
    p.need(url).focus(); await p.leave(); await p.type(url, 'https://news.ycombinator.com/item?id=5'); await p.leave();
    await p.press('[data-pb-urlform] button'); await p.through(); must(row(p.vid).state === 'posted', 'not posted', row(p.vid));
  },
  async 'a form for each piece: another opened, folded, or refused, each keeps what was typed until it is saved or let go of'() {
    const p = await open('hn', { title: 'T' }), form = id => `[data-pb-form="${id}"] `, mine = form(p.piece);
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press(`[data-pb-editp="${p.piece}"]`); await p.through();
    must(!p.at('.pb-ph .pb-flag'), 'said to be changed', p.html());
    await p.type(mine + '[name=say]', 'Changed <here>'); await p.leave();
    await p.press('[data-pb-new]'); await p.type(form('') + '[name=title]', 'Another'); await p.type(form('') + '[name=say]', 'Its words');
    p.page.enter(p.need(form('') + '[name=title]')); await p.settle();  // (no project chosen: it is refused)
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press(`[data-pb-open="${p.piece}"]`);  // (folded and unfolded meanwhile)
    await p.through();
    must(p.need(form('') + '[name=title]').value === 'Another' && p.need(form('') + '[name=say]').value === 'Its words' && !p.need('#pbErr').hidden, 'the new one is gone', p.html());
    must(p.need(mine + '[name=say]').value === 'Changed <here>' && p.at('.pb-ph .pb-flag'), 'the other is gone', p.html());
    await p.press(mine + '[type=submit]'); await p.through();
    must(!p.at(mine) && deck({ piece: p.piece }).say === 'Changed <here>' && p.need(form('') + '[name=title]').value === 'Another', 'kept', deck({ piece: p.piece }), p.html());
    must(same(fields(p.sent.find(a => a.do === 'piece_set')), ['say']), 'sent besides', p.sent);
    // (let go of; and saved as it was, nothing is sent)
    await p.press(form('') + '[data-pb-cancel]'); must(!p.at('#pbForm') && same(p.PB.forms, {}), 'still there', p.html());
    const n = p.sent.length; await p.press(`[data-pb-editp="${p.piece}"]`); await p.through(); await p.press(mine + '[type=submit]'); await p.through();
    must(p.sent.length === n && !p.at(mine), 'sent', p.sent);
  },
  async 'a piece changed elsewhere while its form is open: neither is lost, and only what was typed is sent'() {
    const p = await open('hn', { title: 'T' }), mine = `[data-pb-form="${p.piece}"] `;
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press(`[data-pb-editp="${p.piece}"]`); await p.through();
    await p.type(mine + '[name=say]', 'Mine');
    done({ do: 'piece_set', id: p.piece, title: 'Their title', say: 'Theirs' });
    await p.press(mine + '[type=submit]'); await p.through();
    must(deck({ piece: p.piece }).say === 'Theirs' && p.need(mine + '[name=say]').value === 'Mine' && !p.need(mine + '.pb-err').hidden, 'gone over unseen', deck({ piece: p.piece }), p.html());
    must(p.need(mine + '.pb-kept').textContent.includes('Theirs') && p.need(mine + '[name=title]').value === 'Their title', 'not shown', p.html());
    await p.press(mine + '[type=submit]'); await p.through();
    must(same([deck({ piece: p.piece }).title, deck({ piece: p.piece }).say], ['Their title', 'Mine']) && !p.at(mine), 'kept', deck({ piece: p.piece }));
    // (changed to the same by both: nothing to say)
    await p.press(`[data-pb-editp="${p.piece}"]`); await p.through(); await p.type(mine + '[name=say]', 'Alike');
    done({ do: 'piece_set', id: p.piece, say: 'Alike' }); await p.leave(); await p.reads(); await p.through();
    must(!p.at(mine + '.pb-kept') && !p.at('.pb-ph .pb-flag') && p.need(mine + '[name=say]').value === 'Alike', 'said', p.html());
  },
  async 'a project’s files: chosen, they are there at once; not read, that is said, and they can be asked for again'() {
    deck({ file: ['f-00000091', 'four.png'] });
    const p = new Sat('#/publish'); await p.through(); await p.press('[data-pb-new]');
    const files = () => p.wire.find(w => w.get && w.get.includes('files=')), choose = async mid => { p.page.choose(p.need('#pbForm [name=matter]'), mid); await p.settle(); };
    await choose(input.matter); must(p.need('#pbForm').textContent.includes('读取中') && files(), 'not asked for', p.html());
    await p.lose(files());
    must(p.need('#pbForm').textContent.includes('没能读到这件事的文件') && !p.need('#pbForm').textContent.includes('还没有文件'), 'said', p.html());
    must(p.page.active.name === 'matter', 'the keyboard is lost', p.page.active.name);
    await p.press('#pbForm [data-pb-files]'); await p.land(files());
    must(p.need('#pbForm').textContent.includes('four.png') && !p.at('#pbForm [data-pb-files]'), 'not read again', p.html());
    // (read anew when the form is opened again, those read before shown meanwhile, and still there when that is lost)
    await p.press('[data-pb-cancel]'); await p.press('[data-pb-new]'); await choose(input.matter);
    must(p.need('#pbForm').textContent.includes('four.png') && files(), 'not shown', p.html());
    await p.lose(files()); must(p.need('#pbForm').textContent.includes('four.png') && p.at('#pbForm [data-pb-files]'), 'gone', p.html());
  },
  async 'a new piece refused while the keyboard is elsewhere: it stays there'() {
    const p = new Sat('#/publish'); await p.through(); p.page.body.insertAdjacentHTML('beforeend', '<input name="outside">');
    await p.press('[data-pb-new]'); await p.type('#pbForm [name=title]', 'Mine'); p.page.enter(p.page.active); await p.settle();
    await p.type('[name=outside]', 'other words'); await p.through();
    must(p.page.active.name === 'outside' && !p.need('#pbErr').hidden && p.need('#pbForm [name=title]').value === 'Mine', 'the keyboard was taken away', p.page.active.name, p.html());
  },
  async 'the keyboard stays with its platform, though another asks for a key of the same name'() {
    deck({ own: ['youtube2', JSON.stringify({ ...JSON.parse(fs.readFileSync(input.publish_js.replace('web/publish.js', 'platforms/youtube.json'), 'utf8')), id: 'youtube2', name: 'YouTube 2', name_zh: 'YouTube 2' })] });
    const p = new Sat('#/publish/platforms'), at = id => `[data-pb-row=${id}] [data-pb-secretform] button`; await p.through();
    for (const id of ['youtube', 'youtube2']) await p.press(`[data-pb-plat=${id}]`);
    for (const id of ['youtube2', 'youtube']) {
      p.need(at(id)).focus(); p.PB.sig = ''; await p.tick();
      must(p.page.active === p.need(at(id)), 'the keyboard went to', p.page.active.closest('[data-pb-row]') && p.page.active.closest('[data-pb-row]').dataset.pbRow, id);
    }
  },
  async 'drafted over one’s own words: over those asked about, as they were then'() {
    const p = await open('hn', { title: 'Mine' }), draft = `[data-pb-draft="${p.piece}"]`; await p.press(`[data-pb-open="${p.piece}"]`);
    const pick = async () => { p.page.tick(p.need('[data-pb-pick=hn]')); await p.settle(); };
    await pick(); await p.press(draft); must(!p.sent.length && p.need(draft).textContent.includes('Hacker News'), 'not asked', p.sent, p.html());
    const at = row(p.vid).at; done({ do: 'version_set', id: p.vid, title: 'Mine, newer' }); await p.reads(); await p.through();
    await p.press(draft); await p.through();
    must(same(p.sent[0].sure, { hn: at }) && same(p.said, [['你改过的那些没动', true]]) && row(p.vid).title === 'Mine, newer', 'went over it', p.sent, p.said);
  },
  async 'copied is what is shown, not what a reading has brought since'() {
    const p = await open('hn', { title: 'Shown', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    await p.type('[data-pb-urlform] [name=url]', 'https://');  // (nothing is drawn over what is being typed)
    elsewhere('version_back', p.vid); done({ do: 'version_set', id: p.vid, title: 'Newer' }); elsewhere('version_ready', p.vid);
    await p.reads(); await p.through();
    p.page.fire('click', p.need('[data-pb-copy=title]')); await p.settle();
    must(same(p.copied, ['Shown']), 'copied', p.copied, p.html());
  },
  async 'handed to a session: once, however often it is pressed; an answer lost lets go of it'() {
    const p = await open('hn', { title: 'T', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    const before = deck({ started: 1 });
    await p.press('[data-pb-fill]'); await p.tick();
    must(p.need('[data-pb-fill]').disabled && p.need('[data-pb-back]').disabled, 'can be pressed again', p.html());
    p.page.fire('click', p.need('[data-pb-fill]')); await p.settle();
    must(p.acts().length === 1, 'sent', p.sent);
    p.arrive(p.acts()[0]); await p.lose(p.acts()[0]);
    must(p.said.length === 1 && !p.said[0][1] && same(p.PB.going, {}), 'waits for ever', p.said);
    await p.through();
    must(row(p.vid).state === 'filling' && deck({ started: 1 }) === before + 1 && p.at('[data-pb-back]') && !p.at('[data-pb-fill]'), 'handed over', row(p.vid), p.html());
  },
  async 'an account put back while it was being kept: the last one typed is the one kept, before a post is handed over'() {
    const p = await open('hn', { title: 'T', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    await p.go('#/publish/platforms'); await p.through();
    const acct = '[data-pb-acctform=hn] [name=account]', save = '[data-pb-acctform=hn] button';
    await p.type(acct, '@other'); must(!p.need(save).hidden, 'no way to keep it'); await p.leave();
    await p.type(acct, ''); await p.leave();
    await p.go('#/publish');
    await p.press('[data-pb-fill]');
    await p.type('[data-pb-urlform] [name=url]', 'https://n');  // (a field gone to meanwhile keeps the keyboard)
    must(same(p.acts().map(w => [w.act.do, w.act.account]), [['account_set', '@other']]), 'more than one at a time', p.sent);
    await p.act('account_set'); must(p.acts()[0].act.account === '', 'not in order', p.sent);
    await p.act('account_set'); must(p.acts()[0].act.do === 'version_fill' && deck({ account: 'hn' }) === '', 'handed over with', deck({ account: 'hn' }));
    await p.through();
    must(p.page.active.name === 'url' && row(p.vid).state === 'filling', 'the keyboard was taken away', p.page.active.name);
    await p.leave(); elsewhere('version_back', p.vid);
  },
  async 'an account refused: nothing is handed over'() {
    const p = await open('hn', { title: 'T', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    p.PB.acct = { hn: 'x'.repeat(2000) };
    await p.press('[data-pb-fill]'); await p.through();
    must(!p.sent.some(a => a.do === 'version_fill') && row(p.vid).state === 'ready' && !p.need('[data-pb-fill]').disabled, 'handed over', p.sent);
  },
  async 'which agent fills, and on what: the last one chosen, whatever is on its way'() {
    const p = new Sat('#/publish/platforms'); await p.through();
    const agent = () => p.need('#pbFillForm [name=agent]'), model = () => p.need('#pbFillForm [name=model]'), fill = () => deck({ fill: 1 });
    p.page.choose(agent(), 'codex'); await p.settle();
    must(model().hidden && same(p.acts()[0].act, { do: 'fill_set', agent: 'codex' }), 'sent', p.sent);
    p.page.choose(agent(), 'claude'); await p.settle(); await p.type(model(), 'sonnet'); await p.leave();
    await p.act('fill_set'); must(agent().value === 'claude' && model().value === 'sonnet', 'what was chosen since is lost', p.html());
    await p.through(); must(same([fill().agent, fill().model], ['claude', 'sonnet']), 'kept', fill());
    // (one kept, the reading after it lost: the next is not put together from the older one)
    p.page.choose(agent(), 'codex'); await p.settle(); await p.through();
    p.page.choose(agent(), 'claude'); await p.settle(); await p.act('fill_set'); for (const w of [...p.wire]) await p.lose(w);
    await p.type(model(), 'opus'); await p.leave(); await p.through();
    must(same([fill().agent, fill().model], ['claude', 'opus']), 'kept', fill());
    // (a model given while another is being kept, then Codex: it is there as Claude Code is chosen again)
    await p.type(model(), 'haiku'); await p.leave(); await p.type(model(), 'sonnet'); p.page.enter(model()); await p.settle();
    p.page.choose(agent(), 'codex'); await p.settle(); await p.through(); must(same([fill().agent, fill().model], ['codex', 'sonnet']), 'kept', fill());
    p.page.choose(agent(), 'claude'); await p.settle(); must(model().value === 'sonnet' && !model().hidden, 'drawn', p.html()); await p.through();
    // (one the deck does not know: said, still there to be mended, and no hindrance to Codex)
    await p.type(model(), '--no model'); await p.leave(); await p.through();
    must(p.said.length === 1 && !p.said[0][1] && model().value === '--no model' && fill().model === 'sonnet', 'refused', p.said, p.html());
    p.page.choose(agent(), 'codex'); await p.settle(); await p.through();
    must(p.said.length === 1 && p.PB.fill === null && same([fill().agent, fill().model], ['codex', 'sonnet']), 'kept', fill(), p.said, p.PB.fill);
    p.page.choose(agent(), 'claude'); await p.settle(); await p.through(); must(model().value === 'sonnet', 'drawn', p.html());
  },
  async 'chosen from a list, the keyboard stays on it; gone elsewhere meanwhile, it is left there'() {
    const p = new Sat('#/publish/platforms'), agent = () => p.need('#pbFillForm [name=agent]'); await p.through();
    p.page.body.insertAdjacentHTML('beforeend', '<input name="outside">');
    p.page.choose(agent(), agent().value === 'codex' ? 'claude' : 'codex'); await p.settle(); await p.act('fill_set'); await p.through();
    must(p.page.active === agent(), 'the keyboard is lost', p.page.active.name);
    p.page.choose(agent(), agent().value === 'codex' ? 'claude' : 'codex'); await p.settle(); await p.act('fill_set');
    p.need('[name=outside]').focus(); await p.through();
    must(p.page.active.name === 'outside', 'the keyboard was taken away', p.page.active.name);
  },
  async 'a new piece by Enter: its form goes once it is made; refused, the words, the reason and the keyboard stay'() {
    const p = new Sat('#/publish'); await p.through();
    await p.press('[data-pb-new]');
    must(p.page.active.name === 'title', 'the keyboard is not in the title');
    p.page.choose(p.need('#pbForm [name=matter]'), input.matter); await p.settle(); await p.through();
    await p.type('#pbForm [name=say]', 'What to say'); p.need('#pbForm [name=title]').focus(); await p.settle();
    p.page.enter(p.page.active); await p.settle();
    must(p.need('#pbForm').getAttribute('inert') !== null, 'takes words that are not sent', p.html());
    await p.through();
    must(p.need('#pbForm [name=say]').value === 'What to say' && !p.need('#pbErr').hidden && p.need('#pbErr').textContent && p.page.active.name === 'title', 'refused', p.html());
    await p.leave(); await p.tick(); must(!p.need('#pbErr').hidden, 'the reason is gone', p.html());
    await p.type('#pbForm [name=title]', 'By Enter'); must(p.need('#pbErr').hidden, 'the reason stays');
    p.page.enter(p.page.active); await p.settle(); await p.through();
    must(!p.at('#pbForm') && p.html().includes('By Enter'), 'the form stays', p.html());
  },
  async 'the keyboard stays with its platform; a key pasted and not sent is still there in a frame built anew'() {
    const p = new Sat('#/publish/platforms'); await p.through();
    await p.type('[data-pb-acctform=reddit] [name=account]', '@me'); await p.press('[data-pb-acctform=reddit] button'); await p.through();
    must(p.page.active.dataset.pbPlat === 'reddit' && deck({ account: 'reddit' }) === '@me', 'the keyboard went to', p.page.active.dataset);
    await p.press('[data-pb-plat=youtube]');
    await p.type('[data-pb-secretform] [name=value]', 'made-up-key'); await p.leave();
    p.g.build(); p.g.render(); await p.settle();
    must(p.need('[data-pb-secretform] [name=value]').value === 'made-up-key', 'gone', p.html());
    await p.go('#/publish'); await p.go('#/publish/platforms');
    must(p.need('[data-pb-secretform] [name=value]').value === '' && !p.PB.keys, 'held on to');
  },
  async 'handed over, or its link pasted, as it was drawn: one changed since is refused and drawn anew, the link still typed'() {
    const p = await open('hn', { title: 'Seen', text: 'Words' }), url = '[data-pb-urlform] [name=url]', link = 'https://news.ycombinator.com/item?id=1';
    const changed = title => { elsewhere('version_back', p.vid); done({ do: 'version_set', id: p.vid, title }); elsewhere('version_ready', p.vid); };
    await p.press('[data-pb-ready]'); await p.through();
    const before = deck({ started: 1 });
    changed('Not seen'); await p.press('[data-pb-fill]'); await p.through();
    must(deck({ started: 1 }) === before && row(p.vid).state === 'ready' && p.field('title').value === 'Not seen', 'handed over unseen', row(p.vid), p.html());
    changed('Nor this'); await p.type(url, link); p.page.enter(p.page.active); await p.settle(); await p.through();
    must(row(p.vid).state === 'ready' && p.field('title').value === 'Nor this' && p.need(url).value === link, 'posted unseen', row(p.vid), p.html());
    p.need(url).focus(); p.page.enter(p.page.active); await p.settle(); await p.through();
    must(row(p.vid).state === 'posted' && same(p.PB.url, {}) && !p.at(url), 'not posted', row(p.vid), p.html());
  },
  async 'platforms of one name are told apart, one without a name goes by its id; a box ticked is no typing'() {
    const p = await open('xiaohongshu', { title: 'T' }, [deck({ file: ['f-00000073', 'three.png'] })]), { pbPlat, pbPName, pbTyping } = p.g.__x;
    p.page.tick(p.need('[data-pb-file]')); must(!pbTyping(), 'a box is typed into');
    p.field('title').focus(); must(pbTyping(), 'a field is not');
    p.need('[data-pb-addsel]').focus(); must(pbTyping(), 'a list is not'); await p.leave();
    p.PB.j.platforms.push({ ...pbPlat('hn'), id: 'hn2' }, { id: 'nameless' });
    const names = ['hn', 'hn2', 'nameless', 'x'].map(id => pbPName(pbPlat(id), id));
    must(same(names, ['Hacker News (hn)', 'Hacker News (hn2)', 'nameless', 'X（推特）']), 'called', names);
  },
  async 'a platform whose file has a fault since sends nobody anywhere'() {
    const p = await open('mine', { title: 'T' });
    await p.press('[data-pb-ready]'); await p.through(); must(p.at('[data-pb-fill]'), 'cannot be handed over', p.html());
    deck({ spoil: 'mine' }); await p.go('#/publish'); await p.through();
    must(!p.at('[data-pb-fill]') && !p.at('.pb-fillwhat') && p.at('[data-pb-back]') && p.need('[data-pb-ver]').textContent.includes('这个平台的文件现在用不了'), 'drawn', p.html());
  },
};

// ---------- in any order ----------
// Turns taken at random, the same for the same seed: the person types, ticks files, leaves a field, presses what can be
// pressed; a request reaches the deck, its answer the page, or either is lost; a session or another window changes the
// version, its piece, the account or the agent that fills. After each: what was typed is kept, or still in the page, or was
// let go of by the person's own press; nobody's words are written over before the page showed them; what is made final,
// taken back, dropped or handed over is what stood on the page as that was pressed: the words, the link, the files in
// their order, and beside 「让会话去填」 the agent and the account.
function dice(seed) { let a = seed >>> 0; const n = () => { a = (a + 0x6d2b79f5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; return { n, of: list => list[Math.floor(n() * list.length)] }; }
let words = 0;
const word = who => `${who}${++words}.`;
async function anyOrder(seed) {
  const d = dice(seed), tally = {};
  story = [`seed ${seed}`];
  // (one with a link, or one with files; `typed`: what was typed, until it is kept, or let go of by the person; `kept`: what
  // of it was kept, its answer lost, so that the page may still have it as not saved; `others`: what others wrote)
  const platform = d.of(['hn', 'xiaohongshu']), files = platform === 'hn' ? [] : ['one', 'two', 'three'].map((n, i) => deck({ file: [`f-000000a${i}`, n + '.png'] })), some = () => files.filter(() => d.n() < .6);
  const p = await open(platform, { ...(d.n() < .5 ? { title: word('first'), text: word('first') } : {}), files: some() }, files), typed = {}, kept = {}, others = new Set();
  const write = (who, f) => { const text = word(who); others.add(text); return { [f]: text }; };
  const count = k => { tally[k] = (tally[k] || 0) + 1; };
  const reads = () => p.reads();
  // (what stands on the page now: what is about to be acted on)
  const link = () => (p.at('[data-pb-ver] [data-pb-f=link]') || { value: '' }).value;
  const stands = () => ({ title: p.field('title').value, text: p.field('text').value, link: link(), files: p.files(), who: (p.at('.pb-fillwhat .who') || { textContent: '' }).textContent });
  const named = v => v.files.map(id => files.indexOf(id)).map(i => ['one.png', 'two.png', 'three.png'][i]);
  const says = v => ({ title: v.title, text: v.text, files: named(v) });
  const see = () => {
    const ed = p.PB.edit[p.vid] || {};
    // (files ticked as another had ticked them by then: no change of the person's any more)
    if (typed.files && !ed.files && same(p.files(), named(typed))) delete typed.files;
    for (const [f, x] of Object.entries(typed)) must(same(ed[f], x), `typed into ${f} and gone:`, x, ed, row(p.vid));
    if (p.PB.going[p.vid]) must(p.page.body.querySelectorAll('[data-pb-ver] [data-pb-f]').every(x => x.readOnly) && p.page.body.querySelectorAll('[data-pb-file]').every(x => x.disabled), 'it takes words while it waits', p.html());
  };
  const reach = w => {
    if ('came' in w) return;
    const was = row(p.vid), r = p.arrive(w), now = row(p.vid);
    story.push(`the deck gets ${JSON.stringify(w.act || w.get)}: ${w.act ? JSON.stringify([r.ok, r.msg, r.at]) : 'read'}`);
    if (!w.act || !r.ok) return;
    if (w.act.do === 'version_set') for (const f of fields(w.act)) {
      if (same(typed[f], w.act[f])) delete typed[f];
      if (others.has(was[f]) && was[f] !== w.act[f]) must(p.drawn.slice(0, w.seen).some(h => h.includes(was[f])), `${f} written over before it was shown:`, was[f], w.act);
    }
    const s = w.shown || {}, shown = { title: s.title, text: s.text, files: s.files };
    if (w.act.do === 'version_ready') { count('final'); must(same(shown, says(now)) && s.link === (platform === 'hn' ? deck({ piece: p.piece }).link : ''), 'made final is not what was shown:', s, now, deck({ piece: p.piece })); }
    if (w.act.do === 'version_back') { count('taken back'); must(same(shown, says(was)), 'taken back is not what was shown:', s, was); }
    if (w.act.do === 'version_drop') {
      count('dropped');
      for (const f of ['title', 'text', 'files']) if (!(f in typed)) must(same(shown[f], says(was)[f]), `dropped is not what was shown (${f}):`, s, was);
      for (const f of Object.keys(typed)) delete typed[f];
    }
    if (w.act.do === 'version_fill') {
      count('handed over');
      const h = deck({ handed: 1 }), told = `[post begins`, at = h.prompt.indexOf(told), said = (h.prompt.match(/posts there as: (.*?)\. If the page/) || [])[1] || '';
      for (const x of [s.title, s.text, s.link]) if (x) must(h.prompt.indexOf(x, at) > 0, 'handed over without', x, h.prompt);
      must(same((h.prompt.match(/^- \w+\.png/gm) || []).map(x => x.slice(2)), s.files), 'handed over with other files', s.files, h.prompt);
      must(said ? s.who.includes(`账号是 ${said}；`) : s.who.includes('账号没有写'), 'handed over for another account', said, s.who);
      must(s.who.startsWith(h.agent === 'codex' ? '由 Codex 来填' : h.how.model ? `由 Claude Code（${h.how.model}）来填` : '由 Claude Code 来填'), 'handed to another agent', h.agent, h.how, s.who);
    }
  };
  const land = w => p.land(w);
  let shown = null;
  const mark = () => { for (const w of p.acts()) if (w.act.do !== 'version_set' && !w.shown) w.shown = shown; };
  for (let i = 0; i < 40; i++) {
    const n = d.n(), open = [...p.page.body.querySelectorAll('[data-pb-ver] [data-pb-f]')].filter(x => !x.readOnly && x.dataset.pbF in { title: 1, text: 1 });
    if (n < .3 && open.length) {
      const el = d.of(open), text = word('typed'); story.push(`types ${text} into ${el.dataset.pbF}`);
      typed[el.dataset.pbF] = text; await p.type(el, text); count('typed');
    } else if (n < .33) { story.push('leaves the field'); await p.leave(); }
    else if (n < .4) {
      const boxes = p.page.body.querySelectorAll('[data-pb-file]').filter(x => !x.disabled); if (!boxes.length) continue;
      // (what it is to be: without it, or with it last, whatever the page makes of it)
      const el = d.of(boxes), name = ['one.png', 'two.png', 'three.png'][files.indexOf(el.dataset.pbFile)], want = [...p.files().filter(x => x !== name), ...(el.checked ? [] : [name])];
      story.push(`${el.checked ? 'unticks' : 'ticks'} ${name}`); count('ticked'); p.page.tick(el); await p.settle();
      typed.files = want.map(x => files[['one.png', 'two.png', 'three.png'].indexOf(x)]);
      // (made final or dropped elsewhere, and drawn so with this very tick: it is said beside what is final, or in its place)
      const beside = !p.at('[data-pb-save]') && same((p.PB.edit[p.vid] || {}).files, typed.files) && p.need('.pb-clash').textContent;
      must(beside ? want.every(x => beside.includes(x)) : same(p.files(), want), 'the files are shown in another order', p.files(), want, p.html());
      // (put back as the version was: no change of the person's)
      if (!(p.PB.edit[p.vid] || {}).files) { must(same(typed.files, p.PB.drawn[p.vid].files), 'let go of', typed.files, p.PB.drawn[p.vid]); delete typed.files; }
    }
    else if (n < .56) {
      const all = p.page.body.querySelectorAll('[data-pb-save], [data-pb-ready], [data-pb-back], [data-pb-mine], [data-pb-theirs], [data-pb-forget], [data-pb-fill], [data-pb-drop], [data-pb-copy]').filter(x => !x.disabled && !('pbDrop' in x.dataset && d.n() < .8));
      if (!all.length) continue;
      // (oftener what is seldom there to be pressed)
      const el = d.of(all.flatMap(x => Array('pbFill' in x.dataset || 'pbForget' in x.dataset ? 5 : 1).fill(x))), what = Object.keys(el.dataset).find(k => k !== 'pbV'); story.push(`presses ${what}`); count(what);
      if (/^pb(Ready|Back|Drop|Fill)$/.test(what) && !p.PB.going[p.vid]) shown = stands();
      const copied = what === 'pbCopy' && ('pbTyped' in el.dataset ? p.PB.edit[p.vid][el.dataset.pbCopy] : p.field(el.dataset.pbCopy).value);
      // (these choose nothing while it is being made final or handed over)
      if (what === 'pbTheirs' && !p.PB.going[p.vid]) for (const f of el.dataset.pbTheirs.split(' ')) delete typed[f];
      if (what === 'pbForget' && !p.PB.going[p.vid]) for (const f of Object.keys(typed)) delete typed[f];
      // (now and then the press leaves the keyboard in the field, as a phone's browser may)
      if (d.n() < .15) { p.page.fire('click', el); await p.settle(); } else await p.press(el);
      if (what === 'pbCopy') must(p.copied[p.copied.length - 1] === copied, 'copied', p.copied, copied);
    } else if (n < .86) {
      if (!p.wire.length) continue;
      const w = d.of(p.wire), lost = d.n() < .08; reach(w);
      if (lost) { story.push('its answer is lost'); count('lost'); if (w.act && w.act.do === 'version_set' && w.came.ok) for (const f of fields(w.act)) kept[f] = w.act[f]; await p.lose(w); }
      else if (d.n() < .8) { story.push(`the page gets the answer to ${w.act ? w.act.do : 'its reading'}`); await land(w); }
    } else if (n < .95) {
      const v = row(p.vid), k = d.n(); if (!v) continue;
      const ask = k < .3 ? { session: ['bot', 'version', { piece: p.piece, to: platform, title: v.title || 'x', text: v.text, ...write('bot', d.of(['title', 'text'])) }] }
        : { act: k < .6 ? { do: 'version_set', id: p.vid, ...write('else', d.of(['title', 'text'])) } : k < .66 ? { do: 'version_set', id: p.vid, files: some().reverse() }
          : k < .72 ? { do: 'piece_set', id: p.piece, files: some() } : k < .78 ? { do: 'piece_set', id: p.piece, link: `https://example.invalid/${word('else')}` }
          : k < .82 ? { do: 'account_set', platform, account: d.of(['', word('@')]) } : k < .86 ? { do: 'fill_set', agent: d.of(['claude', 'codex']), model: d.of(['', 'opus']) }
          : { do: k < .93 ? 'version_ready' : k < .98 ? 'version_back' : 'version_drop', id: p.vid, at: v.at } };
      const r = deck(ask); story.push(`elsewhere: ${JSON.stringify(ask)}: ${JSON.stringify(r.ok ?? r)}`); if (r.ok || r[0] === 0) count('elsewhere');
    } else { story.push('the page reads again'); await reads(); }
    mark(); see();
  }
  // then quiet: everything arrives, nothing is left waiting, and the page shows what the deck has
  story.push('then quiet');
  const all = async () => { while (p.wire.length) { mark(); const w = p.wire[0]; reach(w); await land(w); } };
  const calm = async () => { await p.leave(); await all(); await reads(); await all(); see(); };
  await calm();
  must(same([p.PB.turn, p.PB.going, p.PB.busy, p.PB.kept], [{}, {}, false, {}]), 'something is left waiting', p.PB.turn, p.PB.going, p.PB.busy, p.PB.kept);
  const inField = text => p.page.body.querySelectorAll('[data-pb-ver] [data-pb-f]').some(x => x.value === text);
  for (const [f, x] of Object.entries(typed)) must(f === 'files' ? same(p.files(), named({ files: x })) || x.every(id => p.need('.pb-clash').textContent.includes(named({ files: [id] })[0])) : p.html().includes(x) || inField(x), 'typed, and not to be seen:', f, x, p.html());
  let v = row(p.vid);
  if (v && v.state === 'draft') {
    if (!p.at('[data-pb-ver]')) await p.press(`[data-pb-cell="${p.vid}"]`);
    const { title, text, files: ticked } = stands(), want = { title, text, files: ticked }, is = { ...says(v), ...typed, ...(typed.files ? { files: named(typed) } : {}) };
    for (const f of ['title', 'text', 'files']) must(same(want[f], is[f]) || (!(f in typed) && same(want[f], f === 'files' && kept.files ? named(kept) : kept[f])), `${f} is not drawn as it is`, want[f], v, typed, kept);
    if (p.at('[data-pb-mine]')) await p.press('[data-pb-mine]');
    await p.press('[data-pb-save]'); await calm();
    v = row(p.vid);
    must(same(says(v), want) && same(p.PB.edit, {}), 'could not be saved', want, v, p.PB.edit, p.said);
  }
  gone(p);
  return tally;
}
// (a title typed to and fro between a few words, so that what is typed is at times what it said before, while the one
// between is on its way and another writes the text beside it: what the deck ends with is what was typed last, and what is
// made final is what the field said)
async function toAndFro(seed) {
  const d = dice(seed), save = '[data-pb-save]', title = '[data-pb-ver] [data-pb-f=title]';
  story = [`to and fro, seed ${seed}`];
  const p = await open('hn', { title: 'one', text: 'text' });
  const reads = async () => { p.PB.at = 0; p.g.document.hidden = false; await p.tick(); p.g.document.hidden = true; };
  let want = 'one', shown = '';
  for (let i = 0; i < 36; i++) {
    const n = d.n(), can = sel => p.at(sel) && !p.at(sel).disabled;
    if (n < .27) { if (p.need(title).readOnly) continue; want = d.of(['one', 'two', 'three']); story.push(`types ${want}`); await p.type(title, want); }
    else if (n < .36) { story.push('leaves'); await p.leave(); }
    else if (n < .48) { if (!can(save)) continue; story.push('saves'); await p.press(save); }
    else if (n < .54) { if (!can('[data-pb-ready]')) continue; story.push('makes it final'); shown = p.need(title).value; await p.press('[data-pb-ready]'); }
    else if (n < .58) { if (!can('[data-pb-back]')) continue; story.push('takes it back'); await p.press('[data-pb-back]'); }
    else if (n < .65) { story.push('elsewhere, the text'); done({ do: 'version_set', id: p.vid, text: word('else') }); }
    else if (n < .72) { story.push('the page reads again'); await reads(); }
    else if (p.wire.length) {
      const w = d.of(p.wire), due = !('came' in w) && w.act && w.act.do === 'version_ready'; p.arrive(w); story.push(`the deck gets ${JSON.stringify(w.act || w.get)}`);
      if (due && w.came.ok) must(row(p.vid).title === shown, 'made final is not what the field said', row(p.vid), shown);
      if (d.n() < .75) { story.push('and the page its answer'); await p.land(w); }
    }
    must(p.need(title).value === want, 'the field says another', p.need(title).value, want);
  }
  await p.leave(); await p.through(); await reads(); await p.through();
  if (p.at('[data-pb-back]')) { await p.press('[data-pb-back]'); await p.through(); }
  must(p.need(title).value === want, 'not what was typed last', p.need(title).value, want, row(p.vid));
  await p.press(save); await p.through(); await reads(); await p.through();
  must(row(p.vid).title === want && same([p.PB.edit, p.PB.kept, p.PB.turn], [{}, {}, {}]), 'kept is not what was typed last', row(p.vid), want, p.PB.edit, p.PB.kept, p.said);
  gone(p);
}
// (a piece's form and a new one's: typed into, folded, sent, let go of, while the piece is changed elsewhere and answers are
// lost. What was typed is in its field, or kept, until the person lets go of it; nobody's words are written over before
// they were shown; and only what was typed is sent)
async function formsInAnyOrder(seed) {
  const d = dice(seed), others = new Set();
  story = [`forms, seed ${seed}`];
  const p = await open('hn', { title: 'T' }), head = `[data-pb-open="${p.piece}"]`, piece = () => deck({ piece: p.piece });
  // (of each form: what was typed and is not kept yet, and every field typed into since it was opened)
  const typed = { [p.piece]: {}, '': {} }, ever = { [p.piece]: new Set(), '': new Set() }, form = id => p.at(`[data-pb-form="${id}"]`);
  const let_go = id => { typed[id] = {}; ever[id] = new Set(); };
  const open_form = async id => { await p.press(id ? `[data-pb-editp="${id}"]` : '[data-pb-new]'); if (!id && d.n() < .7) { p.page.choose(p.need('#pbForm [name=matter]'), input.matter); await p.settle(); } };
  const reach = w => {
    if ('came' in w) return;
    const was = piece(), r = p.arrive(w);
    story.push(`the deck gets ${JSON.stringify(w.act || w.get)}: ${w.act ? JSON.stringify([r.ok, r.msg]) : 'read'}`);
    if (!w.act || !r.ok) return;
    const id = w.act.do === 'piece_set' ? p.piece : '';
    if (id) for (const f of fields(w.act)) {
      must(ever[id].has(f), 'sent, and not typed:', f, w.act);
      if (others.has(was[f]) && was[f] !== w.act[f]) must(p.drawn.slice(0, w.seen).some(h => h.includes(was[f])), `${f} written over before it was shown:`, was[f], w.act);
    }
    for (const f of Object.keys(typed[id])) { must(w.act[f] === typed[id][f], 'sent without', f, typed[id][f], w.act); delete typed[id][f]; }
  };
  const land = async w => { const id = w.act && w.came.ok ? (w.act.do === 'piece_set' ? p.piece : '') : null; await p.land(w); if (id !== null) { must(!p.PB.forms[id], 'the form stays', p.html()); let_go(id); } };
  const see = () => { for (const [id, t] of Object.entries(typed)) for (const [f, x] of Object.entries(t)) must((p.PB.forms[id] || {})[f] === x && (!form(id) || form(id).querySelector(`[name=${f}]`).value === x), `typed into ${f} and gone:`, id, x, p.PB.forms, p.html()); };
  await p.press(head);
  for (let i = 0; i < 40; i++) {
    const n = d.n(), forms = [p.piece, ''].filter(id => form(id) && form(id).getAttribute('inert') === null), id = forms.length ? d.of(forms) : null;
    if (n < .24) { if (id === null) continue; const f = d.of(['title', 'say']), x = word('typed'); story.push(`types ${x} into ${f} of ${id || 'a new one'}`); typed[id][f] = x; ever[id].add(f); await p.type(form(id).querySelector(`[name=${f}]`), x); }
    else if (n < .28) { story.push('leaves'); await p.leave(); }
    else if (n < .33) { story.push('folds, or unfolds'); await p.press(head); }
    else if (n < .42) { const can = [p.piece, ''].filter(id => { const b = p.at(id ? `[data-pb-editp="${id}"]` : '[data-pb-new]'); return b && !b.disabled; }); if (!can.length) continue; const one = d.of(can); story.push(`opens the form of ${one || 'a new one'}`); await open_form(one); }
    else if (n < .52) { if (id === null) continue; story.push(`sends ${id || 'the new one'}`); if (d.n() < .5) await p.press(form(id).querySelector('[type=submit]')); else { const f = form(id).querySelector('[name=title]'); f.focus(); p.page.enter(f); await p.settle(); } if (!p.PB.forms[id]) let_go(id); }
    else if (n < .55) { if (id === null) continue; story.push(`lets go of ${id || 'the new one'}`); await p.press(form(id).querySelector('[data-pb-cancel]')); let_go(id); }
    else if (n < .8) { if (!p.wire.length) continue; const w = d.of(p.wire); reach(w); const k = d.n(); if (k < .1) { story.push('its answer is lost'); await p.lose(w); } else if (k < .8) { story.push('the page gets its answer'); await land(w); } }
    else if (n < .92) { const f = d.of(['title', 'say']), x = word('else'); others.add(x); story.push(`elsewhere, ${f}: ${x}`); done({ do: 'piece_set', id: p.piece, [f]: x }); }
    else { story.push('the page reads again'); await p.reads(); }
    see();
  }
  story.push('then quiet');
  const all = async () => { while (p.wire.length) { const w = p.wire[0]; reach(w); await land(w); } };
  // (a form that was refused has the keyboard again, and nothing is drawn over a field that is typed into)
  await p.leave(); await all(); await p.leave(); await p.reads(); await all(); see();
  if (!Object.keys(typed[p.piece]).length) return;
  if (!form(p.piece)) await p.press(head);
  // (what is kept is what its fields say. They may say more than was typed and not kept: what was kept once, its answer
  // lost, and changed by another since, is still there, with the other's under it)
  const says = f => form(p.piece).querySelector(`[name=${f}]`).value, want = { title: says('title'), say: says('say') };
  await p.press(form(p.piece).querySelector('[type=submit]')); await all();
  must(same([piece().title, piece().say], [want.title, want.say]) && !form(p.piece), 'could not be saved', piece(), want, p.html());
}
// (the same for an account and for which agent fills: what the deck ends with is what was typed last)
async function settingsInAnyOrder(seed) {
  const d = dice(seed);
  story = [`settings, seed ${seed}`];
  const p = new Sat('#/publish/platforms'); await p.through();
  const want = { account: deck({ account: 'x' }), ...deck({ fill: 1 }) }, acct = '[data-pb-acctform=x] [name=account]', form = '#pbFillForm ';
  for (let i = 0; i < 30; i++) {
    const n = d.n();
    if (n < .2) { want.account = d.of(['', '@one', '@two', word('@')]); story.push(`account ${want.account}`); await p.type(acct, want.account); }
    else if (n < .28 && p.page.active.name) { story.push('enter'); p.page.enter(p.page.active); await p.settle(); }
    else if (n < .36) { story.push('leaves'); await p.leave(); }
    else if (n < .48) { want.agent = d.of(['claude', 'codex']); if (p.need(form + '[name=agent]').value === want.agent) continue; story.push(`agent ${want.agent}`); p.page.choose(p.need(form + '[name=agent]'), want.agent); await p.settle(); }
    else if (n < .58 && !p.need(form + '[name=model]').hidden) { want.model = d.of(['opus', 'sonnet', 'haiku']); story.push(`model ${want.model}`); await p.type(form + '[name=model]', want.model); }
    else if (n < .62) { story.push('goes to and fro'); await p.go('#/publish'); await p.go('#/publish/platforms'); }
    else if (p.wire.length) { const w = d.of(p.wire); p.arrive(w); story.push(`the deck gets ${JSON.stringify(w.act || w.get)}`); if (d.n() < .75) { story.push('and the page its answer'); await p.land(w); } }
  }
  await p.leave(); await p.through(); await p.go('#/publish/platforms'); await p.through();
  const has = { account: deck({ account: 'x' }), ...deck({ fill: 1 }) };
  must(has.account === want.account && has.agent === want.agent && (has.model || '') === (want.model || ''), 'kept is not what was typed last', has, want, p.sent);
  must(p.need(acct).value === has.account && p.need(form + '[name=agent]').value === has.agent && p.need(form + '[name=model]').value === (has.model || ''), 'drawn is not what is kept', has, p.html());
}

(async () => {
  const went = [];
  // (a deck of its own for each: one that goes wrong goes wrong alone too, by its name or its seed)
  for (const [name, run] of Object.entries(CASES)) { deck({ fresh: 1 }); story = [name]; await run(); went.push(name); }
  const tally = {};
  for (let i = 0; i < input.runs; i++) {
    deck({ fresh: 1 });
    for (const [k, n] of Object.entries(await anyOrder(input.seed + i))) tally[k] = (tally[k] || 0) + n;
    await toAndFro(input.seed + i);
    await formsInAnyOrder(input.seed + i);
    await settingsInAnyOrder(input.seed + i);
  }
  tell({ done: went, tally });
})().catch(e => { process.stderr.write((e && e.stack) || String(e)); process.exit(1); });
