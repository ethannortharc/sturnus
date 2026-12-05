#!/usr/bin/python3
"""Writes, from the Python program and Python 3.9 (the one at /usr/bin/python3 on the person's machine), the parts of
the command line that are taken, not retyped: help.txt (the program's `__doc__`, what `sturnus help` prints) and
wide.rs (the characters `cell` counts as two columns: `unicodedata.east_asian_width` W or F, as Python 3.9's
Unicode 13 has them).

    /usr/bin/python3 crates/sturnus/src/commands/tables.py
"""
import ast
import os
import sys
import unicodedata

assert sys.version_info[:2] == (3, 9), sys.version
HERE = os.path.dirname(os.path.abspath(__file__))
PROGRAM = os.path.join(HERE, '..', '..', '..', '..', 'reference', 'sturnus')  # (the Python's)


def doc():
    with open(PROGRAM, encoding='utf-8') as f:
        return ast.get_docstring(ast.parse(f.read()), clean=False)


def wide():
    ranges, start = [], None
    for c in range(sys.maxunicode + 2):
        on = c <= sys.maxunicode and unicodedata.east_asian_width(chr(c)) in ('W', 'F')
        if on and start is None:
            start = c
        elif not on and start is not None:
            ranges.append((start, c - 1))
            start = None
    return ranges


def main():
    with open(os.path.join(HERE, 'help.txt'), 'w', encoding='utf-8') as f:
        f.write(doc())
    rows = ''.join(f'    (0x{a:x}, 0x{b:x}),\n' for a, b in wide())
    with open(os.path.join(HERE, 'wide.rs'), 'w', encoding='utf-8') as f:
        f.write(f'''//! Written by tables.py from Python {sys.version.split()[0]} (Unicode {unicodedata.unidata_version}): do not edit.

/// The characters `unicodedata.east_asian_width` calls W or F, as ranges (first, last).
pub const WIDE: &[(u32, u32)] = &[
{rows}];
''')


if __name__ == '__main__':
    main()
