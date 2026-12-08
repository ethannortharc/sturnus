#!/usr/bin/python3
"""Writes, from Python 3.9 (the one at /usr/bin/python3 on the person's machine, the measure for base::py), the
generated parts of base::py: printable.rs (the characters repr() escapes), titles.rs (what str.title() makes of a
word's first letter), idna_tables.rs (nameprep's tables, for the idna codec) and cases.rs (tables of cases with Python's
own answers, which the tests hold base::py to: where the ports had written a rule two ways, these say which is
Python's).

    /usr/bin/python3 crates/base/src/py/tables.py
"""
import calendar
import email.utils
import io
import ipaddress
import json
import mimetypes
import os
import posixpath
import stringprep
import subprocess
import sys
import unicodedata
import urllib.parse

assert sys.version_info[:2] == (3, 9), sys.version
HERE = os.path.dirname(os.path.abspath(__file__))


def rs(s):
    """A Rust string literal of S: ASCII that prints as it is, every other character as an escape."""
    out = []
    for c in s:
        if c == '\\':
            out.append('\\\\')
        elif c == '"':
            out.append('\\"')
        elif ' ' <= c <= '~':
            out.append(c)
        else:
            out.append('\\u{%x}' % ord(c))
    return '"' + ''.join(out) + '"'


def printable():
    ranges, start = [], None
    for c in range(0x110000):
        np = not chr(c).isprintable()
        if np and start is None:
            start = c
        if not np and start is not None:
            ranges.append((start, c - 1))
            start = None
    if start is not None:
        ranges.append((start, 0x10FFFF))
    flat = ', '.join(f'0x{a:X}, 0x{b:X}' for a, b in ranges)
    with open(os.path.join(HERE, 'printable.rs'), 'w', encoding='ascii') as f:
        f.write('//! The characters `repr()` writes as an escape (those `str.isprintable()` refuses: controls, format '
                'characters,\n//! separators other than the space, private use, surrogates and code points with no '
                'character), written out from\n'
                f'//! Python 3.9 (Unicode {unicodedata.unidata_version}) by `tables.py`, as the first and last of '
                'each run, in order.\n\n')
        f.write(f'pub(super) const NOT_PRINTABLE: [u32; {2 * len(ranges)}] = [{flat}];\n')


def titles():
    """str.title() and str.capitalize(): what each character becomes when a word begins with it (its full titlecase:
    'ß' 'Ss', 'ǆ' 'ǅ', a Georgian letter itself), and which characters are cased (a letter after one is lowercased)."""
    def rc(c):  # (a Rust char literal; the table's characters are letters, none of them a quote or a backslash)
        return "'" + rs(c)[1:-1] + "'"
    rows = [f'    ({rc(chr(c))}, {rs(chr(c).title())}),' for c in range(0x110000) if chr(c).title() != chr(c)]
    ranges, start = [], None
    for c in range(0x110000):
        x = chr(c)
        cased = x.islower() or x.isupper() or x.istitle()
        if cased and start is None:
            start = c
        if not cased and start is not None:
            ranges.append((start, c - 1))
            start = None
    if start is not None:
        ranges.append((start, 0x10FFFF))
    flat = ', '.join(f'0x{a:X}, 0x{b:X}' for a, b in ranges)
    with open(os.path.join(HERE, 'titles.rs'), 'w', encoding='ascii') as f:
        f.write('//! What `str.title()` and `str.capitalize()` make of the first letter of a word, and which characters are '
                'cased (the\n//! letters after one are lowercased), written out from Python 3.9 (Unicode '
                f'{unicodedata.unidata_version}) by `tables.py`.\n\n')
        f.write('/// Every character whose full titlecase is not itself, in order, with that titlecase.\n')
        f.write('pub(super) const TITLE_FULL: &[(char, &str)] = &[\n' + '\n'.join(rows) + '\n];\n\n')
        f.write('/// The cased characters (`c.islower() or c.isupper() or c.istitle()`), as the first and last of each run.\n')
        f.write(f'pub(super) const CASED: [u32; {2 * len(ranges)}] = [{flat}];\n')


# ---------- the cases ----------

REPR = ['', 'a', "it's", 'say "x"', 'both \' and "', 'back\\slash', 'tab\tnl\ncr\r', '\x00\x01\x1b\x1f', '\x7f',
        '\x80\x9f\xa0\xa1\xad\xff', 'é ñ 中文 Ελληνικά', '  　​‎﻿', '͸֐',
        '\U000f0000', '\U0001f600\U0001f9d1‍\U0001f4bb', '\U0010ffff\U000e0001\U000e0020',
        '؀؜۝܏᠎', '￹￾￿', '\U0001d173\U000110bd', 'ǅ ß ﬁ', '²①']

VALUES = ['null', 'true', 'false', '0', '0.0', '-0.0', '1', '-7', '1.0', '2.5', '1e16', '1e-05', '123456789012345678',
          '18446744073709551615', '""', '"x"', '"it\'s"', '[]', '{}', '[0]', '["a", 1, 2.0, null, true]',
          '{"k": "it\'s", "n": [1, {"b": null}]}', '{"\\u4e2d": "\\u00e9\\n"}', '["\\u2028", "\\u00a0"]']

