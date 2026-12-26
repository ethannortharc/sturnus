#!/usr/bin/env python3
"""Makes headings.json, by which src/heads.rs is tested: short Markdown texts put together at random, each with what
pandoc says its headings are, as CommonMark has them: "2:1-1 1:3-5" is one of the second degree in the first line and
one of the first in lines 3 to 5. (What stands in a quote or a list is none: a section does not begin there.)

    python3 crates/rules/tests/headings.py          # it needs pandoc, and gives the same texts each time

GitHub's tables are not among them, as pandoc parts those by rules of its own: heads.rs has some by hand.
"""

import json
import os
import random
import re
import subprocess

HEADS = "# A|## B|### C|## B ##|#no|##|# #|#\ttab|# A #\t|#######  seven|\\# not| ## one|   ### three|    ## four".split("|")
UNDER = "---|===|-----|--- |=|--| ---|***|- - -|--- x|=== x|\\---".split("|")
WORDS = "Text.|More words here|**Bold** words|`code` first|a, b: c|1986 was a year|-b|中文一行|   Text|\u00a0nb".split("|")
MORE = {
    "html": "<kbd>Enter</kbd> keys|<div>|</div>|<div a='x'>b</div>|<img src=x>|<!-- a -->|<!-- open|shut -->|<br>|<p>|"
    "<https://x.example/> x|<3 this|<pre>|</pre>|<script>|x </script> y|<!DOCTYPE x>|<?php|?>|<![CDATA[|]]>|</foo>|"
    "<foo/>|<foo/> x|<div|<a href=x y=z >  |<a  x='1'y='2'>",
    "list": "- a|* s|+ p|1. one|2) b|7. seven|-|  two in|   three in|    four in|  ## in|- [ ] do|- # deep|\ttab in|"
    "   - under|0. z|-\ttab|- - two|-      far|1234567890. no|- ```|  ---|+ ---",
    "quote": "> q|>q|> # q|>|> - a|- > q|> ```|> ---|> ===|>\t# x|>     code|  > q in",
    "code": "```|```sh|~~~|````|```a`b```|  ```|# in code|    code|- ```|> ~~~",
    "links": "[a]: /x|[b]: <x y>|[c]: /x 'one'|[d]: /x \"one|two\"|[e]:|/x|\"t\"|(t)|(t) x|[f]: /x no|[]: /x|[g|h]: /x|"
    "  [i]:/x  |[k]: <>|[l]: /x\"t\"|[n]: /x\t\"a\"|    [o]: /x|> [p]: /x|- [q]: /x|[r]: <a>b|[s] x|[t]: /x \"a\" b",
}


def texts():
    chance = random.Random(71)
    for more in ["", *MORE, *MORE, "all"]:
        some = "|".join(MORE.values()) if more == "all" else MORE.get(more, "")
        parts = [HEADS[:6], HEADS, UNDER[:2], UNDER, WORDS] + [some.split("|")] * (4 if some else 0)
        for _ in range(36):
            lines = []
            for _ in range(chance.randint(2, 7)):
                lines += [chance.choice(chance.choice(parts))] + [""] * (chance.random() < 0.35)
            yield "\n".join(lines) + "\n"


def headings(text):
    asked = ["pandoc", "-f", "commonmark+sourcepos", "-t", "json"]
    told = json.loads(subprocess.run(asked, input=text, capture_output=True, text=True, check=True).stdout)
    for block in told["blocks"]:
        if block["t"] == "Header":
            deep, (_, _, more), _ = block["c"]
            spans = [[int(n) for n in s] for s in re.findall(r"(\d+):(\d+)-(\d+):(\d+)", dict(more)["data-pos"])]
            last, column = max((s[2], s[3]) for s in spans)
            yield f"{deep}:{min(s[0] for s in spans)}-{last - (column == 1)}"


if __name__ == "__main__":
    rows = [json.dumps([text, " ".join(headings(text))], ensure_ascii=False) for text in texts()]
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "headings.json"), "w", encoding="utf-8") as f:
        f.write("[\n" + ",\n".join(rows) + "\n]\n")
