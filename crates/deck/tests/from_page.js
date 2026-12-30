// What the tests that draw with the page's own functions share: a function or a statement taken out of a script of the
// page by its first words, as the browser has it after that script ran, and a world to run them in where a name they
// use that is not given is an error, so that nothing is drawn by a stand-in without the test saying so.
'use strict';

const at = (src, begins) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  if (ls.findIndex((l, k) => k > i && l.startsWith(begins)) >= 0) throw new Error('found twice in the page: ' + begins);
  return [ls, i];
};
exports.line = (src, begins) => { const [ls, i] = at(src, begins); return ls[i]; };
// (a function of several lines: from its first line to the first line that is a closing brace alone)
exports.block = (src, begins) => {
  const [ls, i] = at(src, begins), j = ls.findIndex((l, k) => k > i && /^};?$/.test(l));
  return ls.slice(i, j + 1).join('\n');
};
// (a statement of several lines: from its first line to the first that ends it)
exports.stmt = (src, begins) => {
  const [ls, i] = at(src, begins), j = ls.findIndex((l, k) => k >= i && /;(\s*\/\/.*)?$/.test(l));
  return ls.slice(i, j + 1).join('\n');
};
exports.worldOf = given => new Proxy(given, {
  // (a name given here is the test's; any other that is not the runtime's own is the page's, and must be given)
  has: (t, k) => typeof k === 'string' && (k in t || !(k in globalThis)),
  get: (t, k) => {
    if (k === Symbol.unscopables) return undefined;
    if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
    return t[k];
  },
  set: (t, k, v) => { t[k] = v; return true; },
});