EQ = [('1', '1.0'), ('1', 'true'), ('0', 'false'), ('"1"', '1'), ('[1, 2]', '[1.0, 2]'), ('{"a": 1, "b": 2}',
      '{"b": 2.0, "a": true}'), ('{"a": 1}', '{"a": 1, "b": 2}'), ('null', 'false'), ('[]', '{}'),
      ('18446744073709551615', '18446744073709551614'), ('18446744073709551615', '18446744073709551615'),
      ('9223372036854775807', '9223372036854775806'), ('-1', '18446744073709551615'), ('2.5', '2.5'),
      ('9007199254740993', '9007199254740993')]

INTS = ['0', '12', ' 12 ', '+12', '-12', '-0', '1_000', '1__0', '_1', '1_', '', ' ', '+', '-', '1.0', '1e3', 'x',
        '0x1f', '٢٠٢٦', '１_0', '𝟗', '꣐', '߀', '\U00011f50', '\U00016ac0', '\U0001e4f0', '²', '①', '　 7 　',
        '\x1c9\x1f', '9223372036854775807', '9223372036854775808', '-9223372036854775808', '-9223372036854775809',
        '99999999999999999999999', '00012', '1 2']

LOADS = ['null', ' true ', '[1, 2.5, -0, -0.0, 1e2, 1E-2, 12345678901234567890, 123456789012345678901234567890]',
         '{"a": 1, "b": [true, false, null], "a": 2}', '"\\u00e9\\ud83d\\ude00\\n\\t\\"\\\\\\/\\b\\f\\r"',
         '"é😀"', '"\\ud800"', '"x\\udc00y"', '"\\ud800\\u0041"', '"\\ud83d\\ud83d\\ude00"', '[NaN, Infinity, -Infinity]',
         '1e400', '[-1e400]', '', ' ', '[', '[1,]', '[1 2]', '{"a" 1}', '{"a": 1,}', '{1: 2}', '{"a":}', '"abc',
         '"ab\\', '"\\x"', '"\\u12"', '"\\u12x4"', '"\\u1234', '"\\ud800\\u12"', '"\\ud800\\u12zz"', '"a\x01"',
         '"a\nb"', '1e', '1.', '.5', '01', '-', '--1', '+1', 'nul', 'tru', '[1]]', '{} {}', '"﻿"', '﻿{}',
         '{\n "a":\n x}', '"é" x', '["é", ', '[\n\n  "é",\n  é]', '{"é": 1, "é": [}', '\t\n\r [] \t\n\r']

CLIP = [('abc', 0), ('abc', 1), ('abc', 2), ('abc', 3), ('', 0), ('  a \x1c b　c ', 10), ('一二三四五', 4),
        ('a\x1cb\x1f\x85c\xa0d', 9), ('x', 0), ('one two  three', 9)]

FORMAT = [('{{"a": {x}}} {y}', 'x', '1', 'y', '{b}'), ('{x}{x} {{x}}', 'x', 'é', 'y', ''),
          ('}}{{', 'x', '', 'y', ''), ('no fields', 'x', '1', 'y', '2'), ('{y}: {x}.', 'x', 'a b', 'y', 'n')]

RELPATH = [('/a/b/c', '/a'), ('/a', '/a'), ('/a', '/a/b/c'), ('/a/b', '/a/c/d'), ('/', '/x'), ('/x/y', '/'),
           ('/h/a/.b/c', '/h'), ('/a//b/./c/', '/a/b'), ('/a/b/../c', '/a')]

FLOATS = [0.0, -0.0, 1.0, 0.1, 0.5, 2.5, -2.25, 100.0, 1e15, 1e16, 1e17, 1234567890123456.0, 12345678901234567.0,
          0.0001, 0.00001, 1.5e-7, 5e-324, 1.7976931348623157e308, 2.2250738585072014e-308, 1764806400.123,
          1764812345.1234567, 1 / 3, 2 / 3, 1e22, 1e-22, 123.456, -1e-5, 9007199254740993.0]

LINES = ['', '\n', 'x', 'a\nb', 'a\r\nb\rc\n\nd\x0be\x0cf', 'a\x1cb\x1dc\x1ed\x1fe', 'a\x85b c d', 'a\r',
         '\r\n\r\n', ' a \t b　c\xa0d​e ']

