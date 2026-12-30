// For a test in node with the deck of a Rust test behind it (crates/publish/tests/live.rs, crates/todo/tests/live.rs):
// what the page asks of the deck is told as a line, and the next line is what the deck's own code answered. `input` is
// the first line given.
'use strict';

const fs = require('fs');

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
exports.tell = x => fs.writeSync(1, JSON.stringify(x) + '\n');
exports.deck = ask => { exports.tell(ask); return JSON.parse(readLine()); };
exports.input = JSON.parse(readLine());