URLS = ['http://127.0.0.1:8790/x?y=1', 'HTTP://User:Pw@[::1]:8080/a/b;p?q=1#f', 'http://[::1', 'http://::1]/', 'http://h:x/',
        'http://h:70000/', 'http://h:-0/', 'http://h:-1/', 'http://h:\u0663/', 'http://h: 5/', 'http://h:1_0/', 'http://h:/',
        'javascript:alert(1)', '//x/y', 'x', '', 'http://a\tb\nc/\r', 'http:/x', 'http://\u2100/', 'http://ex\u2100ample.com/',
        'http://EXAMPLE.Com./', 'https://[FE80::1%25eTh0]:1/', 'http://u@h', 'http://:@h:', 'http://@/', 'a:b', '1a:b',
        'a1+.-:b', 'http://x?y#z?w', 'mailto:x@y', 'http://\u4e2d\u6587.example/\u8def?\u67e5=1#\u7247', 'http://x:80:90/',
        'http://[::1]x:5/', 'http://a@b@c:7/', 'HtTpS://H/', 'http://h:99999999999999999999/', 'http://h:+80/',
        ' http://x/', 'http:x', 'http://x#a#b', 'http://[v1.x]/', 'http://h:\u0661\u0662/', 'http://\u00c9.example/']

URLJOINS = [('http://a/b/c/d;p?q', 'g'), ('http://a/b/c/d;p?q', '../../g'), ('http://a/b/c/d;p?q', '../../../../g'),
            ('http://a/b/c/d;p?q', '/./g'), ('http://a/b/c/d;p?q', '?y'), ('http://a/b/c/d;p?q', '#s'),
            ('http://a/b/c/d;p?q', ';x'), ('http://a/b/c/d;p?q', '.'), ('http://a/b/c/d;p?q', '..'),
            ('http://a/b/c/d;p?q', 'g/./h'), ('http://a/b/c/d;p?q', '//g'), ('http://a/b/c/d;p?q', 'https://x/y'),
            ('http://a/b/c/d;p?q', 'ftp://x/y'), ('http://127.0.0.1:9/away', '/next?a=1'),
            ('http://127.0.0.1:9/a', 'ftp://x.example/file'), ('http://127.0.0.1:9/a', 'http:g'),
            ('http://127.0.0.1:9/a/b', ''), ('', 'x'), ('http://a/b', '//[::1'), ('http://a/b//c', 'd'),
            ('http://a', 'b'), ('http://a/b/', '../../..'), ('http://a/', 'http://b'), ('http://a/b?q', 'g?y/./x')]

QUOTES = [('/\u5e94\u7528/\u9875', "/%:@!$&'()*+,;=~-._"), ('q=\u4e2d\u6587&x=1%20y', "/%:@!$&'()*+,;=~-._?"),
          ('a b', '/'), ('', '/'), ('~_.-', ''), ('\x00\x7f\x80\xff', '/'), ('#[]', '#'), ('\U0001f600', '')]

IPS = ['127.0.0.1', '127.255.255.254', '127.000.0.1', '127.1', '2130706433', '0x7f.1', '1.2.3.4.', ' 1.2.3.4', '1.2.3.256',
       '::1', '::', '::ffff:127.0.0.1', '::ffff:8.8.8.8', '::ffff:7f00:1', 'fe80::1', 'fe80::1%en0', 'fe80::1%', 'fe80::1%a%b',
       'febf::1', 'fec0::1', '169.254.7.7', '10.0.0.5', '100.64.3.2', 'fd00::7', 'fd7a:115c:a1e0::1', '1::2::3', ':1::2',
       '1::2:', '1:2:3:4:5:6:7:8', '1:2:3:4:5:6:7:8:9', '1:2:3:4:5:6:7::', '::1:2:3:4:5:6:7', '1:2:3:4:5:6::7:8',
       '12345::1', 'g::1', '::1.2.3.4', '::1.2.3', '1:2:3:4:5:6:1.2.3.4', '1:2:3:4:5:6:7:1.2.3.4', '\u0661.2.3.4', '',
       '1.2.3.4/32', 'localhost', '[::1]', '0.0.0.0', '::ffff:0.0.0.0', '192.168.1.5', '172.31.255.255', '172.32.0.0']
NETS = ['10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16', 'fc00::/7', '100.64.0.0/10', 'fd7a:115c:a1e0::/48']

IDNAS = ['', 'example.com', 'a..b', 'a.', '.a', 'x' * 63 + '.y', 'x' * 64 + '.y', 'y.' + 'x' * 64, 'b\u00fccher.example',
         '\u4e2d\u6587.\u4f8b\u5b50', 'B\u00dcCHER.EXAMPLE', 'stra\u00dfe.de', 'xn--abc.\u00e9', 'a\u3002b\uff0e\u00e9\uff61',
         '\u00e9.', '\u00e9..x', 'caf\u00e9\u00ad', '\u0627\u0644\u0639\u0631\u0628\u064a\u0629', '\u05d0a', 'a\u05d0',
         '\u0627\u0661', '\u2163', '\uff21\uff22', 'ex\u2100ample', '\u00e9' * 60, 'a\u3000b', '\U000e0001x\u00e9',
         '\u0440\u043e\u0441\u0441\u0438\u044f.\u0440\u0444', '\ud55c\uad6d', 'fa\u00dfa\u0308']


TITLES = ['', 'pro', 'PRO', 'plus team', 'team2x', "they're", 'hello_world', '1st 2nd', '\xc9COLE \xe9l\xe8ve',
          '\u4e2d\u6587 abc', '\u03a3\u0391\u03a3 \u03a3\u0391\u03a3', 'a\u03a3 b', '\u0391\u03a3.',
          '\u01c6a \u01c5B \u01c4', '\xdf stra\xdfe', '\ufb01x \ufb02', '\u10d0 \u10d1', '\u0130stanbul', '\u0149',
          '\u1fb3 \u1fbc', '\u01f0', 'x\u0345y', 'mIxEd CaSe', '\u24d0\u24d1 \u24d2', '\u01f2z']

FLOATS_OF = ['null', 'true', 'false', '0', '7', '-2.5', '1e16', '"1.5"', '" 2 "', '"x"', '""', '"1_0"', '"nan"',
             '"-inf"', '"Infinity"', '[1]', '{}', '[]']

SPLITEXT = ['', 'a', 'a.b', 'a.b.c', '.a', '..a', '...', 'a.', '/x.y/z', '/x/.y', '/x/..y.z', 'a/b.c/', 'dir.d/file',
            '/p/index.HTML', 'x.tar.gz', '\u4e00.\u4e8c']
UNQUOTES = ['', 'a', '/a%20b', '%', '%2', '%zz', '%41%42', '/%E4%B8%AD%E6%96%87', '/%E4%B8', '/%ff', '/%ED%A0%80',
            '/x%ED%A0%80y%e4%b8%ad', '\u4e2d%41', '%e4\u4e2d%b8%ad', '/%2e%2e/secret', '/a%2Fb', '%%41']
MIMES = ['/x/index.html', '/x/a.HTML', '/x/a.htm', '/x/app.js', '/x/app.mjs', '/x/a.css', '/x/a.json', '/x/a.png',
         '/x/a.JPG', '/x/a.svg', '/x/a.svgz', '/x/a.wasm', '/x/a.woff2', '/x/a.ico', '/x/a.txt', '/x/a.map', '/x/a.tar.gz',
         '/x/a.tgz', '/x/a.gz', '/x/a.html.br', '/x/a', '/x/.html', '/x/a.made-up', '/x/a.xml', '/x/a.webmanifest']
# (a mime.types file of the test's own: its types laid over Python's)
MIME_SAMPLE = 'text/javascript js mjs\n# a comment line\nfont/woff2  woff2 # what follows is no type\r\nimage/x-icon ico\rapplication/x-made made-up\n\n'
DATES = ['', '  ', 'Thu, 04 Dec 2026 10:00:00 GMT', 'Thu, 04 Dec 2026 10:00:00 +0000', 'Thu, 04 Dec 2026 10:00:00 -0000',
         'Thu, 04 Dec 2026 10:00:00 +0100', 'Thu, 04 Dec 2026 10:00:00 EST', 'Thursday, 04-Dec-26 10:00:00 GMT',
         'Thu Dec  4 10:00:00 2026', '04 Dec 2026 10:00', 'Thu,04 Dec 2026 10:00:00 GMT', 'Dec 04 2026 10:00:00',
         '04 Dec 26 10.00.00 GMT', '04 Dec 26 10.00 GMT', '04 Dec 2026 1.2.3.4 GMT', 'x Dec 2026 1.2.3.4 GMT',
         '31 Feb 2026 10:00:00 GMT', '04 Dec 2026 24:00:00 GMT', '04 Dec 2026 10:00:60 GMT', '04 Dec 10000 10:00:00 GMT',
         '04 Foo 2026 10:00:00 GMT', 'Thu, 04 Dec 2026', '04 Dec 2026 10:00:00 +2400', '04 Dec 2026 10:00:00 +2359',
         '04 Dec 69 10:00:00 GMT', '04 Dec 68 10:00:00 GMT', '04 December 2026 10:00:00 Z', '04 Dec 2026 10:00:00,',
         '04, Dec 2026 10:00:00 UT', '04 Dec 2026 10:00:00 +01:00', '04 Dec 2026 10:00:00 junk', '04 Dec 2026 ,10:00:00 GMT']


def cases():
    out = ['//! Cases with Python 3.9\'s own answers, written out by `tables.py` (`/usr/bin/python3 '
           'crates/base/src/py/tables.py`):', '//! the tests below hold base::py to them.', '',
           '#![allow(clippy::type_complexity)] // (rows of a table, each as it is read)', '',
           'use serde_json::Value;', '', 'use super::*;', '']

    def table(name, typ, rows):
        out.append(f'const {name}: &[{typ}] = &[')
        out.extend(f'    {r},' for r in rows)
        out.append('];')
        out.append('')

    table('REPR', '(&str, &str)', [f'({rs(s)}, {rs(repr(s))})' for s in REPR])

    def text_of(j):
        v = json.loads(j)
        return str(v or '')
    table('TEXT', '(&str, &str, &str)', [f'({rs(j)}, {rs(str(json.loads(j)))}, {rs(text_of(j))})' for j in VALUES])
    table('EQ', '(&str, &str, bool)', [f'({rs(a)}, {rs(b)}, {str(json.loads(a) == json.loads(b)).lower()})'
                                       for a, b in EQ])

    def int_case(s):
        try:
            n = int(s)
        except ValueError as e:
            return f'({rs(s)}, Err({rs(str(e))}))'
        n = max(min(n, 2 ** 63 - 1), -2 ** 63)  # (held at i64's ends: Python's has none)
        return f'({rs(s)}, Ok({n}))'
    table('INTS', '(&str, Result<i64, &str>)', [int_case(s) for s in INTS])

    def near(v, lone):
        """A value read by Python as JSON here can hold it: NaN and the infinities None, an int past 64 bits its
        float, a surrogate that stands alone as LONE has it."""
        if isinstance(v, float) and (v != v or v in (float('inf'), float('-inf'))):
            return None
        if isinstance(v, int) and not isinstance(v, bool) and not -2 ** 63 <= v < 2 ** 64:
            return float(v)
        if isinstance(v, str):
            return ''.join(('�' if lone == 'replace' else '') if 0xd800 <= ord(c) <= 0xdfff else c for c in v)
        if isinstance(v, list):
            return [near(x, lone) for x in v]
        if isinstance(v, dict):
            return {near(k, lone): near(x, lone) for k, x in v.items()}
        return v

    def read(f):
        try:
            v = f()
        except json.JSONDecodeError as e:
            return f'Err({rs(str(e))})', 'Err("")'
        return f'Ok({rs(json.dumps(near(v, "replace")))})', f'Ok({rs(json.dumps(near(v, "drop")))})'

    def loads_case(s):
        (replace, drop), (as_bytes, _) = read(lambda: json.loads(s)), read(lambda: json.loads(s.encode()))
        return f'({rs(s)}, {replace}, {drop}, {as_bytes})'
    table('LOADS', '(&str, Result<&str, &str>, Result<&str, &str>, Result<&str, &str>)',
          [loads_case(s) for s in LOADS])

    def clip(s, n):
        s = ' '.join(str(s or '').split())
        return s if len(s) <= n else s[:n - 1] + '…'
    table('CLIP', '(&str, usize, &str)', [f'({rs(s)}, {n}, {rs(clip(s, n))})' for s, n in CLIP])
    table('FORMAT', '(&str, [(&str, &str); 2], &str)',
          [f'({rs(t)}, [({rs(k1)}, {rs(v1)}), ({rs(k2)}, {rs(v2)})], {rs(t.format(**{k1: v1, k2: v2}))})'
           for t, k1, v1, k2, v2 in FORMAT])
    table('RELPATH', '(&str, &str, &str)', [f'({rs(p)}, {rs(s)}, {rs(posixpath.relpath(p, s))})' for p, s in RELPATH])
    table('FLOATS', '(f64, &str)', [f'({f!r}, {rs(repr(f))})' for f in FLOATS])
    table('LINES', '(&str, &[&str], &[&str], &str)',
          [f'({rs(s)}, &[{", ".join(rs(x) for x in s.splitlines())}], &[{", ".join(rs(x) for x in s.split())}], '
           f'{rs(s.strip())})' for s in LINES])
    table('TITLES', '(&str, &str, &str)', [f'({rs(s)}, {rs(s.title())}, {rs(s.capitalize())})' for s in TITLES])

    def float_case(j):
        try:
            f = float(json.loads(j))
        except (TypeError, ValueError) as e:
            return f'({rs(j)}, Err({rs(type(e).__name__ + ": " + str(e))}))'
        return f'({rs(j)}, Ok({rs(repr(f))}))'
    table('FLOATS_OF', '(&str, Result<&str, &str>)', [float_case(j) for j in FLOATS_OF])
    table('SPLITEXT', '(&str, &str, &str)', [f'({rs(p)}, {rs(posixpath.splitext(p)[0])}, {rs(posixpath.splitext(p)[1])})'
                                              for p in SPLITEXT])

    def unquote_case(s):
        try:
            t = urllib.parse.unquote(s, errors='surrogatepass')
            passed = 'Err("lone")' if any(0xd800 <= ord(c) <= 0xdfff for c in t) else f'Ok({rs(t)})'
        except UnicodeDecodeError:
            passed = 'Err("raises")'
        return f'({rs(s)}, {rs(urllib.parse.unquote(s))}, {passed})'
    table('UNQUOTES', '(&str, &str, Result<&str, &str>)', [unquote_case(s) for s in UNQUOTES])
    db = mimetypes.MimeTypes(filenames=())
    plain = [db.guess_type(p)[0] for p in MIMES]
    db.readfp(io.StringIO(MIME_SAMPLE, newline=None))
    opt = lambda v: f'Some({rs(v)})' if v is not None else 'None'
    table('MIMES', '(&str, Option<&str>, Option<&str>)', [f'({rs(p)}, {opt(a)}, {opt(db.guess_type(p)[0])})'
                                                         for p, a in zip(MIMES, plain)])
    out.append(f'const MIME_SAMPLE: &str = {rs(MIME_SAMPLE)};')
    out.append('')

    def date_case(s):
        try:
            d = email.utils.parsedate_to_datetime(s)
        except (TypeError, IndexError, OverflowError, ValueError, UnboundLocalError):
            # (UnboundLocalError: 3.9.6's own fault in `_parsedate_tz`, for a time cut by dots into four; a later
            # Python takes it for no date, and so does base::py)
            return f'({rs(s)}, Err(DateFault::Ill))'
        off = d.utcoffset()
        at = calendar.timegm(d.timetuple())  # (the date and time as written, read as UTC)
        return f'({rs(s)}, Ok(({at}, {"None" if off is None else "Some(" + str(int(off.total_seconds())) + ")"})))'
    table('DATES', '(&str, Result<(i64, Option<i64>), DateFault>)', [date_case(s) for s in DATES])
    out.append('''#[test]
fn title_and_capitalize_are_python_s() {
    for (s, title_, capitalize_) in TITLES {
        assert_eq!((title(s), capitalize(s)), (title_.to_string(), capitalize_.to_string()), "{s:?}");
    }
}

#[test]
fn float_of_a_value_is_python_s() {
    for (j, want) in FLOATS_OF {
        let v: Value = serde_json::from_str(j).unwrap();
        let got = float(&v).map(float_repr).map_err(|e| {
            let kind = e.downcast_ref::<Raised>().map_or("?", |r| r.kind.as_str()).to_string();
            format!("{kind}: {e}")
        });
        assert_eq!(got, want.map(str::to_string).map_err(str::to_string), "{j}");
    }
}

''')

    def split_case(u):
        try:
            r = urllib.parse.urlsplit(u)
        except ValueError as e:
            return f'({rs(u)}, Err({rs(str(e))}))'
        opt = lambda x: 'None' if x is None else f'Some({rs(x)})'
        try:
            port = f'Ok({"None" if r.port is None else f"Some({r.port})"})'
        except ValueError as e:
            port = f'Err({rs(str(e))})'
        return (f'({rs(u)}, Ok(([{", ".join(rs(x) for x in r)}], {opt(r.username)}, {opt(r.password)}, '
                f'{opt(r.hostname)}, {port})))')
    table('URLS', '(&str, Result<([&str; 5], Option<&str>, Option<&str>, Option<&str>, Result<Option<u16>, &str>), &str>)',
          [split_case(u) for u in URLS])

    def join_case(b, u):
        try:
            return f'({rs(b)}, {rs(u)}, Ok({rs(urllib.parse.urljoin(b, u))}))'
        except ValueError as e:
            return f'({rs(b)}, {rs(u)}, Err({rs(str(e))}))'
    table('URLJOINS', '(&str, &str, Result<&str, &str>)', [join_case(b, u) for b, u in URLJOINS])
    table('QUOTES', '(&str, &str, &str)', [f'({rs(q)}, {rs(safe)}, {rs(urllib.parse.quote(q, safe=safe))})'
                                           for q, safe in QUOTES])

    def ip_case(a):
        try:
            ip = ipaddress.ip_address(a)
        except ValueError:
            return f'({rs(a)}, None)'
        m = ip.ipv4_mapped if ip.version == 6 else None
        within = [ip in ipaddress.ip_network(n) for n in NETS]
        return (f'({rs(a)}, Some(({ip.version}, {int(ip)}, {str(ip.is_loopback).lower()}, '
                f'{str(ip.is_link_local).lower()}, {"None" if m is None else f"Some({int(m)})"}, '
                f'[{", ".join(str(w).lower() for w in within)}])))')
    table('IPS', f'(&str, Option<(u8, u128, bool, bool, Option<u128>, [bool; {len(NETS)}])>)', [ip_case(a) for a in IPS])
    table('NETS', '&str', [rs(n) for n in NETS])

    def idna_case(n):
        try:
            return f'({rs(n)}, Ok({rs(n.encode("idna").decode())}))'
        except UnicodeError as e:
            return f'({rs(n)}, Err({rs(str(e))}))'
    table('IDNAS', '(&str, Result<&str, &str>)', [idna_case(n) for n in IDNAS])
    out.append('''#[test]
fn a_string_s_repr_is_python_s_on_every_kind_of_character() {
    for (s, want) in REPR {
        assert_eq!(repr_str(s), *want, "{s:?}");
    }
}

#[test]
fn str_and_str_or_nothing_of_a_value_are_python_s() {
    for (j, s, t) in TEXT {
        let v: Value = serde_json::from_str(j).unwrap();
        assert_eq!((py_str(&v), text(&v)), (s.to_string(), t.to_string()), "{j}");
    }
}

#[test]
fn two_values_are_equal_where_python_says_so() {
    for (a, b, want) in EQ {
        let (a, b): (Value, Value) = (serde_json::from_str(a).unwrap(), serde_json::from_str(b).unwrap());
        assert_eq!(eq(&a, &b), *want, "{a} == {b}");
        assert_eq!(eq(&b, &a), *want, "{b} == {a}");
    }
}

#[test]
fn int_of_a_word_is_python_s() {
    for (s, want) in INTS {
        let got = int_str(s).map_err(|e| e.to_string());
        assert_eq!(got, want.map_err(str::to_string), "{s:?}");
        assert_eq!(py_int(s), want.ok(), "{s:?}");
    }
}

#[test]
fn json_is_read_as_python_reads_it_and_refused_in_its_words() {
    for (s, replace, drop, as_bytes) in LOADS {
        let got = loads(s).map(|v| dumps(&v, true)).map_err(|e| e.to_string());
        assert_eq!(got, replace.map(str::to_string).map_err(str::to_string), "{s:?}");
        if let Ok(drop) = drop {
            assert_eq!(dumps(&loads_as(s, Lone::Drop).unwrap(), true), *drop, "{s:?}");
        }
        let got = loads_bytes(s.as_bytes()).map(|v| dumps(&v, true)).map_err(|e| e.to_string());
        assert_eq!(got, as_bytes.map(str::to_string).map_err(str::to_string), "{s:?} (bytes)");
    }
}

#[test]
fn clip_cuts_as_the_python_s_clip_cuts() {
    for (s, n, want) in CLIP {
        assert_eq!(crate::clip(s, *n), *want, "{s:?} {n}");
    }
}

#[test]
fn a_template_is_filled_as_str_format_fills_it_by_python() {
    for (t, args, want) in FORMAT {
        assert_eq!(format(t, args), *want, "{t:?}");
    }
}

#[test]
fn a_path_relative_to_another_is_python_s() {
    for (p, s, want) in RELPATH {
        assert_eq!(relpath(p, s), *want, "{p} from {s}");
    }
}

#[test]
fn a_float_s_repr_is_python_s() {
    for (f, want) in FLOATS {
        assert_eq!(float_repr(*f), *want, "{f:e}");
    }
}

#[test]
fn lines_words_and_ends_are_python_s() {
    for (s, lines, words, stripped) in LINES {
        assert_eq!(splitlines(s), *lines, "{s:?}");
        assert_eq!(split(s), *words, "{s:?}");
        assert_eq!(strip(s), *stripped, "{s:?}");
    }
}
''')
    out.append('\n#[test]\nfn an_address_is_cut_as_urlsplit_cuts_it() {\n    for (u, want) in URLS {\n        let got = urlsplit(u).map(|s| {\n            let parts = [s.scheme.clone(), s.netloc.clone(), s.path.clone(), s.query.clone(), s.fragment.clone()];\n            (parts, s.username(), s.password(), s.hostname(), s.port())\n        });\n        let want = want.map(|(p, user, pw, host, port)| {\n            (p.map(str::to_string), user.map(str::to_string), pw.map(str::to_string), host.map(str::to_string),\n             port.map_err(str::to_string))\n        }).map_err(str::to_string);\n        assert_eq!(got, want, "{u:?}");\n    }\n}\n\n#[test]\nfn an_address_is_read_against_another_and_quoted_as_urllib_does() {\n    for (b, u, want) in URLJOINS {\n        assert_eq!(urljoin(b, u), want.map(str::to_string).map_err(str::to_string), "{b:?} {u:?}");\n    }\n    for (s, safe, want) in QUOTES {\n        assert_eq!(url_quote(s, safe), *want, "{s:?}");\n    }\n}\n\n#[test]\nfn an_address_by_number_is_read_and_judged_as_ipaddress_does() {\n    let nets: Vec<Net> = NETS.iter().map(|n| net(n)).collect();\n    for (a, want) in IPS {\n        let got = Ip::parse(a).map(|ip| {\n            let within: Vec<bool> = nets.iter().map(|n| ip.within(*n)).collect();\n            (ip.version, ip.int, ip.is_loopback(), ip.is_link_local(), ip.ipv4_mapped().map(|m| m.int), within)\n        });\n        let want = want.map(|(v, i, l, ll, m, w)| (v, i, l, ll, m, w.to_vec()));\n        assert_eq!(got, want, "{a:?}");\n    }\n}\n\n#[test]\nfn a_name_is_written_for_the_network_as_the_idna_codec_writes_it() {\n    for (n, want) in IDNAS {\n        assert_eq!(idna_encode(n), want.map(str::to_string).map_err(str::to_string), "{n:?}");\n    }\n}\n')
    out.append('''
#[test]
fn a_path_s_extension_is_python_s() {
    for (p, root, ext) in SPLITEXT {
        assert_eq!(splitext(p), (root.to_string(), ext.to_string()), "{p:?}");
    }
}

#[test]
fn an_address_is_unquoted_as_urllib_does() {
    for (s, replaced, passed) in UNQUOTES {
        assert_eq!(unquote(s), *replaced, "{s:?}");
        let passed = match passed {
            Ok(t) => Unquoted::Text(t.to_string()),
            Err("lone") => Unquoted::Lone,
            Err(_) => Unquoted::Raises,
        };
        assert_eq!(unquote_surrogatepass(s), passed, "{s:?} (surrogatepass)");
    }
}

#[test]
fn a_file_s_type_is_what_mimetypes_says() {
    let plain = mime::Db::defaults();
    let mut more = mime::Db::defaults();
    more.readfp(MIME_SAMPLE);
    for (p, a, b) in MIMES {
        assert_eq!(plain.guess_type(p).as_deref(), *a, "{p:?}");
        assert_eq!(more.guess_type(p).as_deref(), *b, "{p:?} (with a file read)");
    }
}

#[test]
fn a_date_is_read_as_email_utils_reads_it() {
    for (s, want) in DATES {
        assert_eq!(parsedate_to_datetime(s), *want, "{s:?}");
    }
}
''')
    with open(os.path.join(HERE, 'cases.rs'), 'w', encoding='ascii') as f:
        f.write('\n'.join(out))


def idna_tables():
    """The tables of nameprep (stringprep's, of Unicode 3.2), for idna_encode."""
    b1 = sorted(c for c in range(0x110000) if not 0xd800 <= c <= 0xdfff and stringprep.in_table_b1(chr(c)))
    mapping = []
    for c in range(0x110000):
        if 0xd800 <= c <= 0xdfff or c in b1:
            continue
        m = stringprep.map_table_b2(chr(c))
        if m != chr(c):
            mapping.append((c, m))

    def ranges(pred):
        r, start = [], None
        for c in range(0x110001):
            p = c <= 0x10ffff and not 0xd800 <= c <= 0xdfff and pred(chr(c))
            if p and start is None:
                start = c
            if not p and start is not None:
                r.append((start, c - 1))
                start = None
        return ', '.join(f'0x{a:X}, 0x{b:X}' for a, b in r), 2 * len(r)
    no, n_no = ranges(lambda c: any(f(c) for f in (stringprep.in_table_c12, stringprep.in_table_c22, stringprep.in_table_c3,
                                                    stringprep.in_table_c4, stringprep.in_table_c5, stringprep.in_table_c6,
                                                    stringprep.in_table_c7, stringprep.in_table_c8, stringprep.in_table_c9)))
    d1, n_d1 = ranges(stringprep.in_table_d1)
    d2, n_d2 = ranges(stringprep.in_table_d2)
    with open(os.path.join(HERE, 'idna_tables.rs'), 'w', encoding='ascii') as f:
        f.write('//! The tables of nameprep (RFC 3491, with stringprep\'s of RFC 3454, of Unicode 3.2), as Python 3.9\'s '
                '`encodings.idna`\n//! and `stringprep` have them, written out by `tables.py`: what maps to nothing '
                '(B.1), what maps to\n//! something else (B.2, where it differs), what is refused (C.1.2 to C.9) and '
                'the two bidi classes (D.1, D.2),\n//! the last three as the first and last of each run.\n\n')
        f.write(f'pub(super) static NAMEPREP_B1: [u32; {len(b1)}] = [{", ".join(f"0x{c:X}" for c in b1)}];\n')
        f.write(f'pub(super) static NAMEPREP_MAP: [(u32, &str); {len(mapping)}] = [{", ".join(f"(0x{c:X}, {rs(m)})" for c, m in mapping)}];\n')
        f.write(f'pub(super) static NAMEPREP_NO: [u32; {n_no}] = [{no}];\n')
        f.write(f'pub(super) static NAMEPREP_RANDAL: [u32; {n_d1}] = [{d1}];\n')
        f.write(f'pub(super) static NAMEPREP_L: [u32; {n_d2}] = [{d2}];\n')



def mime_table():
    """Python's own table of types by extension (`mimetypes._types_map_default`, the strict ones), with the two maps
    `guess_type` reads first: extensions that stand for others, and those of packing."""
    with open(os.path.join(HERE, 'mime_types.rs'), 'w', encoding='ascii') as f:
        f.write('//! Python 3.9\'s own tables of `mimetypes`, written out by `tables.py`: the types by extension (the '
                'strict ones, before\n//! any file of the system is read), the extensions that stand for others, and '
                'those of packing.\n\n')
        t = mimetypes._types_map_default
        f.write(f'pub(super) static TYPES: [(&str, &str); {len(t)}] = [{", ".join(f"({rs(k)}, {rs(v)})" for k, v in t.items())}];\n')
        s = mimetypes._suffix_map_default
        f.write(f'pub(super) static SUFFIXES: [(&str, &str); {len(s)}] = [{", ".join(f"({rs(k)}, {rs(v)})" for k, v in s.items())}];\n')
        e = mimetypes._encodings_map_default
        f.write(f'pub(super) static ENCODINGS: [(&str, &str); {len(e)}] = [{", ".join(f"({rs(k)}, {rs(v)})" for k, v in e.items())}];\n')


# (what is written out, a line each: a branch that adds one adds a line, and two that do meet without a conflict)
WRITES = [
    (printable, 'printable.rs'),
    (titles, 'titles.rs'),
    (idna_tables, 'idna_tables.rs'),
    (cases, 'cases.rs'),
    (mime_table, 'mime_types.rs'),
]

if __name__ == '__main__':
    for write, _ in WRITES:
        write()
    subprocess.run(['rustfmt', '--edition', '2024', *(os.path.join(HERE, f) for _, f in WRITES)], check=True)
