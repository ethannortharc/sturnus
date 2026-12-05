"""Sturnus — what the work is organised by: matters, and the ties that lead from one thing to the next.

Sessions come and go; what the person thinks in is the matters they are for. This module keeps that structure beside
the record of the sessions (kept.py, the same file) and answers what the desk, a matter's page and its board show.

Fifteen concepts in four layers (see CONCEPTS), each kept in one place only: what shows it elsewhere points there.
Nine ties between them (see TIES), each saying how it is known:

  counted  read off the record by a rule; the same every time, and made again whenever asked
  judged   a model's reading; shown as such, and the person can overturn it
  said     the person's own word; nothing made later overturns it

The originals (what was said, the steps, the commits) are never changed here. Everything this module adds is either an
index that can be made again from them (went), or the person's own (a matter's name, place and merging, where a word
of theirs belongs when they said so, the ideas they threw in).

A matter is, by counting alone: a git repository their words led to work in (kind 'repo'), or a session whose words
led to work in none (kind 'talk': a purchase compared, a question looked into). One the person made is 'hand'.
A word of theirs goes to a matter by the first of these that holds (how):

  said    they put it there
  steps   the steps of its turn touched files of that repository (the one touched most)
  carry   the word before it in the same session went there, and this turn touched no repository
  home    the session was opened inside that repository
  lead    the first repository the session went on to work in
  talk    the session never touched one: the session itself is the matter
"""
import contextlib
import difflib
import fcntl
import functools
import glob
import hashlib
import json
import os
import re
import sqlite3
import stat
import subprocess
import tempfile
import threading
import time
import unicodedata
import urllib.parse
from collections import Counter
from datetime import datetime, time as clock, timedelta

SCHEMA = '''
CREATE TABLE IF NOT EXISTS matters (id TEXT PRIMARY KEY, kind TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
    titled INTEGER NOT NULL DEFAULT 0, pos INTEGER NOT NULL DEFAULT 0, made REAL NOT NULL, into_ TEXT, hidden REAL);
CREATE UNIQUE INDEX IF NOT EXISTS matters_key ON matters (kind, key);
CREATE TABLE IF NOT EXISTS went (kept TEXT NOT NULL, seg INTEGER NOT NULL, n INTEGER NOT NULL, matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT '', at REAL, PRIMARY KEY (kept, seg, n));
CREATE INDEX IF NOT EXISTS went_matter ON went (matter, at);
CREATE INDEX IF NOT EXISTS went_at ON went (at);
CREATE TABLE IF NOT EXISTS went_seen (kept TEXT PRIMARY KEY, mark TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS ideas (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL, matter TEXT NOT NULL DEFAULT '', how TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'open', used TEXT NOT NULL DEFAULT '', closed REAL);
CREATE TABLE IF NOT EXISTS asks (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL, kind TEXT NOT NULL, matter TEXT NOT NULL DEFAULT '',
    why TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, final TEXT NOT NULL DEFAULT '', answer TEXT NOT NULL DEFAULT '', sources TEXT NOT NULL DEFAULT '', done REAL);
CREATE TABLE IF NOT EXISTS checks (id TEXT PRIMARY KEY, matter TEXT NOT NULL, at REAL NOT NULL, qs TEXT NOT NULL, done REAL, result TEXT);
CREATE TABLE IF NOT EXISTS products (matter TEXT PRIMARY KEY, url TEXT NOT NULL, at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS pages (matter TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', url TEXT NOT NULL, made REAL NOT NULL, at REAL NOT NULL, by TEXT NOT NULL DEFAULT '',
    ask INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (matter, name));
CREATE TABLE IF NOT EXISTS notes (id TEXT PRIMARY KEY, matter TEXT NOT NULL, url TEXT NOT NULL DEFAULT '', x REAL, y REAL, w INTEGER, h INTEGER, text TEXT NOT NULL, at REAL NOT NULL,
    state TEXT NOT NULL DEFAULT 'open', done REAL);
'''
# pages: the web pages a matter's product is (shown inside, on the desk or on the matter's page, when asked for): what was
# built and runs, a console, a demo. Several to a matter, each by the name it was given ('' for the one with none); `at` is
# when it was last given or shown (the latest is the one shown when none is named), `by` the session that put it there
# ('' the person), `ask` 1 for an address out on the web that a session put there and the person has not yet said to
# open (it is not loaded, on any page, until they do). products: where the one page of a matter was kept before it could have several (taken over once).
# notes: what the person remarked on that page, each at a spot of what they saw (x, y as parts of a view w by h; none:
# on the page as a whole). state open -> sent (told to the matter's session) | task (kept as a task) | dropped.
# checks: the questions of a sync as the person was shown them, each with the answer the record gave then (qs), and,
# once answered, how their answers stood against it (result). Answered once: what is told is told of what was seen.
# asks: what the person said at the line and named no matter, as the bot took it. kind 'say' (judged to be for
# a matter: state judged -> sent | changed (the person sent it elsewhere) | kept | dropped; final = where it went),
# 'ask' (a question answered from the record: answering -> answered | failed).
# The cards the bot can call up by name: (card, whether it is a matter's). Each is a page or a view that is
# there already and fills itself from the record: calling one up costs the one reading and nothing more.
# A card's own names, as a person says them. Words that are such a name and nothing else (with a lead-in that only
# asks, and at most one matter's name) are that card, and no model is asked what they mean. The whole of the words must
# be the name: nothing is cut out of the middle of them, and a word more makes them words like any other.
CARD_WORDS = {'board': ('看板', 'board'), 'sync': ('对齐', '同步', '对一下', 'align', 'alignment', 'sync'), 'said': ('说过的', '我说过的', '我说过什么', '说过什么', 'said', 'what i said'),
              'review': ('简报', '回顾', '日报', '周报', '月报', 'briefing', 'briefings', 'brief', 'report', 'reports'), 'mem': ('记住的', '记忆', '记住了什么', 'remembered', 'memory'),
              'model': ('后台', '后台怎么组织', 'the back'), 'desk': ('桌面', 'bot', 'desk'), 'sessions': ('会话', '终端', 'sessions', 'terminals'), 'team': ('派一队', '队伍', 'team'),
              # (what a person calls the thing that was built when they want it in front of them: its page, its interface)
              'product': ('产品', '产品页', '界面', '页面', '网页', '网站', '控制台', '前端', '演示', 'product', 'page', 'web page', 'site', 'website', 'interface', 'ui',
                          'console', 'dashboard', 'demo', 'frontend')}
CARD_SPANS = {'周报': 'week', '月报': 'month'}
CARD_OF = {w: (card, CARD_SPANS.get(w, 'day')) for card, ws in CARD_WORDS.items() for w in ws}
# A card's name as people say it out loud: a few words before that only ask (「那就」「帮我」, then perhaps a verb that
# asks to see: 「打开」 "show me"), the name (with 「页面」 or 「界面」 after it, as in 「看板页面」), and after it at most a
# particle (「吧」) and where it is to be shown (「，需要在这里打开」 "here"). Nothing else: one word more, and these are words
# like any other.
# The lead-in is taken off word by word, not by a pattern: a pattern of these words, any of them any number of times,
# takes a time that doubles with every word when the rest does not fit.
ASK_WORDS = sorted(('那就', '那么', '那', '就', '好的', '好', '现在', '直接', '麻烦', '请', '帮我', '给我', '让我', '我想', '我要', '再', '在这里', '在这儿', '在这边', '这里', '这儿', '把', '同时', '顺便', '另外', '也', '还有', 'please'), key=len, reverse=True)
# (a verb of Latin letters stands by itself: "open api", never "openapi")
CARD_VERB = r"看看|看一下|看下|看|打开|调出来|调出|显示|展示|(?:show\s+me|show|open)(?=\s)"
CARD_HERE = (r"(?:[，,]?\s*(?:需要|想要|要|就|想)?\s*(?:直接)?\s*(?:放?[在到])?\s*(?:这里|这儿|这边|这|桌面|台面|卡片|bot|here|on\s+the\s+desk)\s*(?:上面|里面|上|里)?"
             r"\s*(?:打开|显示|展示|呈现|看|开)?\s*(?:吧|就行|就好)?)?")
# (… and that they want to see it, said once more: 「我看看效果怎么样」 "let me see")
CARD_SEE = r"(?:[，,]?\s*(?:让我|给我|我)?\s*(?:看看|看一下|看下|瞧瞧)\s*(?:运行)?(?:效果|样子)?\s*(?:怎么样|如何)?|[，,]?\s*(?:and\s+)?let\s+me\s+(?:see|look))?"


def card_leads(low):
    """What is left of (lowered, single-spaced) words as the lead-in that only asks is taken off them, word by word:
    every text left on the way, the shortest first. All of them, as a name may begin with such a word (「好的」 is a
    lead-in, and the beginning of 「好的例子」). Counted in a time that grows with the length of the words, no faster."""
    n, seen, todo = len(low), {0}, [0]
    while todo:
        i = todo.pop()
        for w in ASK_WORDS:
            if low.startswith(w, i) and (not w.isascii() or i + len(w) == n or low[i + len(w)] in ' ,，'):
                j = i + len(w)
                while j < n and low[j] in ' ,，':
                    j += 1
                if j not in seen:
                    seen.add(j)
                    todo.append(j)
    return [low[i:] for i in sorted(seen, reverse=True)]


@functools.lru_cache(maxsize=8)
def _pages_re(names):
    # (a page's name, and after it perhaps what kind of thing it is: 「flexproxy 控制台」「flexproxy 的界面」 "flexproxy console")
    return card_re(names, r"(?:\s*的)?\s*(?:" + '|'.join(re.escape(w) for w in sorted(CARD_WORDS['product'], key=len, reverse=True)) + r"|页)?")


def card_re(words, kind=r"(?:页面|界面|页)?"):
    """The rule above, after the lead-in, for a set of names: a card's own names, or the names the pages of the matters
    were given. KIND: what may stand right after a name, saying what kind of thing it is."""
    return re.compile(r"^\s*(?P<verb>" + CARD_VERB + r")?\s*(?:一下)?\s*(?:['’]s\s+|的\s*)?(?:the\s+)?(?P<word>" + (words if isinstance(words, str) else '|'.join(re.escape(w) for w in sorted(words, key=len, reverse=True)))
                      + r")\s*" + kind + r"\s*(?:of)?\s*(?P<after>打开|调出来|调出|显示出来|显示|展示出来|展示)?\s*(?:吧|一下|看看|看一下|呗|啊|嘛|呢)?\s*" + CARD_HERE + CARD_SEE + r"\s*[。.!！]?$")


def card_match(rule, low):
    """The words as a name by a rule, with whatever lead-in they have: the match, or None."""
    for rest in card_leads(low):
        m = rule.match(rest)
        if m:
            return m
    return None


CARD_RE = card_re(CARD_OF)
# (a name that is none of those known, where a name would stand: what a page's name is taken from when it was heard a little wrong)
CARD_ANY = card_re(r"[a-z0-9][a-z0-9._-]{3,38}[a-z0-9]")
PAGE_NAME_MAX, PAGES_MAX = 40, 12  # (a page's name; the pages one matter may have)
# (words that begin by asking to have something opened or shown: when they are no card's name by the rule above, they
# are still worth a reading before they are typed into a session)
LOOK_VERB = re.compile(r"\s*(?:打开|调出来|调出|显示|展示|(?:show\s+me|show|open)(?=\s))")


def look_asked(low):
    return any(LOOK_VERB.match(rest) for rest in card_leads(low))


MATTER_CARDS = ('brief', 'board', 'sync', 'team', 'product', 'sessions')  # (the cards that can be one matter's: 'sessions' with a matter is the session that works on it)
CARDS = {'product': True, 'team': True, 'brief': True, 'board': False, 'sync': False, 'said': False, 'review': False, 'mem': False, 'model': False, 'desk': False, 'sessions': False}
JUDGE = '''You sort one thing a person just said at their desk. They run several pieces of work ("matters") with coding agents. Decide what it is:

- "show": they want to LOOK at something that is already there, not to have anything done or explained. Name the card:
  "brief" (how one matter stands: needs a matter), "team" (the team of agents put on one matter, or the page to put one on it: needs a matter), "product" (one matter's product itself: its interface, its page, its site, its console, a running demo, the thing that was built shown inside: needs a matter; when they mean one of the pages listed for it, also give "page": that name as it is listed. Words that ask to open or see one of the listed pages mean this, even when its name is a little off, as speech put into writing often is), "board" (the parts by stage of one matter; with no matter, of the one last looked at), "sync" (aligning: what was found and a few questions, on one matter or with none on the one most due), "said" (what they said, by day), "review" (the report of a day, week or month: also give "span": "day" | "week" | "month"), "mem" (what is remembered: rules, decisions, skills, tools), "model" (how the record is organised), "desk" (the bot's own page), "sessions" (the agents' sessions and terminals. When they ask for the session of ONE matter, to open it, to go on in it, or whether it is still there, give that matter: its session is opened, not the list).
- "say": words for the agent that works on ONE of the matters below: an instruction, an answer, a correction, a go-ahead. Name that matter by its id.
- "ask": a question about what happened, what was decided or where something stands, that reading the record answers, with no agent doing new work.
- "idea": anything else: a thought, a preference, something for later. Also words for a matter when you cannot tell which one: words sent to the wrong agent cannot be taken back, so when in doubt it is "idea".

A matter may be meant by the name of one of its pages too: what it built is often called by a name of its own, and "the session of <that name>" or words for <that name> are that matter's.

Matters (id | name | how it stands | what the person last said in it | the web pages of what it built, by the names they were given):
{matters}

Where the person's earlier words went in the end (theirs to decide: follow them):
{examples}

What they said now:
<<<{text}>>>

Answer with one JSON object and nothing else:
{{"kind": "show" | "say" | "ask" | "idea", "card": "<for show: one of the cards>", "span": "<for show review: day | week | month>", "page": "<for show product: one of the matter's listed pages, or empty>", "matter": "<an id from the list, or empty>", "why": "<a few words, in the language they wrote in>", "terms": ["<for ask: one to four short exact phrases likely to stand in the record, in the record's own languages>"], "days": <for ask: how many days back to look, 1 to 90>}}'''
ANSWER = '''Answer the person's question from the material below, read from the record of their work with coding agents. Use only what is there, and say plainly what the record does not show. Short: the answer first, then a few points if they are needed. After each statement put the source it rests on, as [S3]. Write in the language of the question.

Question:
<<<{q}>>>

Material (each piece begins with its mark):
{material}

Answer with one JSON object and nothing else: {{"answer": "<Markdown, with marks like [S1]>", "used": ["S1"], "blocks": []}}

"blocks" may stay empty. Where a part of the answer is better seen than read, give that part as blocks, in the order they are to be shown, and keep the text short. Every text in a block is plain (no Markdown); "s" is the mark of the source an entry rests on. The kinds:
- {{"kind": "numbers", "items": [{{"label": "…", "value": "…", "note": "…"}}]}}: a few figures that answer the question (6 at most)
- {{"kind": "table", "title": "…", "columns": ["…", "…"], "rows": [["…", "…"]]}}: several things set side by side by the same properties (6 columns, 20 rows at most)
- {{"kind": "timeline", "title": "…", "items": [{{"when": "…", "text": "…", "s": "S2"}}]}}: what happened, in order (20 at most)
- {{"kind": "list", "title": "…", "items": [{{"text": "…", "note": "…", "s": "S1"}}]}}: separate points, such as what is open or what was decided (20 at most)
- {{"kind": "choices", "question": "…", "options": ["…", "…"]}}: when the question could mean several things, or one next question is plainly the one to ask: what the person may ask next, each a whole question in their own words (4 at most)
- {{"kind": "page", "title": "…", "url": "http://…"}}: when what they ask for is to see a web page (the interface of what was built, a running demo, a site) and the material gives its address: that address, exactly as it stands in the material (one at most; never an address the material does not hold)
Give a block only when the material carries every entry of it. None is better than one that is padded.'''

# Words that fit no matter, are no question and name no page used to be kept and left there. Nothing said to the bot is
# left lying: the record is looked through for what they connect to, and one step that carries them out is named. The
# step is the person's to take: nothing begins by a model's word alone.
WORK = '''A person said something at their desk to the assistant that looks after their work with coding agents. It was not plainly for one of their pieces of work ("matters"), not a question, and not a page to show. Nothing said there is left lying: work out what it connects to, and the one step that carries it out.

What they said:
<<<{text}>>>
{hint}
Their matters (id | name | how it stands | what they last said in it):
{matters}

What the record holds that may bear on it (each piece begins with its mark):
{material}

Answer with one JSON object and nothing else:
{{"answer": "<Markdown, one to four short lines, in the language they wrote in: what in the record this connects to, each statement followed by the mark it rests on, as [S2]. Say plainly when nothing in the record bears on it>", "used": ["S2"], "blocks": [], "next": {{"do": "start" | "say" | "keep" | "team", "matter": "<an id from the list, or empty>", "prompt": "<for start and say: what to tell the agent, in the person's language: their own words, made whole with what the record shows, adding nothing they did not ask for. For team: the goal, written out for the agent that will split it among the others (see below)>", "n": <for team: how many agents, 1 to 8>, "check": "<for team: the command every merge must pass, when the record shows it; else empty>", "why": "<a few words, in their language>"}}}}

"next" is the one step that carries it out:
- "say": the record makes plain which matter's agent it is for after all: name that matter.
- "start": it is work to be done, or something to find out, that no running work covers: an agent is to begin on it. Name the matter whose folder it belongs in; leave the matter empty when it belongs in none of them.
- "keep": it asks for nothing to be done: a thought, a preference, a remark. It stays kept as said.
- "team": they ask for several agents, a team, to do it between them. Name the matter whose repository the team works in (a team works only in one). "prompt" is the goal for the agent that plans the work and splits it among the others: what is to be made or changed, in the person's language; what the record shows that the planner must know (where it stands, decisions already taken, constraints the person set, what went wrong before); and how the result will be known to be right. Put in it nothing the person did not ask for. "n" is the number they said, else 3.
Between doing and keeping, when in doubt it is "start": the person decides before anything begins.

''' + ANSWER[ANSWER.index('"blocks" may stay empty.'):]
NEXT_DO = ('start', 'say', 'keep', 'team')
TEAM_HINT = 'They asked for a team: several agents to do it between them. The step is "team".\n'
TEAM_N = (1, 8, 3)  # (a team's head count: at least, at most, when none is said)

# Words that ask for a team (a goal for several agents), not for one session: read before any model, since a model asked
# only "which matter is it for" sends them to that matter's session, and one agent begins alone on what was meant for
# eight (2026-12-03: 「继续派一队agent去优化flexyproxy」 typed into a session). A number of agents is read from them.
_CN_NUM = {'一': 1, '两': 2, '俩': 2, '二': 2, '三': 3, '四': 4, '五': 5, '六': 6, '七': 7, '八': 8, '九': 9, '十': 10}
_NUM = r'(?:\d{1,2}|十[一二三四五六七八九]?|[一两俩二三四五六七八九])'
TEAM_RE = re.compile(r'(?:派|组|安排|拉)\s*出?\s*(?:[一几两三四五六七八]|\d{1,2})?\s*(?:个|支|组)?\s*(?:小队|团队|队)'
                     r'|(?:派|安排|让|叫|用|找|拉|开)\s*出?\s*(?:几|多|两|俩|十[一二三四五六七八九]?|[三四五六七八九]|[2-9]|\d{2})\s*(?:个|位|名)\s*agents?'
                     r'|(?:几|多|两|俩|十[一二三四五六七八九]?|[三四五六七八九]|[2-9]|\d{2})\s*(?:个|位|名)\s*agents?\s*(?:一起|协作|分工|并行|合作)'
                     r'|\b(?:send|put|start|spin\s+up|assemble)\s+(?:a\s+)?team\b|\bteam\s+of\s+(?:agents|\d+)\b', re.I)
_TEAM_N_RE = re.compile(_NUM + r'\s*(?:个|位|名)\s*agents?|\b(\d{1,2})\s+agents\b|team\s+of\s+(\d{1,2})', re.I)


def team_asked(text):
    """(whether the words ask for a team, the number of agents they name or None)."""
    t = str(text or '')
    if not TEAM_RE.search(t):
        return False, None
    m = _TEAM_N_RE.search(t)
    if not m:
        return True, None
    w = next((g for g in m.groups() if g), None) or re.match(_NUM, m.group(0)).group(0)
    n = int(w) if w.isdigit() else 10 + _CN_NUM.get(w[1:], 0) if w.startswith('十') else _CN_NUM.get(w)
    return True, n

FOUND_MAX = 40  # (pieces of the record kept as found for one sentence)
NEXT_STATES = ('open', 'going', 'done', 'kept', 'dropped')

# Words that say nothing of what a question is about: left out when the words to look the record up by are picked.
ASK_NOISE = set('what when where which who whom whose why how did does do done was were is are be been have has had the a an of to in on at for with about from by and or but not '
                'we you i they it this that these those our your my their there here any all some much many so then than just also can could should would will shall may might '
                'decide decided decision say said tell told know think thought make made want wanted need needed get got last next week day month year today yesterday'.split())


CJK_NOISE = sorted(('什么 哪些 哪个 哪里 怎么 怎样 为什么 多少 是不是 有没有 上周 这周 本周 上个月 这个月 昨天 今天 最近 之前 以前 现在 我们 你们 他们 一下 一些 '
                    '的 了 是 吗 呢 吧 啊 我 你 他 它 个 有 在 和 跟 把 被 都 也 就 还 要 会 能 让 给 对 这 那 哪 几 过 着 得').split(), key=len, reverse=True)


def terms_of(text, most=6):
    """The words to look the record up by for a question asked outright: what it is about, not how it is asked. Names
    first (Latin words with a capital, a digit or a mark in them), then what is left of the rest once the words that only
    ask are taken out, the longest first. Text without spaces is cut where such words stand."""
    text = str(text or '')
    latin = [w.strip('.-_') for w in re.findall(r'[A-Za-z0-9][A-Za-z0-9_.-]+', text)]
    latin = list(dict.fromkeys(w for w in latin if len(w) >= 2 and w.lower() not in ASK_NOISE))
    rest = re.sub(r'[\x00-\x7f]+', ' ', text)
    for w in CJK_NOISE:
        rest = rest.replace(w, ' ')
    other = list(dict.fromkeys(w for w in re.split(r'[\s，。？！、：；（）「」《》“”‘’…·]+', rest) if len(w) >= 2))
    named = lambda w: bool(re.search(r'[A-Z0-9_.-]', w[1:]))
    return (sorted(latin, key=lambda w: (not named(w), -len(w))) + sorted(other, key=lambda w: -len(w)))[:most]


# The blocks an answer may carry, and how much of each is taken: an interface put together on demand out of fixed
# templates. The model gives what goes into them, as text; how they look is the page's, and none of it is markup.
BLOCK_MAX = 6

COUNTED = ('steps', 'carry', 'home', 'lead', 'talk', 'named')
STAGES = ('idea', 'wait', 'doing', 'done', 'out')  # (not begun, waiting, under way, done and not released, released)
DAY_AT = 4          # (a day begins at 04:00, as the reports have it: work past midnight belongs to the evening before)
ACTIVE = 7 * 86400  # (a matter with nothing said or done for this long is folded away on the desk)
WALK_REST = 25      # (a session whose record grew is gone through again after this many times what the last going-through took, 30 s at most)
# (what a path in a step ends at; the paths looked for begin at the home folder or at a workspace's folder: Roots.paths)
PATH_END = r'''/[^\s'"`()<>|;&,*?\\$]+'''
TEMP = ('/tmp/', '/private/tmp/', '/private/var/', '/var/folders/', '/var/tmp/')
IDEA_MAX = 20000   # (characters of one thing thrown in: a longer one is refused whole, never cut)
READ_MAX = 4000
NOTE_MAX = 2000
WEB = re.compile(r'https?://[^\s<>"\'`\\]{1,2000}')    # (characters a model is given to read of what was said: what is longer is not judged by its beginning)
# (a step that names a file by a path from where the session works: the file tools, and a patch's file lines)
REL = re.compile(r'''(?:Read|Edit|Write|MultiEdit|NotebookEdit|StrReplace|Glob|LS)\((?![/~])([^\s()'"`<>|;&,*?\\$]+)''')
PATCH = re.compile(r'\*\*\* (?:Update|Add|Delete) File: (?![/~])(\S+)')

# The concepts: (id, layer, where it is kept). The page words them; the counts are read live (model()).
CONCEPTS = [
    ('word', 'yours', 'said (who = user): each word of the person, as said'),
    ('rule', 'yours', 'tasks.decisions: what was decided, by whom, with the task it belongs to'),
    ('idea', 'yours', 'ideas: what was thrown in and is no matter yet'),
    ('check', 'yours', 'meta check:*: where the person\'s picture and the record differed'),
    ('scope', 'shape', 'spaces + places: a workspace and its folders'),
    ('matter', 'shape', 'matters: a piece of work with an aim and a state, at a fixed place'),
    ('part', 'shape', 'tasks, and a repository\'s tags and commits: a step on a matter\'s way, in one of five stages'),
    ('brief', 'shape', 'computed from matters, parts and rules; never kept'),
    ('session', 'raw', 'kept + segs: an agent\'s stretch of work'),
    ('turn', 'raw', 'said: a word of the person up to its answer'),
    ('step', 'raw', 'said (who = tool): each tool used, each command run'),
    ('made', 'raw', 'the repository: commits, tags; a task\'s results'),
    ('review', 'own', 'reviews: the day, the week, the month, the year'),
    ('card', 'own', 'the page\'s templates: one way to show each concept'),
    ('skill', 'own', 'the agents\' skills and tools, where they keep them'),
]
# The nine ties: (from, verb, to, how it is known, where it is kept).
TIES = [
    ('word', 'went', 'matter', 'counted', 'went'),
    ('word', 'became', 'rule', 'judged', 'tasks.decisions (by = user)'),
    ('rule', 'covers', 'scope', 'counted', 'tasks.scope'),
    ('matter', 'has', 'part', 'counted', 'tasks.scope; the repository\'s tags'),
    ('part', 'done_by', 'session', 'counted', 'task_sessions'),
    ('session', 'holds', 'turn', 'counted', 'said.kept'),
    ('turn', 'holds', 'step', 'counted', 'said (seg, n)'),
    ('turn', 'made', 'made', 'counted', 'the repository\'s log'),
    ('session', 'changed', 'scope', 'counted', 'went (steps)'),
]


def day_start(now):
    """When the day NOW is in began: 04:00 by the clock on the wall, also on the day the clocks are put forward or back."""
    d = datetime.fromtimestamp(now)
    day = d.date() if d.hour >= DAY_AT else d.date() - timedelta(days=1)
    return datetime.combine(day, clock(DAY_AT)).timestamp()


def fp(text):
    """A word by what it says: what a placing of the person's is kept by, since a word's number changes when its
    conversation is read again from further back."""
    return hashlib.sha1(str(text or '').encode()).hexdigest()[:16]


def clip(s, n):
    s = ' '.join(str(s or '').split())
    return s if len(s) <= n else s[:n - 1] + '…'


class Roots:
    """Which repository a path is in: its main checkout's folder, found by walking up (a worktree leads to the checkout
    it belongs to; a repository inside another one's tree, as a build's own, to the outer one, unless that is a
    workspace's folder). None for what is no project of the person's: anything outside the home folder and the
    workspaces' folders, temporary folders, the home folder itself, and anything under a dot folder of it (an agent's
    own files, an installed copy)."""

    def __init__(self, home=None, places=()):
        self.home = os.path.realpath(home or os.path.expanduser('~'))
        self.cache, self.at = {}, time.time()
        self.place(places)

    def place(self, places):
        """The workspaces' folders, as the record has them: with the home folder, where a project of the person's can be."""
        places = sorted({os.path.normpath(p) for p in places})
        if places != getattr(self, 'places', None):
            self.places, self.cache = places, {}
            heads = sorted({self.home, *places}, key=len, reverse=True)
            self.paths = re.compile(r'(?<![\w/~.-])(?:~|' + '|'.join(re.escape(h) for h in heads) + ')' + PATH_END)

    @staticmethod
    def true(p):
        """A folder's path as the disk spells it: on a disk that ignores case, the same folder has one name."""
        if not hasattr(fcntl, 'F_GETPATH'):
            return p
        try:
            fd = os.open(p, os.O_RDONLY | os.O_NONBLOCK | getattr(os, 'O_DIRECTORY', 0))  # (a folder, or nothing: what is named may be anything)
        except OSError:
            return p
        try:
            return fcntl.fcntl(fd, fcntl.F_GETPATH, bytes(1024)).split(b'\0', 1)[0].decode() or p
        except (OSError, UnicodeDecodeError):
            return p
        finally:
            os.close(fd)

    def _top(self, d):
        """The checkout a folder with a .git in it stands for."""
        g = os.path.join(d, '.git')
        if os.path.isdir(g):
            return d
        if os.path.isfile(g):  # (a worktree, or a submodule: the checkout its git folder is in)
            try:
                with open(g) as f:
                    m = re.match(r'gitdir:\s*(.+)', f.read(600))
            except OSError:
                m = None
            if m:
                # (what the file names is believed only when it is there, inside a checkout's own .git, and — a
                # worktree's — names this folder back: a file left behind, or written by anyone, claims nothing)
                meta = os.path.normpath(os.path.join(d, m.group(1).strip()))
                i, ok = meta.find('/.git/'), os.path.isdir(meta)
                back = os.path.join(meta, 'gitdir')
                if ok and os.path.isfile(back):
                    try:
                        with open(back) as f:
                            ok = os.path.realpath(f.read(600).strip()) == os.path.realpath(g)
                    except OSError:
                        ok = False
                if ok and i > 0 and os.path.isdir(meta[:i + 5]):
                    return meta[:i]
            return d
        return None

    def of(self, p):
        if not p:
            return None
        if time.time() - self.at > 600:  # (a repository made since is found at the next look)
            self.cache, self.at = {}, time.time()
        p = os.path.normpath(os.path.join(self.home, p[2:]) if p.startswith('~/') else self.home if p == '~' else p)
        d, seen, r = p, [], None
        while d and d != '/':
            if d in self.cache:
                r = self.cache[d]
                break
            seen.append(d)
            r = self._top(d)
            if r is not None:
                break
            d = os.path.dirname(d)
        if r is not None and seen:  # (found just now, not remembered: is it inside another repository's tree?)
            up = os.path.dirname(r)
            while up and up != '/' and (up + '/').startswith(self.home + '/') and up != self.home:
                out = self._top(up)
                if out is not None and os.path.normpath(up) not in self.places:
                    r = out
                up = os.path.dirname(up)
            r = self.true(r) if self.mine(r) else None
        for x in seen:
            self.cache[x] = r
        return r

    def mine(self, root):
        r = os.path.realpath(root)
        if r == self.home or any((r + '/').startswith(t) for t in TEMP):
            return False
        if (r + '/').startswith(self.home + '/'):
            return not any(x.startswith('.') for x in os.path.relpath(r, self.home).split('/'))
        return any((r + '/').startswith(os.path.realpath(p) + '/') for p in self.places)

    def in_text(self, text, folder=''):
        """The repositories the paths in a text lead to, one for each path. With FOLDER (where the session works): also
        the files a step names by a path from there."""
        out = []
        for m in self.paths.finditer(text or ''):
            r = self.of(m.group(0).rstrip('.:'))
            if r:
                out.append(r)
        if folder and text:
            m = REL.match(text)
            for name in ([m.group(1)] if m else []) + PATCH.findall(text):
                r = self.of(os.path.join(folder, name))
                if r:
                    out.append(r)
        return out


def git(cwd, *args, timeout=6):
    try:
        r = subprocess.run(['git', '-C', cwd, *args], capture_output=True, text=True, timeout=timeout,
                           env={**os.environ, 'GIT_OPTIONAL_LOCKS': '0', 'LC_ALL': 'C'})
    except (OSError, subprocess.SubprocessError):
        return None
    return r.stdout.strip() if r.returncode == 0 else None


# (a tag or a branch as git is handed it: one that begins with a letter or a digit. A name can be anything a clone
# brings — `--output=/some/file` is a valid tag — and git would take that one for an option)
REF = re.compile(r'[A-Za-z0-9][\w.+/@-]{0,119}')


class Repo:
    """What a repository itself says of its way: its releases (tags), and what is done and not released (the commits
    of its main branch since the last tag on it). Read at most once in two minutes for each. Names go to git in full
    (refs/tags/…, refs/heads/…) and after --end-of-options; a tag whose name is not a plain one is left out."""

    def __init__(self, git_=git):
        self.git, self.cache = git_, {}

    def log(self, root, span, count, *more):
        rows = (self.git(root, 'log', f'--max-count={count}', '--format=%H\x1f%h\x1f%ct\x1f%s', *more, '--end-of-options', span) or '').splitlines()
        return [{'id': x[0], 'h': x[1], 'at': int(x[2]), 'text': x[3]} for x in (r.split('\x1f') for r in rows) if len(x) == 4 and x[2].isdigit()]

    def tags(self, root, count, merged=None):
        """A repository's tags, the newest first, by their plain names (those reachable from MERGED, when given)."""
        rows = (self.git(root, 'for-each-ref', '--sort=-creatordate', f'--count={count * 3}', '--format=%(refname)\x1f%(creatordate:unix)\x1f%(subject)',
                         *([f'--merged={merged}'] if merged else []), 'refs/tags') or '').splitlines()
        out = []
        for r in rows:
            x = r.split('\x1f')  # (the name in full: a short one is spelled another way when a branch has the same)
            if len(x) == 3 and x[1].isdigit() and x[0].startswith('refs/tags/') and REF.fullmatch(x[0][10:]) and len(out) < count:
                out.append({'name': x[0][10:], 'at': int(x[1]), 'text': x[2]})
        return out

    def count(self, root, span):
        n = self.git(root, 'rev-list', '--count', '--end-of-options', span)
        return int(n) if n and n.isdigit() else 0

    def stands(self, root, main):
        """The release a branch stands on: the tag nearest to its head among those it holds (not the one made last: a
        tag put on an older commit afterwards is not what the head stands on). None when it holds none."""
        name = self.git(root, 'describe', '--tags', '--abbrev=0', '--end-of-options', f'refs/heads/{main}') or ''
        if name and not REF.fullmatch(name):  # (the nearest has a name git cannot safely be handed: the latest plain one it holds)
            return next(iter(self.tags(root, 1, f'refs/heads/{main}')), None)
        for r in (self.git(root, 'for-each-ref', '--format=%(refname)\x1f%(creatordate:unix)', f'refs/tags/{name}') or '').splitlines() if name else []:
            x = r.split('\x1f')
            if len(x) == 2 and x[0] == f'refs/tags/{name}' and x[1].isdigit():
                return {'name': name, 'at': int(x[1])}
        return None

    def of(self, root, now=None, fresh=False):
        """FRESH: read now, whatever was read a moment ago (what is told the person as a fact is not told from a
        two-minute-old reading)."""
        now = now or time.time()
        hit = self.cache.get(root)
        if hit and not fresh and now - hit[0] < 120:
            return hit[1]
        out = {'tags': [], 'ahead': [], 'ahead_n': 0, 'branch': '', 'since': '', 'since_at': 0, 'there': os.path.isdir(root)}
        if out['there']:
            has = lambda b: bool(b) and bool(REF.fullmatch(b)) and bool(self.git(root, 'rev-parse', '--verify', '-q', f'refs/heads/{b}'))
            # (the main branch: main or master; else the one the place it was cloned from calls its head; else the one checked out)
            main = next((b for b in ('main', 'master') if has(b)), None)
            if not main:
                head = (self.git(root, 'symbolic-ref', '--short', '-q', 'refs/remotes/origin/HEAD') or '').removeprefix('origin/')
                main = head if has(head) else self.git(root, 'symbolic-ref', '--short', '-q', 'HEAD') or ''
            main = main if REF.fullmatch(main) else ''
            out['branch'], out['tags'] = main, self.tags(root, 6)
            if main and out['tags']:  # (the release the main branch stands on, however many tags were made elsewhere since: what came after it is not released)
                last = self.stands(root, main)
                if last:
                    out['since'], out['since_at'] = last['name'], last['at']
                    span = f'refs/tags/{last["name"]}..refs/heads/{main}'
                    out['ahead'] = self.log(root, span, 40)
                    out['ahead_n'] = max(len(out['ahead']), self.count(root, span))  # (how many there are, not how many are listed)
        self.cache[root] = (now, out)
        return out

    def since(self, root, a, b, count=40):
        """The commits of the main branch made from one second up to another (a <= made < b): (the newest COUNT of them,
        how many there are, whether more than could be looked at). Every commit is looked at by its own time: git's
        `--since` stops walking at the first older one, and a commit whose clock was set back hides newer ones behind it."""
        main = self.of(root).get('branch')
        if not main:
            return [], 0, False
        rows = self.log(root, f'refs/heads/{main}', 3000)
        mine = [c for c in rows if a <= c['at'] < b]
        return mine[:count], len(mine), len(rows) >= 3000 and bool(mine) and mine[-1] is rows[-1]

    def release(self, root, tag):
        """What a release added: the commits from the tag before it up to it; (the tag before, the commits)."""
        prev = self.git(root, 'describe', '--tags', '--abbrev=0', '--end-of-options', f'refs/tags/{tag}^') or ''
        prev = prev if REF.fullmatch(prev) else ''
        return prev, self.log(root, f'refs/tags/{prev}..refs/tags/{tag}' if prev else f'refs/tags/{tag}', 60)

    def show(self, root, h):
        """A commit as the page shows it: its message and the files it changed. Named by its whole hash and nothing
        else: a shorter one could be the name of a tag."""
        if not re.fullmatch(r'[0-9a-f]{40}|[0-9a-f]{64}', h or ''):
            return None
        head = self.git(root, 'show', '--no-patch', '--format=%h\x1f%ct\x1f%an\x1f%s\x1f%b', '--end-of-options', h + '^{commit}')
        if head is None:
            return None
        x = head.split('\x1f')
        files = []
        for r in (self.git(root, 'show', '--numstat', '--format=', '--end-of-options', h + '^{commit}') or '').splitlines()[:200]:
            f = r.split('\t')
            if len(f) == 3:
                files.append({'add': int(f[0]) if f[0].isdigit() else None, 'del': int(f[1]) if f[1].isdigit() else None, 'path': f[2]})
        return {'id': h, 'h': x[0], 'at': int(x[1]) if x[1].isdigit() else None, 'by': x[2], 'text': x[3], 'body': x[4].strip()[:4000] if len(x) > 4 else '', 'files': files}


MEM_NAME = re.compile(r'[A-Za-z0-9_][\w .()+,@-]{0,150}\.md')  # (a memory file's name: no path in it, nothing hidden)
MEM_LOCK = threading.Lock()


def plain_file(path):
    """A file that is itself a file: not a link to one, not a pipe, not a folder."""
    try:
        return stat.S_ISREG(os.lstat(path).st_mode)
    except OSError:
        return False


class Remembered:
    """What the agents carry from one session to the next, read where they keep it: Claude Code's memory files (one a
    fact, with what kind it is and the folder it holds for), the standing instructions (CLAUDE.md, Codex's AGENTS.md),
    and the skills. Read only, but for one thing the person may do here: put a memory file aside, or back. Only plain
    files in real folders are read or touched: a link, a pipe or a folder in a file's place is passed over."""

    def __init__(self, claude=None, codex=None):
        self.claude = claude or os.environ.get('CLAUDE_CONFIG_DIR') or os.path.expanduser('~/.claude')
        self.codex = codex or os.environ.get('CODEX_HOME') or os.path.expanduser('~/.codex')

    @staticmethod
    def enc(path):
        """A folder as Claude Code names its record of it."""
        return re.sub(r'[^A-Za-z0-9]', '-', path)

    @staticmethod
    def front(path, limit=4000):
        """A file's front matter, flat: {name, description, type, originSessionId, …}, and where its text begins. A value
        written over several lines (description: >-) is those lines as one."""
        if not plain_file(path):
            return {}, ''
        try:
            with open(path, encoding='utf-8', errors='replace') as f:
                text = f.read(limit)
        except OSError:
            return {}, ''
        m = re.match(r'---\s*\n(.*?)\n---\s*\n?', text, re.S)
        if not m:
            return {}, text
        out, lines, n = {}, m.group(1).splitlines(), 0
        while n < len(lines):
            kv = re.match(r'\s*([A-Za-z_]+):\s*(.*)$', lines[n])
            n += 1
            if not kv:
                continue
            key, val = kv.group(1), kv.group(2).strip()
            if re.fullmatch(r'[>|][+-]?', val):  # (a block: the lines set in under it)
                block = []
                while n < len(lines) and (not lines[n].strip() or lines[n].startswith((' ', '\t'))):
                    block.append(lines[n].strip())
                    n += 1
                val = ' '.join(x for x in block if x)
            if val:
                out.setdefault(key, val.strip('"').strip("'"))
        return out, text[m.end():]

    def memory_dirs(self):
        """Each folder of memory files that is a real folder under Claude Code's own: (the record's name, the folder)."""
        base = os.path.realpath(os.path.join(self.claude, 'projects'))
        temp = tuple(self.enc(t.rstrip('/')) for t in TEMP)
        out = []
        try:
            names = sorted(os.listdir(base))
        except OSError:
            return out
        for proj in names:
            d = os.path.join(base, proj, 'memory')
            if not re.fullmatch(r'[A-Za-z0-9-]+', proj) or any(proj == t or proj.startswith(t + '-') for t in temp):  # (a temporary folder's record: a trial's)
                continue
            if os.path.isdir(d) and os.path.realpath(d) == d:  # (not a link, nor reached through one)
                out.append((proj, d))
        return out

    def rules(self, folders=None):
        """Every memory file and every section of the standing instructions: [{id, name, text, type, scope, scope_name,
        agent, on, at, origin, file}]. FOLDERS: {a folder: what the person calls it}, to say which folder a record is
        for (two folders that Claude Code names alike are told apart no further: neither name is given)."""
        by, twice = {}, set()
        for p, n in (folders or {}).items():
            e = self.enc(p)
            if e in by and by[e][0] != p:
                twice.add(e)
            by.setdefault(e, (p, n))
        out = []
        for proj, d in self.memory_dirs():
            folder, label = ('', '') if proj in twice else by.get(proj, ('', ''))
            for f in sorted(os.listdir(d)):
                name = f[:-4] if f.endswith('.off') else f
                path = os.path.join(d, f)
                if not MEM_NAME.fullmatch(name) or name.lower() == 'memory.md' or not plain_file(path):
                    continue
                fm, _ = self.front(path)
                out.append({'id': 'f:' + proj + '/' + f, 'name': clip(fm.get('name') or name[:-3], 80), 'text': clip(fm.get('description'), 400),
                            'type': fm.get('type') if fm.get('type') in ('user', 'feedback', 'project', 'reference') else 'other', 'scope': folder or proj,
                            'scope_name': label or os.path.basename(folder) or proj.strip('-').split('-')[-1], 'agent': 'claude', 'on': not f.endswith('.off'), 'at': os.lstat(path).st_mtime,
                            'origin': fm.get('originSessionId') or '', 'file': True})
        for agent, path in (('claude', os.path.join(self.claude, 'CLAUDE.md')), ('codex', os.path.join(self.codex, 'AGENTS.md'))):
            if not plain_file(path):
                continue
            try:
                with open(path, encoding='utf-8', errors='replace') as f:
                    text, at = f.read(60000), os.path.getmtime(path)
            except OSError:
                continue
            parts = re.split(r'^##\s+(.+)$', text, flags=re.M)
            for i in range(1, len(parts) - 1, 2):
                body = ' '.join(l.strip() for l in parts[i + 1].splitlines() if l.strip() and not l.lstrip().startswith(('|', '```', '#')))
                out.append({'id': f'i:{agent}:{i // 2}', 'name': clip(parts[i], 80), 'text': clip(body, 400), 'type': 'instruction', 'scope': '', 'scope_name': '',
                            'agent': agent, 'on': True, 'at': at, 'origin': '', 'file': False})
        return out

    @staticmethod
    def _put(d, name, data):
        """Write a file in a folder by a name of its own making first: nothing that stands there is followed or half-written."""
        fd, tmp = tempfile.mkstemp(prefix='.sturnus-', dir=d)
        try:
            with os.fdopen(fd, 'wb') as f:
                f.write(data)
            os.replace(tmp, os.path.join(d, name))
        except BaseException:
            with contextlib.suppress(OSError):
                os.unlink(tmp)
            raise

    def rule_set(self, rid, on):
        """Put a memory file aside (its lines are taken out of the folder's index, where the agent finds it, and kept;
        then it is renamed) or back (renamed, and its lines put into the index as it then is). Only a memory file in a
        real folder under Claude Code's own, by the id the list gave it; one at a time; nothing that stands in the way
        is written over, and the index keeps every other line as it was, to the byte. Returns whether it was done."""
        m = re.fullmatch(r'f:([A-Za-z0-9-]+)/(.+?)(\.off)?', rid or '')
        if not m or on is not True and on is not False or not MEM_NAME.fullmatch(m.group(2)) or m.group(2).lower() == 'memory.md':
            return False
        proj, name = m.group(1), m.group(2)
        d = next((x for p, x in self.memory_dirs() if p == proj), None)
        if not d:
            return False
        live, aside, index, kept = os.path.join(d, name), os.path.join(d, name + '.off'), os.path.join(d, 'MEMORY.md'), os.path.join(d, '.aside.json')
        mine = re.compile(rb'\s*[-*+]\s*\[[^\]\n]*\]\((?:\./)?' + re.escape(name.encode()) + rb'\)')  # (a line of the index that is this file's)
        with MEM_LOCK:
            here = os.listdir(d)
            if (name + '.off' if on else name) not in here or not plain_file(aside if on else live) or os.path.lexists(live if on else aside):
                return False  # (not there by that very name, not a plain file, or the other name is taken)
            try:
                with open(kept, encoding='utf-8') as f:
                    lines = json.load(f) if plain_file(kept) else {}
            except (OSError, ValueError):
                lines = {}
            lines = {k: [x for x in v if isinstance(x, str)] for k, v in lines.items() if isinstance(k, str) and isinstance(v, list)} if isinstance(lines, dict) else {}

            def index_now():
                if not plain_file(index):
                    return None, None
                with open(index, 'rb') as f:
                    return f.read(), os.lstat(index).st_mtime_ns

            def rewrite(change):
                """The index read, changed and put back, begun again when something else wrote it meanwhile."""
                for _ in range(4):
                    data, stamp = index_now()
                    if data is None:
                        return None
                    new = change(data)
                    if new == data:
                        return data
                    if index_now()[1] == stamp:
                        self._put(d, 'MEMORY.md', new)
                        return new
                raise OSError('the index kept changing')
            if on:
                os.link(aside, live)  # (never over a file that came to stand there meanwhile)
                os.unlink(aside)
                back = lines.get(name) or []

                def add(data):
                    has = [l for l in data.splitlines(keepends=True) if mine.match(l)]
                    if has or not back:
                        return data
                    nl = b'\r\n' if b'\r\n' in data else b'\n'
                    return data + (b'' if not data or data.endswith((b'\n', b'\r')) else nl) + b''.join(x.encode('utf-8').rstrip(b'\r\n') + nl for x in back)
                if rewrite(add) is not None or not back:
                    lines.pop(name, None)  # (kept until they are back in an index)
                self._put(d, '.aside.json', json.dumps(lines, ensure_ascii=False, indent=1).encode())
            else:
                data, _ = index_now()
                gone = [l.decode('utf-8', 'replace') for l in (data or b'').splitlines(keepends=True) if mine.match(l)]
                if gone:  # (kept first: whatever happens after, the lines are not lost)
                    lines[name] = gone
                    self._put(d, '.aside.json', json.dumps(lines, ensure_ascii=False, indent=1).encode())
                rewrite(lambda data: b''.join(l for l in data.splitlines(keepends=True) if not mine.match(l)))
                os.link(live, aside)
                os.unlink(live)
        return True

    def skills(self, repos=()):
        """The skills the agents can use: [{name, text, agent, scope}], the machine's own and those a repository carries
        (a repository's only when its file is a plain file inside it: a link could show any file of the machine)."""
        out = []
        for agent, base, scope in [('claude', os.path.join(self.claude, 'skills'), ''), ('codex', os.path.join(self.codex, 'skills'), '')] + \
                [('claude', os.path.join(r, '.claude', 'skills'), r) for r in repos]:
            for f in sorted(glob.glob(os.path.join(base, '*', 'SKILL.md'))):
                if scope and (not plain_file(f) or not os.path.realpath(f).startswith(os.path.realpath(scope) + os.sep)):
                    continue
                fm, body = self.front(f)
                out.append({'name': clip(fm.get('name') or os.path.basename(os.path.dirname(f)), 60), 'text': clip(fm.get('description') or body, 300),
                            'agent': agent, 'scope': scope, 'scope_name': os.path.basename(scope)})
        return out


def tools_used(book, since):
    """How often each tool was used since SINCE, by the steps in the record (those that are a tool's call, by its name):
    [[name, count]], the most used first."""
    n = Counter()
    with book.read() as c:
        for r in c.execute("SELECT text FROM said WHERE who = 'tool' AND at >= ?", (since,)):
            m = re.match(r'([A-Za-z_][\w.:-]{0,79})\(', r['text'])
            if m:
                n[m.group(1)] += 1
    return [[k, v] for k, v in n.most_common(40)]


class Matters:
    def __init__(self, book, roots=None, repo=None, key_of=None):
        self.book, self.roots, self.repo = book, roots or Roots(), repo or Repo()
        self.key_of = key_of or (lambda root: 'p-' + hashlib.sha1(os.path.realpath(os.path.join(root, '.git')).encode()).hexdigest()[:12])
        self.walked = {}  # (kept id -> (when its words were last gone through, how long that took))
        self.busy = threading.Lock()
        with book.tx() as c:
            for s in SCHEMA.split(';'):
                if s.strip():
                    c.execute(s)
            if 'blocks' not in [r[1] for r in c.execute('PRAGMA table_info(asks)')]:  # (a record from before answers carried blocks)
                c.execute("ALTER TABLE asks ADD COLUMN blocks TEXT NOT NULL DEFAULT ''")
            for col in ('next', 'went', 'found', 'looked'):  # (a record from before a step was named for what fits no matter, where words went was kept with them, what was found for them was kept beside what was used, and what the bot looked at was kept)
                if col not in [r[1] for r in c.execute('PRAGMA table_info(asks)')]:
                    c.execute(f"ALTER TABLE asks ADD COLUMN {col} TEXT NOT NULL DEFAULT ''")
            # (a record from before a matter could have several pages: its one page is the first of them, with no name)
            c.execute("INSERT OR IGNORE INTO pages (matter, name, url, made, at) SELECT matter, '', url, at, at FROM products")
            c.execute('DELETE FROM products')

    # ---------- the index: where each word went ----------

    @staticmethod
    def mid(kind, key):
        return 'm-' + hashlib.sha1(f'{kind}\x1f{key}'.encode()).hexdigest()[:10]

    def _matter(self, c, kind, key, title, at):
        """The matter of a repository or of a session, made the first time a word leads to it: at the end of the row,
        where it stays."""
        mid = self.mid(kind, key)
        if not c.execute('SELECT 1 FROM matters WHERE id = ?', (mid,)).fetchone():
            pos = (c.execute('SELECT MAX(pos) m FROM matters').fetchone()['m'] or 0) + 1
            c.execute('INSERT OR IGNORE INTO matters (id, kind, key, title, pos, made) VALUES (?, ?, ?, ?, ?, ?)', (mid, kind, key, title, pos, at or time.time()))
        return mid

    @staticmethod
    def temp(folder):
        return any((os.path.normpath(folder or '') + '/').startswith(t) for t in TEMP)

    def _trace(self, k):
        """Go through one session's words and say where each went: [(seg, n, at, target, how, why)], target ('r', a
        repository) or ('t', the session itself) or ('m', a matter the person named) or None (a trial). Only reads,
        and holds nothing of the record while it works: a long session takes a moment. A placing of the person's is
        kept by what the word says and when (why holds that), so it stays with its word when the conversation is read
        again from further back and every number in it changes; and the words after it follow it as they would follow
        a counted one."""
        kid, folder = k['id'], k['folder'] or ''
        temp = self.temp(folder)
        with self.book.read() as c:  # (read whole and let go of: the deck writes to this file meanwhile, and would wait)
            placed = c.execute("SELECT seg, n, matter, why, at FROM went WHERE kept = ? AND how = 'said' ORDER BY seg, n", (kid,)).fetchall()
            lines = c.execute("SELECT seg, n, who, text, at FROM said WHERE kept = ? AND who IN ('user', 'tool') ORDER BY seg, n", (kid,)).fetchall()
        turns, at = [], k.get('made') or 0
        for r in lines:
            if r['who'] == 'user':
                at = r['at'] or at  # (a word with no time of its own, as Cursor's have: that of the word before it)
                turns.append({'seg': r['seg'], 'n': r['n'], 'at': at, 'said_at': r['at'], 'fp': fp(r['text']), 'hits': Counter()})
                for root in self.roots.in_text(r['text']):
                    turns[-1]['hits'][root] += 3
            elif turns:
                for root in self.roots.in_text(r['text'], '' if temp else folder):
                    turns[-1]['hits'][root] += 1
        said, taken = {}, set()
        for p in placed:  # (each placing finds its word again: at its number if that still says the same, else by what it says and when)
            same = lambda t: t['fp'] == p['why'] and (p['at'] is None or t['said_at'] is None or abs((t['said_at'] or 0) - p['at']) < 1)
            t = next((t for t in turns if (t['seg'], t['n']) == (p['seg'], p['n']) and (not p['why'] or same(t))), None) \
                or (p['why'] and next((t for t in turns if (t['seg'], t['n']) not in taken and same(t)), None)) or None
            if t:
                taken.add((t['seg'], t['n']))
                said[(t['seg'], t['n'])] = p['matter']
        home = None if temp else self.roots.of(folder)
        first = next((t['hits'].most_common(1)[0][0] for t in turns if t['hits']), None)
        last, rows = None, []
        for t in turns:
            seg, n, at, hits = t['seg'], t['n'], t['at'], t['hits']
            if (seg, n) in said:
                last = ('m', said[(seg, n)])
                rows.append((seg, n, at, last, 'said', t['fp']))
                continue
            if temp:  # (a session in a temporary folder is a trial: its words lead nowhere)
                rows.append((seg, n, at, None, 'none', ''))
                continue
            if hits:
                tgt, how, why = ('r', hits.most_common(1)[0][0]), 'steps', json.dumps({os.path.basename(p): v for p, v in hits.most_common(3)}, ensure_ascii=False)
            elif last:
                tgt, how, why = last, 'carry', ''
            elif home:
                tgt, how, why = ('r', home), 'home', ''
            elif first:
                tgt, how, why = ('r', first), 'lead', ''
            else:
                tgt, how, why = ('t', kid), 'talk', ''
            last = tgt
            rows.append((seg, n, at, tgt, how, why))
        return rows

    def _walk(self, c, k, traced):
        """Write down where a session's words went, as traced, in place of what was there: the matters they lead to
        are made here when new."""
        kid, mids, rows = k['id'], {}, []
        for seg, n, at, tgt, how, why in traced:
            if tgt is not None and tgt not in mids:
                mids[tgt] = tgt[1] if tgt[0] == 'm' else self._matter(c, 'repo', tgt[1], os.path.basename(tgt[1]), at) if tgt[0] == 'r' else self._matter(c, 'talk', kid, '', at)
            rows.append((kid, seg, n, mids[tgt] if tgt is not None else '', how, why, at))
        c.execute('DELETE FROM went WHERE kept = ?', (kid,))
        c.executemany('INSERT OR REPLACE INTO went (kept, seg, n, matter, how, why, at) VALUES (?, ?, ?, ?, ?, ?, ?)', rows)

    def index(self, force=False, now=None, wait=False, eager=False):
        """Bring the index up to what was said: the sessions whose record changed since they were last gone through.
        Returns how many were gone through. One at a time: a second caller meanwhile takes what is there, unless it
        WAITs. EAGER: also those gone through a moment ago (before words are sent somewhere by what the index says)."""
        now, n = now or time.time(), 0
        if not self.busy.acquire(blocking=force or wait):
            return 0
        try:
            self.roots.place(p['path'] for sp in self.book.spaces() for p in sp['places'])
            with self.book.read() as c:
                marks = {r['kept']: f"{r['m']}:{r['c']}" for r in c.execute('SELECT kept, MAX(seg * 1000000 + n) m, COUNT(*) c FROM said GROUP BY kept')}
                seen = {r['kept']: r['mark'] for r in c.execute('SELECT kept, mark FROM went_seen')}
                kept = {r['id']: dict(r) for r in c.execute('SELECT id, folder, title, made FROM kept')}
            rested = lambda k: time.time() - self.walked[k][0] >= min(30, self.walked[k][1] * WALK_REST) if k in self.walked else True
            todo = [k for k in marks if k in kept and (force or (seen.get(k) != marks[k] and (eager or rested(k))))]
            for kid in sorted(todo, key=lambda k: kept[k]['made']):  # (the oldest first: matters take their places in the order they began)
                t = time.time()
                traced = self._trace(kept[kid])
                with self.book.tx() as c:
                    self._walk(c, kept[kid], traced)
                    c.execute('INSERT OR REPLACE INTO went_seen (kept, mark, at) VALUES (?, ?, ?)', (kid, marks[kid], now))
                self.walked[kid] = (time.time(), time.time() - t)
                n += 1
            gone = [k for k in seen if k not in kept]
            if gone:
                with self.book.tx() as c:
                    for kid in gone:  # (a session dropped from the record: nothing of it is left to point at)
                        c.execute('DELETE FROM went WHERE kept = ?', (kid,))
                        c.execute('DELETE FROM went_seen WHERE kept = ?', (kid,))
        finally:
            self.busy.release()
        return n

    # ---------- the person's own changes ----------

    def real(self, rows, mid):
        """The matter a matter was merged into, in the end."""
        seen = set()
        while mid in rows and rows[mid]['into_'] and mid not in seen:
            seen.add(mid)
            mid = rows[mid]['into_']
        return mid

    def rows(self, c=None):
        if c is None:
            with self.book.read() as c:
                return self.rows(c)
        return {r['id']: dict(r) for r in c.execute('SELECT * FROM matters')}

    def set(self, mid, title=None, hidden=None, into=None, before=None):
        """Rename a matter, put it away or bring it back, merge it into another (into: '' takes it out again), or move it
        to stand before another. All of what is asked, or none of it."""
        with self.book.tx() as c:
            rows = self.rows(c)
            if mid not in rows:
                return False
            if into:  # (not into itself, and not into one that is, by any number of steps, merged into it)
                at, seen = into, set()
                while at in rows and at not in seen and at != mid:
                    seen.add(at)
                    at = rows[at]['into_']
                if into not in rows or at == mid:
                    return False
            if title is not None:
                t = clip(title, 80)
                c.execute('UPDATE matters SET title = ?, titled = ? WHERE id = ?', (t, 1 if t else 0, mid))
            if hidden is not None:
                c.execute('UPDATE matters SET hidden = ? WHERE id = ?', (time.time() if hidden else None, mid))
            if into is not None:
                c.execute('UPDATE matters SET into_ = ? WHERE id = ?', (into or None, mid))
            if before is not None and before in rows and before != mid:
                at = rows[before]['pos']
                c.execute('UPDATE matters SET pos = pos + 1 WHERE pos >= ?', (at,))
                c.execute('UPDATE matters SET pos = ? WHERE id = ?', (at, mid))
        return True

    def add(self, title, now=None):
        """A matter the person names themselves."""
        now = now or time.time()
        with self.book.tx() as c:
            return self._matter(c, 'hand', f'{now:.6f}-{os.urandom(4).hex()}', clip(title, 80), now) if clip(title, 80) else None  # (two made in one moment are two)

    def move(self, kept, seg, n, mid):
        """The person says where a word of theirs belongs (mid '': back to what counting says). The words after it in the
        session that only followed it go with it: the session is gone through again here and now, and no other
        going-through runs meanwhile (one that had read the old placing would write it back)."""
        with self.busy:
            with self.book.tx() as c:
                w = c.execute("SELECT at, text FROM said WHERE kept = ? AND seg = ? AND n = ? AND who = 'user'", (kept, seg, n)).fetchone()
                k = c.execute('SELECT id, folder, title, made FROM kept WHERE id = ?', (kept,)).fetchone()
                if not w or not k or (mid and not c.execute('SELECT 1 FROM matters WHERE id = ?', (mid,)).fetchone()):
                    return False
                if mid:  # (kept by what the word says and when: its number is only where it stands now)
                    c.execute("INSERT OR REPLACE INTO went (kept, seg, n, matter, how, why, at) VALUES (?, ?, ?, ?, 'said', ?, ?)", (kept, seg, n, mid, fp(w['text']), w['at']))
                else:
                    c.execute('DELETE FROM went WHERE kept = ? AND seg = ? AND n = ?', (kept, seg, n))
                c.execute('DELETE FROM went_seen WHERE kept = ?', (kept,))
            self.roots.place(p['path'] for sp in self.book.spaces() for p in sp['places'])
            traced = self._trace(dict(k))
            with self.book.tx() as c:
                self._walk(c, dict(k), traced)  # (its mark is left unset: the next look goes through it once more, with whatever was said since)
        self.walked.pop(kept, None)
        return True

    def idea_add(self, text, matter='', how='', now=None):
        """Something thrown in: kept as said, whole (one too long is refused: ValueError), with the matter it names if
        it names one."""
        text = str(text or '').strip()
        if not text:
            return None
        if len(text) > IDEA_MAX:
            raise ValueError('long')
        now = now or time.time()
        iid = 'i-' + hashlib.sha1(f'{now}\x1f{text}'.encode()).hexdigest()[:10]
        with self.book.tx() as c:
            if matter and not c.execute('SELECT 1 FROM matters WHERE id = ?', (matter,)).fetchone():
                matter, how = '', ''
            c.execute('INSERT OR IGNORE INTO ideas (id, text, at, matter, how) VALUES (?, ?, ?, ?, ?)', (iid, text, now, matter, how if matter else ''))
        return iid

    def idea_set(self, iid, state=None, matter=None, used=None):
        """An idea's fate: used (with what it became), dropped, open again; or the matter it belongs to."""
        with self.book.tx() as c:
            if not c.execute('SELECT 1 FROM ideas WHERE id = ?', (iid,)).fetchone():
                return False
            if state in ('open', 'used', 'dropped'):
                c.execute('UPDATE ideas SET state = ?, closed = ? WHERE id = ?', (state, None if state == 'open' else time.time(), iid))
            if used is not None:
                c.execute('UPDATE ideas SET used = ? WHERE id = ?', (clip(used, 200), iid))
            if matter is not None and (not matter or c.execute('SELECT 1 FROM matters WHERE id = ?', (matter,)).fetchone()):
                c.execute("UPDATE ideas SET matter = ?, how = ? WHERE id = ?", (matter, 'said' if matter else '', iid))
        return True

    def ideas(self, state='open', limit=200):
        with self.book.read() as c:
            q = 'SELECT * FROM ideas' + (' WHERE state = ?' if state else '') + ' ORDER BY at DESC LIMIT ?'
            return [dict(r) for r in c.execute(q, (state, limit) if state else (limit,))]

    def named(self, text, rows=None):
        """The one matter a text names by its title, or None: none named, or more than one."""
        rows = rows if rows is not None else self.rows()
        low, hits = str(text or '').lower(), set()
        for m in rows.values():
            t = (m['title'] or '').lower()
            if m['hidden'] or len(t) < 3:
                continue
            if re.search(r'(?<![a-z0-9_-])' + re.escape(t) + r'(?![a-z0-9_-])', low) if t.isascii() else t in low:
                hits.add(self.real(rows, m['id']))
        return hits.pop() if len(hits) == 1 else None

    def _named_at(self, low, rows):
        """As `named`, with where in the (lowered) words the name stands: (matter, start, end), or None: none named, or
        more than one. A matter merged into another is still named by the title it had."""
        hits = {}
        for m in rows.values():
            t = (m['title'] or '').lower()
            if m['hidden'] or len(t) < 3:
                continue
            if t.isascii():
                r = re.search(r'(?<![a-z0-9_-])' + re.escape(t) + r'(?![a-z0-9_-])', low)
                span = r.span() if r else None
            else:
                span = (low.find(t), low.find(t) + len(t)) if t in low else None
            if span:
                hits.setdefault(self.real(rows, m['id']), span)
        return (*hits.popitem(),) if len(hits) == 1 else None

    def _paged_at(self, low, rows):
        """Where in the (lowered) words the name of a page stands that one matter alone has: (matter, (start, end)), or
        None: none, or pages of more than one matter. What a matter built is often called by a name of its own, and
        the matter is meant by it (「flexproxy 的会话」: the session of the matter that has a page of that name)."""
        hits = {}
        for mid, names in self.pages_of(rows).items():
            for n in names:
                t = ' '.join(n.lower().split())
                if len(t) < 3:
                    continue
                if t.isascii():
                    r = re.search(r'(?<![a-z0-9_-])' + re.escape(t) + r'(?![a-z0-9_-])', low)
                    span = r.span() if r else None
                else:
                    span = (low.find(t), low.find(t) + len(t)) if t in low else None
                if span and (mid not in hits or span[1] - span[0] > hits[mid][1] - hits[mid][0]):
                    hits[mid] = span  # (the longest of a matter's names that stands there: 「quelea 控制台」 before 「控制台」)
        if hits:
            return (*hits.popitem(),) if len(hits) == 1 else None
        # (none as it stands: a name of Latin letters heard or typed a little wrong, 「flexyproxy」 for flexproxy, when
        # one word of what was said is near one such name and near no other, and is no matter's own name)
        names = {' '.join(n.lower().split()): mid for mid, ns in self.pages_of(rows).items() for n in ns if n.isascii() and len(n.strip()) >= 5}
        titles = {(m['title'] or '').lower() for m in rows.values()}
        near = sorted(((difflib.SequenceMatcher(None, w.group(), n).ratio(), n, w.span()) for w in re.finditer(r'[a-z0-9][a-z0-9_-]{4,}', low) if w.group() not in titles for n in names), reverse=True)
        if near and near[0][0] >= 0.84 and (len(near) < 2 or near[1][0] < 0.84 or names[near[1][1]] == names[near[0][1]]):
            return names[near[0][1]], near[0][2]
        return None

    def card_named(self, text, rows=None, own='', verb=False):
        """The card a few words name outright, with nothing else said: (card, matter, span), or None. Counted, not read.
        The words as they stand are a card's name (after a lead-in that only asks: "show me", 「打开」); or they are that
        once the one matter they name is taken out of them, whole, where it stands, and the card is one a matter has.
        Anything more in them, and they are words like any other.
        OWN: the matter the words are said to (on its own page, or picked): a card a matter has, named with no matter,
        is then that matter's. VERB: only words that ask to see it with a verb (「打开看板」, not 「看板」 alone, which
        said to a matter's agent may be an answer to it)."""
        low = ' '.join(str(text or '').lower().split())
        if not low or len(low) > 60:
            return None
        mine = lambda m: ('brief' if CARD_OF[m.group('word')][0] == 'review' and m.group('word') in ('简报', 'brief') else CARD_OF[m.group('word')][0], CARD_OF[m.group('word')][1])
        whole = card_match(CARD_RE, low)
        if whole:
            if verb and not (whole.group('verb') or whole.group('after')):
                return None
            card, span = CARD_OF[whole.group('word')]
            if own and mine(whole)[0] in MATTER_CARDS:
                return (mine(whole)[0], own, span)
            return None if CARDS.get(card) else (card, '', span)  # (a card that only a matter has, named with no matter: no page's name)
        rows = rows if rows is not None else self.rows()
        at = self._named_at(low, rows)
        rest = at and card_match(CARD_RE, ' '.join((low[:at[1][0]] + ' ' + low[at[1][1]:]).split()))
        if not at:  # (no matter named by its own name: one meant by the name of a page it alone has. Its product is the page itself, which page_named opens)
            at = self._paged_at(low, rows)
            rest = at and card_match(CARD_RE, ' '.join((low[:at[1][0]] + ' ' + low[at[1][1]:]).split()))
            if rest and mine(rest)[0] == 'product':
                return None
        if not rest or (verb and not (rest.group('verb') or rest.group('after'))):
            return None
        card, span = mine(rest)
        return (card, at[0], span) if card in MATTER_CARDS else None  # (a page that is no matter's, with a matter named beside it, is not a page's name alone)

    def pages_of(self, rows=None):
        """The pages that were given a name, by matter: {matter: [name, ...]}, in the order they were made. A matter
        merged into another: its pages are that one's."""
        rows = rows if rows is not None else self.rows()
        with self.book.read() as c:
            got = c.execute("SELECT matter, name FROM pages WHERE name != '' ORDER BY made, name").fetchall()
        out = {}
        for r in got:
            mid = self.real(rows, r['matter'])
            if mid in rows and not rows[mid]['hidden'] and r['name'] not in out.setdefault(mid, []):
                out[mid].append(r['name'])
        return out

    def page_named(self, text, rows=None, own='', verb=False):
        """The page of a matter a few words name outright, by the name it was given (「打开 quelea 的控制台」, 「把
        flexproxy 调出来」): (matter, name), or None. Counted as a card's name is: the whole of the words, with at most
        the one matter it is a page of named beside it. With no matter named, the name must be the page of one matter
        alone (OWN: of that matter, when it has one of the name), and the words must ask to see it with a verb: a
        page has the name a session gave it, which may be any word, and the word alone is no request. A name of Latin
        letters heard a little wrong (「打开 flexyproxy」 for flexproxy) is still that page, when the words ask with a
        verb and it is near no other. VERB: only words that ask with a verb count, a matter named or not."""
        low = ' '.join(str(text or '').lower().split())
        if not low or len(low) > 60:
            return None
        rows = rows if rows is not None else self.rows()
        by = {}  # (a name as it is said -> {matter: the name as it was given})
        for mid, names in self.pages_of(rows).items():
            for n in names:
                by.setdefault(' '.join(n.lower().split()), {}).setdefault(mid, n)
        if not by:
            return None
        rule = _pages_re(tuple(sorted(by)))

        def hit(words, only='', asking=verb):
            m = card_match(rule, words)
            asked = bool(m and (m.group('verb') or m.group('after')))
            name = m.group('word') if m else None
            if not m and not own:  # (no page's name as it stands: one heard a little wrong, where the words ask to see it. Not in words said to a matter itself: those are its agent's unless they are plainly a page)
                m = card_match(CARD_ANY, words)
                asked = bool(m and (m.group('verb') or m.group('after')))
                near = sorted(((difflib.SequenceMatcher(None, m.group('word'), n).ratio(), n) for n in by if n.isascii() and len(n) >= 5 and (not only or only in by[n])), reverse=True) if asked else []
                name = near[0][1] if near and near[0][0] >= 0.84 and (len(near) < 2 or near[1][0] < 0.84) else None
            if not name or (asking and not asked):
                return None
            of = by[name]
            return (only, of[only]) if only in of else None if only else next(iter(of.items())) if len(of) == 1 else None

        whole = hit(low, own, True) or (hit(low, '', True) if own else None)  # (said to a matter: its own page of the name first, then the page of the name wherever it is; the caller knows whose pages count)
        if whole:
            return whole
        at = self._named_at(low, rows)
        return hit(' '.join((low[:at[1][0]] + ' ' + low[at[1][1]:]).split()), at[0]) if at else None

    def of_kept(self, kid):
        """The matter a session's words go to now: where the last of them went. '' when none of them went to a matter."""
        with self.book.read() as c:
            r = c.execute("SELECT matter FROM went WHERE kept = ? AND matter != '' ORDER BY at DESC, seg DESC, n DESC LIMIT 1", (str(kid or ''),)).fetchone()
            rows = self.rows(c)
        mid = self.real(rows, r['matter']) if r else ''
        return mid if mid in rows else ''

    # ---------- what is read ----------

    def _titles(self, c, rows):
        """Each matter's name: the person's, else its repository's folder, else its session's title."""
        kept = {r['id']: r['title'] for r in c.execute('SELECT id, title FROM kept')}
        for m in rows.values():
            if not m['title'] and m['kind'] == 'talk':
                m['title'] = kept.get(m['key']) or ''
        return rows

    def _titles_now(self):
        with self.book.read() as c:
            return sorted(self._titles(c, self.rows(c)).values(), key=lambda m: m['pos'])

    def _scope(self, spaces, m, kept):
        """The workspace a matter is in: the one whose folder holds its repository, or its session's."""
        if m['kind'] == 'repo':
            best = ('', None)
            for sp in spaces:
                for p in sp['places']:
                    # (a workspace kept in …/game/workspace is what …/game is for: a repository beside it is its too)
                    base = p['path'].rstrip('/')
                    base = os.path.dirname(base) if os.path.basename(base).lower() == 'workspace' and os.path.dirname(base) not in ('/', self.roots.home) else base
                    if (m['key'] + '/').startswith(base + '/') and len(base) > len(best[0]):
                        best = (base, sp['id'])
            return best[1]
        return (kept.get(m['key']) or {}).get('space') if m['kind'] == 'talk' else None

    def gather(self, now=None, fresh=False):
        """Everything counted that the views are made of, in one reading: the matters with their names and workspaces,
        each session's matter (that of its last word), and each matter's words (how many, the last one's time).
        FRESH: with everything said up to now gone through first, whatever that takes."""
        now = now or time.time()
        self.index(now=now, wait=fresh, eager=fresh)
        spaces = self.book.spaces()
        with self.book.read() as c:
            rows = self._titles(c, self.rows(c))
            kept = {r['id']: dict(r) for r in c.execute('SELECT id, title, space, folder, kind, name, made, at, archived, state FROM kept')}
            at_of = {}
            # (one MAX and no other aggregate: SQLite then takes the other columns from the row that holds it)
            for r in c.execute("SELECT kept, matter, MAX(seg * 1000000 + n) m FROM went WHERE matter != '' GROUP BY kept"):
                at_of[r['kept']] = self.real(rows, r['matter'])
            spoke = {r['kept'] for r in c.execute('SELECT DISTINCT kept FROM went')}
            tally = {}
            for r in c.execute("SELECT matter, COUNT(*) n, MAX(at) at, MIN(at) since FROM went WHERE matter != '' GROUP BY matter"):
                t = tally.setdefault(self.real(rows, r['matter']), {'n': 0, 'at': 0, 'since': r['since'] or 0})
                t['n'], t['at'], t['since'] = t['n'] + r['n'], max(t['at'], r['at'] or 0), min(t['since'] or r['since'] or 0, r['since'] or 0)
            # (the last thing the person said in each: in the order said, so that of two in one second the later one is it)
            for r in c.execute("SELECT w.matter, s.text FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter != '' ORDER BY w.at, w.kept, w.seg, w.n"):
                t = tally.get(self.real(rows, r['matter']))
                if t:
                    t['last'] = r['text']
        for kid, k in kept.items():
            # (a session nothing was said in yet: the repository it was opened in, when that is a matter. Not one whose
            # words lead nowhere, a trial in a temporary folder: it works on no matter)
            if kid not in at_of and kid not in spoke and not self.temp(k['folder']):
                root = self.roots.of(k['folder'])
                mid = root and self.mid('repo', root)
                if mid in rows:
                    at_of[kid] = self.real(rows, mid)
        for m in rows.values():
            m['space'] = self._scope(spaces, m, kept)
        return {'rows': rows, 'kept': kept, 'of': at_of, 'tally': tally, 'spaces': spaces, 'now': now}

    @staticmethod
    def stand(sts):
        """How a matter stands, from how its sessions stand: stopped at the person, moving, just done, still."""
        return 'you' if 'prompt' in sts else 'go' if 'working' in sts else 'done' if 'unseen' in sts else 'idle'

    def parts(self, m, tasks, now=None, fresh=False):
        """A matter's way: its parts, each in one of five stages. Counted: the tasks kept for its repository (their status),
        its releases (tags) and what is done and not released (commits since the last tag). A task done before the
        last release went out with it; so did one done after it while no commit has been made since (it was closed
        once the release was out). A repository that never had a release only has what is done."""
        out, repo = [], None
        if m['kind'] == 'repo':
            repo = self.repo.of(m['key'], now, fresh)
            scope = self.key_of(m['key'])
            mine = [t for t in tasks if t.get('scope') == scope]
        else:
            mine = []
        # (what is done is not released only while the repository has commits since its last release)
        last = (repo['since_at'] or repo['tags'][0]['at']) if repo and repo['tags'] else 0
        unreleased = bool(repo and repo['since'] and repo['ahead'])
        for t in mine:
            st = t.get('status')
            if st == 'dropped' or t.get('archived') and st not in ('done',):
                continue
            stage = {'backlog': 'idea', 'todo': 'wait', 'waiting': 'wait', 'doing': 'doing'}.get(st) or ('done' if not last or (unreleased and (t.get('closed') or 0) > last) else 'out')
            out.append({'id': 't:' + t['id'], 'kind': 'task', 'stage': stage, 'title': t['title'], 'now': t.get('now') or '', 'next': t.get('next') or '',
                        'at': t.get('at'), 'made': t.get('made'), 'closed': t.get('closed'), 'nd': len(t.get('decisions') or []), 'nr': len(t.get('results') or []),
                        'sessions': [x.get('name') for x in t.get('sessions') or []]})
        if repo:
            for g in repo['tags'][:3]:
                out.append({'id': 'g:' + g['name'], 'kind': 'tag', 'stage': 'out', 'title': g['name'], 'now': g['text'], 'at': g['at']})
            if repo['ahead'] and repo['since']:
                out.append({'id': 'a:' + repo['since'], 'kind': 'ahead', 'stage': 'done', 'title': '', 'n': repo['ahead_n'], 'since': repo['since'],
                            'now': repo['ahead'][0]['text'], 'at': repo['ahead'][0]['at']})
        return out, repo

    def desk(self, live, tasks, now=None):
        """The desk: how things stand now, every matter at its place, and what the person said today with what became
        of each word. LIVE: {kept id: {st: working | prompt | unseen | idle | stopped, line, at, ask}} as the deck sees
        the sessions; TASKS: the tasks as amail keeps them."""
        now = now or time.time()
        g = self.gather(now)
        rows, kept, of = g['rows'], g['kept'], g['of']
        by = {}
        for kid, mid in of.items():
            if kid in kept and not kept[kid]['archived']:
                by.setdefault(mid, []).append(kid)
        with self.book.read() as c:  # (when each matter was last gone through with the person)
            syncs = {r['key'][5:]: float(r['value'] or 0) for r in c.execute("SELECT key, value FROM meta WHERE key LIKE 'sync:%'")}
        cards = []
        for m in sorted(rows.values(), key=lambda m: m['pos']):
            if m['into_'] or m['hidden']:
                continue
            ks, t = by.get(m['id'], []), g['tally'].get(m['id']) or {'n': 0, 'at': 0}
            if not ks and not t['n'] and m['kind'] != 'hand':
                continue
            lv = [(kid, live.get(kid) or {}) for kid in ks]
            st = self.stand({x.get('st') for _, x in lv})
            at = max([t['at']] + [x.get('at') or 0 for _, x in lv] + [m['made'] if m['kind'] == 'hand' else 0])
            lead = max(lv, key=lambda p: (p[1].get('st') in ('prompt', 'working', 'unseen'), p[1].get('at') or 0), default=(None, {}))
            ps, repo = self.parts(m, tasks, now) if (st != 'idle' or now - at < ACTIVE) else ([], None)
            bar = Counter(p['stage'] for p in ps if p['kind'] != 'tag')
            cards.append({'id': m['id'], 'kind': m['kind'], 'title': m['title'] or os.path.basename(m['key']), 'space': m['space'], 'st': st, 'at': at,
                          'active': st != 'idle' or now - at < ACTIVE, 'text': clip(lead[1].get('line') or '', 160), 'last': clip(t.get('last'), 160), 'lead': lead[0],
                          'words': t['n'], 'sessions': len(ks), 'bar': [[s, bar[s]] for s in STAGES if bar[s]], 'synced': syncs.get(m['id'], 0), 'said_at': t['at'], 'since': t.get('since') or 0,
                          'ships': bool(repo and repo['tags']), 'ahead': repo['ahead_n'] if repo else 0})
        since = day_start(now)
        words = self.words(since=since, limit=80, g=g, live=live)
        ideas = [i for i in self.ideas(state=None, limit=60) if i['at'] >= since]
        # (a question the record had nothing on stands as the step offered for it stands)
        asked = [{'ask': a['id'], 'text': clip(a['text'], 300), 'at': a['at'], 'matter': self.real(rows, a['matter']) if a['matter'] else '', 'how': 'judged',
                  'st': self.work_st(a) if a['next'] and a['state'] != 'answering' else {'answering': 'asking', 'answered': 'asked', 'failed': 'failed'}.get(a['state'], 'asked')} for a in self.asks(since, 'ask')]
        asked += [{'show': a['id'], 'text': clip(a['text'], 300), 'at': a['at'], 'matter': self.real(rows, a['matter']) if a['matter'] else '', 'how': 'judged', 'card': a['why'], 'st': 'shown',
                   **({'looked': a['looked']} if a.get('looked') else {})} for a in self.asks(since, 'show')]
        # (words read as being for a matter and not sent yet: a page closed meanwhile must not be where they end)
        asked += [{'held': a['id'], 'text': a['text'], 'at': a['at'], 'matter': self.real(rows, a['matter']) if a['matter'] else '', 'how': 'judged', 'why': a['why'], 'st': 'held', **({'looked': a['looked']} if a.get('looked') else {})}
                  for a in self.asks(0, 'say') if a['state'] == 'judged']
        # (words that fit no matter, being worked out or with their step named: one line each, and not a second one for the thought they were kept as)
        # (… nor a second one for the words they became in the session they were handed to: the sentence stands as those stand)
        work, by_idea = self.asks(since, 'work'), {i['id']: i for i in self.ideas(state=None, limit=400)}
        gone = {a['id']: self.became(a['next'], words) for a in work}
        words = [w for w in words if not any(w is x for x in gone.values())]
        asked += [{'work': a['id'], 'text': clip(a['text'], 300), 'at': a['at'], 'matter': self.real(rows, (a['next'] or {}).get('matter') or a['matter']) if ((a['next'] or {}).get('matter') or a['matter']) else '', 'how': 'judged',
                   'st': self.work_st(a, gone[a['id']], by_idea.get((a['next'] or {}).get('idea')))} for a in work]
        mine = {(a['next'] or {}).get('idea') for a in work} - {'', None}
        today = sorted(words + asked + [{'idea': i['id'], 'text': clip(i['text'], 300), 'at': i['at'], 'matter': self.real(rows, i['matter']) if i['matter'] else '',
                                         'how': i['how'], 'st': 'idea' if i['state'] == 'open' else i['state'], 'used': i['used']} for i in ideas if i['id'] not in mine], key=lambda w: -(w['at'] or 0))
        # (decided without the person since yesterday: the tasks' own notes of decisions, by an agent)
        decided, scope_of = [], {self.key_of(m['key']): m['id'] for m in rows.values() if m['kind'] == 'repo'}
        for t in tasks:
            mid = scope_of.get(t.get('scope'))
            for d in t.get('decisions') or []:
                if d.get('by') != 'user' and (d.get('at') or 0) >= now - 86400 and d.get('what'):
                    decided.append({'what': clip(d['what'], 200), 'topic': clip(d.get('topic'), 40), 'why': clip(d.get('why'), 200), 'at': d.get('at'), 'task': t['id'],
                                    'matter': self.real(rows, mid) if mid else '', 'in': t.get('title') or ''})
        decided.sort(key=lambda d: -(d['at'] or 0))
        asks = [{'kept': kid, 'matter': of.get(kid, ''), 'title': kept[kid]['title'] or kept[kid]['name'], 'ask': clip((live.get(kid) or {}).get('ask'), 240)}
                for kid in kept if (live.get(kid) or {}).get('st') == 'prompt' and not kept[kid]['archived']]
        fresh = sorted(({'kept': kid, 'matter': of.get(kid, ''), 'title': kept[kid]['title'] or kept[kid]['name'], 'at': (live.get(kid) or {}).get('replied') or 0,
                         'line': clip((live.get(kid) or {}).get('line'), 200)} for kid in kept if (live.get(kid) or {}).get('st') == 'unseen' and not kept[kid]['archived']),
                       key=lambda x: -x['at'])
        with self.book.read() as c:
            spoke = c.execute("SELECT MAX(at) m FROM said WHERE who = 'user'").fetchone()['m'] or 0
        return {'now': now, 'spoke': spoke, 'cards': cards, 'today': today, 'decided': decided[:8], 'decided_n': len(decided), 'asks': asks, 'fresh': fresh[:12], 'fresh_n': len(fresh),
                'spaces': [{'id': sp['id'], 'name': sp['name']} for sp in g['spaces'] if not sp.get('archived')],
                'ideas': len(self.ideas(limit=500)),
                # (every matter with a repository, quiet ones too: where a team can be put)
                'repos': sorted(({'id': m['id'], 'title': m['title'] or os.path.basename(m['key'])} for m in self.rows().values()
                                 if m['kind'] == 'repo' and not m['hidden'] and not m['into_']), key=lambda x: x['title'].lower())}

    def words(self, since=0, until=None, matter=None, limit=200, g=None, live=None):
        """The person's words, the newest first, each with where it went and what became of it: st 'go' (being worked on
        now), 'done' (its turn ended on an answer; steps: with how many steps), 'on' (work was under way on it when the
        next word came), 'cut' (the last word of its session, work began and no answer ended it: broken off), 'with'
        (another word followed before anything came: taken together with the next), 'none' (nothing came)."""
        g, live = g or self.gather(), live or {}
        rows, kept = g['rows'], g['kept']
        mine = [mid for mid in rows if self.real(rows, mid) == matter] if matter else None
        q = "SELECT w.kept, w.seg, w.n, w.matter, w.how, w.why, s.text, w.at FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter != ''"
        args = []
        if since:
            q, args = q + ' AND w.at >= ?', args + [since]
        if until:
            q, args = q + ' AND w.at < ?', args + [until]
        if mine is not None:
            q, args = q + f" AND w.matter IN ({','.join('?' * len(mine))})", args + mine
        out = []
        with self.book.read() as c:
            got = c.execute(q + ' ORDER BY w.at DESC, w.kept, w.seg DESC, w.n DESC LIMIT ?', (*args, limit)).fetchall()
            for r in got:
                # (what came after it in its session, up to the next word of the person)
                nxt = c.execute("SELECT seg, n FROM said WHERE kept = ? AND who = 'user' AND (seg > ? OR (seg = ? AND n > ?)) ORDER BY seg, n LIMIT 1", (r['kept'], r['seg'], r['seg'], r['n'])).fetchone()
                end = (nxt['seg'], nxt['n']) if nxt else (10 ** 9, 0)
                span = ('kept = ? AND (seg > ? OR (seg = ? AND n > ?)) AND (seg < ? OR (seg = ? AND n < ?))', (r['kept'], r['seg'], r['seg'], r['n'], end[0], end[0], end[1]))
                t = c.execute(f"SELECT SUM(who = 'assistant') a, SUM(who = 'tool') t FROM said WHERE {span[0]}", span[1]).fetchone()
                tail = c.execute(f"SELECT who FROM said WHERE {span[0]} AND who IN ('assistant', 'tool') ORDER BY seg DESC, n DESC LIMIT 1", span[1]).fetchone()
                lv = live.get(r['kept']) or {}
                # (its turn ended on an answer: done. It ended on a step: with another word after it, the work went on
                # under that word or was stopped by it, which the record does not tell apart ('on'); as the last word of
                # its session and nobody at work, it was broken off)
                st = 'go' if not nxt and lv.get('st') in ('working', 'prompt') else 'done' if tail and tail['who'] == 'assistant' else ('on' if nxt else 'cut') if tail else 'with' if nxt else 'none'
                k = kept.get(r['kept']) or {}
                out.append({'kept': r['kept'], 'seg': r['seg'], 'n': r['n'], 'text': clip(r['text'], 300), 'at': r['at'], 'matter': self.real(rows, r['matter']),
                            'how': r['how'], 'why': r['why'] if r['how'] == 'steps' else '', 'st': st, 'steps': t['t'] or 0, 'says': t['a'] or 0, 'session': k.get('title') or k.get('name') or '',
                            'last': nxt is None})
        return out

    def turn(self, kept, seg, n, limit=400):
        """The original of a turn: the person's word and everything up to their next one, as it is in the record."""
        with self.book.read() as c:
            w = c.execute("SELECT * FROM said WHERE kept = ? AND seg = ? AND n = ? AND who = 'user'", (kept, seg, n)).fetchone()
            if not w:
                return None
            nxt = c.execute("SELECT seg, n FROM said WHERE kept = ? AND who = 'user' AND (seg > ? OR (seg = ? AND n > ?)) ORDER BY seg, n LIMIT 1", (kept, seg, seg, n)).fetchone()
            end = (nxt['seg'], nxt['n']) if nxt else (10 ** 9, 0)
            rows = c.execute('SELECT who, text, at, seg, n FROM said WHERE kept = ? AND (seg > ? OR (seg = ? AND n > ?)) AND (seg < ? OR (seg = ? AND n < ?)) ORDER BY seg, n LIMIT ?',
                             (kept, seg, seg, n, end[0], end[0], end[1], limit + 1)).fetchall()
            k = c.execute('SELECT title, name, kind FROM kept WHERE id = ?', (kept,)).fetchone()
            went = c.execute('SELECT matter, how, why FROM went WHERE kept = ? AND seg = ? AND n = ?', (kept, seg, n)).fetchone()
        return {'kept': kept, 'seg': seg, 'n': n, 'text': w['text'], 'at': w['at'], 'session': (k['title'] or k['name']) if k else '', 'agent': k['kind'] if k else '',
                'went': {'matter': went['matter'], 'how': went['how'], 'why': went['why'] if went['how'] == 'steps' else ''} if went else None, 'more': len(rows) > limit,
                'items': [{'who': r['who'], 'text': r['text'] if r['who'] != 'tool' else clip(r['text'], 400), 'at': r['at']} for r in rows[:limit]]}

    def view(self, mid, live, tasks, now=None, fresh=False):
        """A matter opened: what it is, its way by stage, what is settled and what is open, the person's words in it and
        the sessions that work on it. Every row is a thread end the page can pull further (turn, part, commit)."""
        now = now or time.time()
        g = self.gather(now, fresh)
        rows = g['rows']
        mid = self.real(rows, mid)
        m = rows.get(mid)
        if not m:
            return None
        ks = [kid for kid, x in g['of'].items() if x == mid and kid in g['kept']]
        lv = {kid: live.get(kid) or {} for kid in ks}
        ps, repo = self.parts(m, tasks, now)
        scope = self.key_of(m['key']) if m['kind'] == 'repo' else None
        mine = [t for t in tasks if scope and t.get('scope') == scope]
        settled = sorted(({'what': clip(d.get('what'), 300), 'topic': clip(d.get('topic'), 40), 'why': clip(d.get('why'), 300), 'by': 'you' if d.get('by') == 'user' else 'agent',
                           'at': d.get('at'), 'task': t['id'], 'in': t.get('title') or ''} for t in mine for d in t.get('decisions') or [] if d.get('what')), key=lambda d: -(d['at'] or 0))
        t = g['tally'].get(mid) or {'n': 0, 'at': 0, 'since': 0}
        sessions = sorted(({'kept': kid, 'title': g['kept'][kid]['title'] or g['kept'][kid]['name'], 'agent': g['kept'][kid]['kind'], 'st': lv[kid].get('st') or 'stopped',
                            'at': max(g['kept'][kid]['at'] or 0, lv[kid].get('at') or 0), 'archived': bool(g['kept'][kid]['archived']), 'line': clip(lv[kid].get('line'), 200),
                            'ask': clip(lv[kid].get('ask'), 240)} for kid in ks), key=lambda s: -s['at'])
        st = self.stand({s['st'] for s in sessions if not s['archived']})
        merged = [{'id': x['id'], 'title': x['title'] or os.path.basename(x['key'])} for x in rows.values() if x['into_'] and self.real(rows, x['id']) == mid]
        return {'id': mid, 'kind': m['kind'], 'title': m['title'] or os.path.basename(m['key']), 'titled': bool(m['titled']), 'space': m['space'], 'folder': m['key'] if m['kind'] == 'repo' else '',
                'st': st, 'words': t['n'], 'since': t['since'], 'at': max([t['at']] + [s['at'] for s in sessions]), 'hidden': bool(m['hidden']), 'merged': merged,
                'synced': float(self.book.meta(f'sync:{mid}') or 0),
                'parts': sorted(ps, key=lambda p: -(p.get('at') or 0)), 'ships': bool(repo and repo['tags']), 'branch': repo['branch'] if repo else '',
                'ahead': repo['ahead'] if repo else [], 'since_tag': (repo or {}).get('since') or '',
                'settled': settled[:80], 'open': [p for p in ps if p['kind'] == 'task' and p['stage'] in ('wait', 'doing')],
                'said': self.words(matter=mid, limit=40, g=g, live=live), 'sessions': sessions,
                'ideas': [i for i in self.ideas() if i['matter'] and self.real(rows, i['matter']) == mid]}

    def part(self, mid, pid, tasks, now=None):
        """A part pulled open: the words that led to it, what was made, and who worked on it. For a task: its sessions
        (those it names), the person's words in them while it was open, its results and decisions. For a release: the
        commits it added. For what is not released: the commits since the last release."""
        g = self.gather(now)
        rows = g['rows']
        m = rows.get(self.real(rows, mid))
        if not m:
            return None
        kind, _, key = pid.partition(':')
        if kind == 't':
            t = next((t for t in tasks if t['id'] == key), None)
            if not t:
                return None
            with self.book.read() as c:
                by_conv = {r['conv']: r['kept'] for r in c.execute('SELECT kept, conv FROM segs')}
                by_name = {r['name']: r['id'] for r in c.execute('SELECT id, name FROM kept ORDER BY at')}
            ks = set()
            for x in t.get('sessions') or []:
                # (a task names a session by its conversation, as 'claude:<id>'; by its name only when it knows no
                # conversation of it: a name is handed on to another session, a conversation is not)
                conv = str(x.get('sid') or '').split(':', 1)[-1]
                kid = by_conv.get(conv) if conv else by_name.get(x.get('name'))
                if kid:
                    ks.add(kid)
            lo, hi = (t.get('made') or 0) - 3600, (t.get('closed') or g['now']) + 600
            said = [w for w in self.words(since=lo, until=hi, limit=400, g=g) if w['kept'] in ks][:60]
            return {'id': pid, 'kind': 'task', 'title': t['title'], 'status': t.get('status'), 'now': t.get('now') or '', 'next': t.get('next') or '',
                    'made': t.get('made'), 'closed': t.get('closed'), 'said': said, 'results': [clip(r, 300) for r in t.get('results') or []],
                    'decisions': [{'what': clip(d.get('what'), 300), 'topic': clip(d.get('topic'), 40), 'by': 'you' if d.get('by') == 'user' else 'agent', 'at': d.get('at')} for d in t.get('decisions') or []],
                    'sessions': [{'kept': kid, 'title': g['kept'][kid]['title'] or g['kept'][kid]['name'], 'agent': g['kept'][kid]['kind']} for kid in ks if kid in g['kept']]}
        if m['kind'] != 'repo':
            return None
        repo = self.repo.of(m['key'], now)
        if kind == 'a':
            return {'id': pid, 'kind': 'ahead', 'since': repo.get('since') or '', 'commits': repo['ahead']}
        if kind == 'g':
            if key not in [t['name'] for t in repo['tags']]:  # (only a tag the repository was found to have, by a plain name)
                return None
            prev, commits = self.repo.release(m['key'], key)
            return {'id': pid, 'kind': 'tag', 'title': key, 'since': prev, 'commits': commits}
        return None

    def commit(self, mid, h):
        rows = self.rows()
        m = rows.get(self.real(rows, mid))
        return self.repo.show(m['key'], h) if m and m['kind'] == 'repo' else None

    # ---------- the bot: what was said at the line and named no matter ----------

    def ask_add(self, text, kind, matter='', why='', state='judged', now=None, looked=None):
        """LOOKED: what the bot looked at before it decided, and what it said to the person ({steps: [{tool, arg}], note})."""
        now = now or time.time()
        aid = 'a-' + hashlib.sha1(f'{now}\x1f{text}'.encode()).hexdigest()[:10]
        with self.book.tx() as c:
            c.execute('INSERT OR REPLACE INTO asks (id, text, at, kind, matter, why, state, looked) VALUES (?, ?, ?, ?, ?, ?, ?, ?)',
                      (aid, str(text)[:IDEA_MAX], now, kind, matter or '', clip(why, 120), state, json.dumps(looked, ensure_ascii=False) if looked else ''))
        return aid

    @staticmethod
    def looked_read(raw):
        """What the bot looked at for some words, as it was kept: {steps: [{tool, arg}], note}, or None."""
        try:
            v = json.loads(raw or 'null')
        except (ValueError, TypeError):
            return None
        if not isinstance(v, dict):
            return None
        steps = [{'tool': clip(x.get('tool'), 20), 'arg': clip(x.get('arg'), 80)} for x in v.get('steps') or [] if isinstance(x, dict) and isinstance(x.get('tool'), str)][:12]
        return {'steps': steps, 'note': clip(v.get('note'), 300) if isinstance(v.get('note'), str) else ''}

    def ask_set(self, aid, state, final=None, answer=None, sources=None, frm=('judged', 'sending', 'answering'), kind=None, blocks=None, next=None):
        """What became of it: taken from one of the states FRM only (and of KIND, when named), in one step, so that two
        who try the same thing do not both do it. One that has its end keeps it."""
        with self.book.tx() as c:
            q = f"UPDATE asks SET state = ?, final = COALESCE(?, final), answer = COALESCE(?, answer), sources = COALESCE(?, sources), blocks = COALESCE(?, blocks), next = COALESCE(?, next), done = ? WHERE id = ? AND state IN ({','.join('?' * len(frm))})"
            args = [state, final, answer, json.dumps(sources, ensure_ascii=False) if sources is not None else None, json.dumps(blocks, ensure_ascii=False) if blocks is not None else None,
                    json.dumps(next, ensure_ascii=False) if next is not None else None, None if state in ('judged', 'sending', 'answering') else time.time(), aid, *frm]
            if kind:
                q, args = q + ' AND kind = ?', args + [kind]
            return c.execute(q, args).rowcount > 0

    def ask_claim(self, aid):
        """Take judged words in hand to send or keep them: only once, and only while nothing was done with them."""
        return self.ask_set(aid, 'sending', frm=('judged',), kind='say')

    def settle(self):
        """At the deck's start: nothing is answering or sending any more. A question whose answer was being written
        when the deck stopped has none; words taken in hand and not sent are judged words again."""
        with self.book.tx() as c:
            c.execute("UPDATE asks SET state = 'failed', answer = 'interrupted', done = ? WHERE kind = 'ask' AND state = 'answering'", (time.time(),))
            # (words being worked out when the deck stopped: not worked out, and the step still theirs to take; a step taken in hand and not carried out is open again)
            for r in c.execute("SELECT id, text, matter, kind, state, next FROM asks WHERE kind IN ('work', 'ask') AND (state = 'answering' OR next LIKE '%\"going\"%')").fetchall():
                nx = self.next_read(r['next'])
                if r['kind'] == 'work' and r['state'] == 'answering':
                    c.execute("UPDATE asks SET state = 'failed', answer = 'interrupted', next = ?, done = ? WHERE id = ?", (json.dumps(self.next_of(None, r['text'], r['matter']), ensure_ascii=False), time.time(), r['id']))
                elif nx and nx['state'] == 'going':  # (whether the words went before the deck stopped is not known: the step is the person's again, and says so)
                    c.execute('UPDATE asks SET next = ? WHERE id = ?', (json.dumps({**nx, 'state': 'open', 'maybe': nx.get('taken') or time.time()}, ensure_ascii=False), r['id']))
            c.execute("UPDATE asks SET state = 'judged' WHERE kind = 'say' AND state = 'sending'")
            c.execute("UPDATE notes SET state = 'open' WHERE state = 'sending'")  # (remarks taken in hand and never told: open again)

    def ask(self, aid):
        with self.book.read() as c:
            r = c.execute('SELECT * FROM asks WHERE id = ?', (aid,)).fetchone()
        if not r:
            return None
        try:  # (what is kept is read as what comes from a model is: a row written by another version is no reason for the page to fail)
            sources = [x for x in json.loads(r['sources'] or '[]') if isinstance(x, dict) and isinstance(x.get('id'), str)]
            blocks = self.blocks_read(json.loads(r['blocks'] or '[]'), {x['id'] for x in sources})
        except (ValueError, TypeError):
            sources, blocks = [], []
        try:  # (what was found in the record for these words, before a model read it: the page shows the looking as it goes)
            found = [x for x in json.loads(r['found'] or '[]') if isinstance(x, dict) and isinstance(x.get('id'), str)][:FOUND_MAX]
        except (ValueError, TypeError):
            found = []
        return {**dict(r), 'sources': sources, 'blocks': blocks, 'found': found, 'next': self.next_read(r['next']), 'went': self.went_read(r['went']), 'looked': self.looked_read(r['looked'])}

    def ask_found(self, aid, src):
        """What the record was found to hold for these words, kept while they are still being read: the pieces handed to
        the model, each as a source is kept. It stays beside what the answer then names as used."""
        with self.book.tx() as c:
            return c.execute("UPDATE asks SET found = ? WHERE id = ? AND state = 'answering'", (json.dumps(list(src)[:FOUND_MAX], ensure_ascii=False), aid)).rowcount > 0

    def asks(self, since=0, kind=None, limit=100):
        with self.book.read() as c:
            q, args = 'SELECT id, text, at, kind, matter, why, state, final, done, next, went, looked FROM asks WHERE at >= ?', [since]
            if kind:
                q, args = q + ' AND kind = ?', args + [kind]
            return [{**dict(r), 'next': self.next_read(r['next']), 'went': self.went_read(r['went']), 'looked': self.looked_read(r['looked'])}
                    for r in c.execute(q + ' ORDER BY at DESC LIMIT ?', (*args, limit))]

    # ---------- the step that carries out words that fit no matter, and where words went ----------

    @staticmethod
    def work_st(a, word=None, idea=None):
        """How words that fit no matter stand, in a word: being worked out, their step waiting on the person, handed on
        (and then as the WORD they became in the session stands), kept as a thought (and then as that IDEA stands: it
        may have been used or dropped elsewhere since), dropped, or not worked out."""
        nx = a.get('next') or {}
        if a['state'] == 'answering':
            return 'asking'
        if nx.get('state') == 'done' and word and word.get('st') in ('go', 'done', 'cut', 'none'):
            return word['st']
        if nx.get('state') in ('kept', 'dropped') and idea:
            return {'open': 'idea', 'used': 'used', 'dropped': 'dropped'}.get(idea.get('state'), 'idea')
        return {'open': 'next', 'going': 'go', 'done': 'handed', 'kept': 'idea', 'dropped': 'dropped'}.get(nx.get('state'), 'failed' if a['state'] == 'failed' else 'asked' if a['kind'] == 'ask' else 'idea')

    @staticmethod
    def became(nx, words):
        """The word in a session that a step's words became once handed on: said in that session, the same words, at
        the handing on or after it; of several, the first. None when it is not among WORDS (yet)."""
        if not nx or nx.get('state') != 'done' or not nx.get('kept'):
            return None
        same = lambda t: re.sub(r'\s+', ' ', str(t or '')).strip()[:200]
        want, at = same(nx.get('prompt')), (nx.get('at') or 0) - 30
        got = [w for w in words if w.get('kept') == nx['kept'] and same(w.get('text')) == want and (w.get('at') or 0) >= at]
        return min(got, key=lambda w: w.get('at') or 0) if got else None

    @staticmethod
    def _plain(v, n):
        return clip(str(v if isinstance(v, (str, int, float)) and not isinstance(v, bool) else '').encode('utf-8', 'ignore').decode('utf-8'), n)

    def next_of(self, nx, text, matter='', ids=None):
        """The step as it is kept: what a model named (NX), made sure of. One that cannot be read is the offer to begin on
        the words as they were said: an offer does nothing until the person takes it."""
        nx = nx if isinstance(nx, dict) else {}
        do = nx.get('do') if nx.get('do') in NEXT_DO else 'start'
        mid = nx.get('matter') if isinstance(nx.get('matter'), str) and (ids is None or nx.get('matter') in ids) else ''
        if nx.get('do') not in NEXT_DO:
            mid = matter if ids is None or matter in ids else ''
        if do == 'say' and not mid:
            do = 'start'
        prompt = str(nx.get('prompt') if isinstance(nx.get('prompt'), str) else '').encode('utf-8', 'ignore').decode('utf-8').strip()[:READ_MAX * 2]
        out = {'do': do, 'matter': mid, 'prompt': '' if do == 'keep' else (prompt or str(text).strip()[:READ_MAX * 2]), 'why': self._plain(nx.get('why'), 120), 'state': 'kept' if do == 'keep' else 'open'}
        return {**out, **self._team_of(nx)} if do == 'team' else out

    @staticmethod
    def _team_of(nx):
        """What a team's step carries beyond the goal: a head count (1 to 8; the usual when none or nonsense is named) and
        the check every merge must pass (one line; empty when not known)."""
        n = nx.get('n')
        n = n if isinstance(n, int) and not isinstance(n, bool) and TEAM_N[0] <= n <= TEAM_N[1] else min(TEAM_N[1], n) if isinstance(n, int) and not isinstance(n, bool) and n > TEAM_N[1] else TEAM_N[2]
        check = nx.get('check') if isinstance(nx.get('check'), str) else ''
        check = check.strip() if '\n' not in check.strip() and len(check.strip()) <= 1000 else ''
        out = {'n': n, 'check': check}
        if isinstance(nx.get('team'), str) and re.fullmatch(r't-[0-9a-f]{8}', nx['team']):  # (the team it became, once sent)
            out['team'] = nx['team']
        return out

    def next_read(self, raw):
        try:
            nx = json.loads(raw) if raw else None
        except (ValueError, TypeError):
            return None
        if not isinstance(nx, dict) or nx.get('do') not in NEXT_DO or nx.get('state') not in NEXT_STATES:
            return None
        return {'do': nx['do'], 'matter': self._plain(nx.get('matter'), 60), 'prompt': str(nx.get('prompt') or '') if isinstance(nx.get('prompt'), str) else '', 'why': self._plain(nx.get('why'), 120),
                'state': nx['state'], 'idea': self._plain(nx.get('idea'), 40), **self.went_read(nx),
                **{k: nx[k] for k in ('taken', 'maybe', 'at') if isinstance(nx.get(k), (int, float)) and not isinstance(nx.get(k), bool) and nx[k] > 0},
                **(self._team_of(nx) if nx['do'] == 'team' else {})}

    def went_read(self, raw):
        """Where words went: the session that got them, how, and when. {} when they went nowhere yet."""
        try:
            w = (json.loads(raw) if raw else None) if isinstance(raw, str) else raw
        except (ValueError, TypeError):
            return {}
        if not isinstance(w, dict) or not isinstance(w.get('kept'), str) or not w.get('kept'):
            return {}
        return {'kept': self._plain(w['kept'], 60), 'session': self._plain(w.get('session'), 120), 'how': 'start' if w.get('how') == 'start' else 'type',
                'at': w['at'] if isinstance(w.get('at'), (int, float)) and not isinstance(w.get('at'), bool) else 0}

    def ask_went(self, aid, r, now=None):
        """Kept with judged words once they are sent: the session they went to."""
        w = self.went_read({**(r if isinstance(r, dict) else {}), 'at': now or time.time()})
        if w:
            with self.book.tx() as c:
                c.execute('UPDATE asks SET went = ? WHERE id = ?', (json.dumps(w, ensure_ascii=False), aid))
        return w

    def next_take(self, aid, now=None):
        """Take the step in hand to carry it out or to settle it: once, and only while it is not carried out. The step
        as it was, or None. One that has been in hand for ten minutes was never put down (what became of it could not
        be written): it is the person's again, and says that its words may have gone."""
        now = now or time.time()
        with self.book.tx() as c:
            r = c.execute("SELECT next FROM asks WHERE id = ? AND kind IN ('work', 'ask') AND state IN ('answered', 'failed')", (aid,)).fetchone()
            nx = self.next_read(r['next']) if r else None
            if nx and nx['state'] == 'going' and now - nx.get('taken', now) > 600:
                nx = {**nx, 'state': 'open', 'maybe': nx['taken']}
            if not nx or nx['state'] not in ('open', 'kept', 'dropped'):
                return None
            c.execute('UPDATE asks SET next = ? WHERE id = ?', (json.dumps({**nx, 'state': 'going', 'taken': now}, ensure_ascii=False), aid))
            return nx

    def next_set(self, aid, nx, **change):
        """What became of the step taken in hand (NX as it was taken): only one in hand is changed."""
        with self.book.tx() as c:
            r = c.execute('SELECT next FROM asks WHERE id = ?', (aid,)).fetchone()
            cur = self.next_read(r['next']) if r else None
            if not cur or cur['state'] != 'going':
                return False
            c.execute('UPDATE asks SET next = ? WHERE id = ?', (json.dumps({**nx, **change}, ensure_ascii=False), aid))
            return True

    def work_read(self, reply, src, text, matter, ids, material=None):
        """What a model worked out of words that fit no matter: what they connect to (text, sources, blocks, as an answer
        is read) and the step that carries them out."""
        j = self._json(reply, 200000)
        answer, used, blocks = self.answer_read(reply, src, material)
        return answer, used, blocks, self.next_of((j or {}).get('next'), text, matter, ids)

    def learned(self, rows, n=8):
        """Where the person's judged words went in the end, the ones they changed first: what the next judging is told.
        [(the words, the matter's id, its name, state)]: by its id, since two matters can have one name."""
        with self.book.read() as c:
            got = c.execute("SELECT text, state, final FROM asks WHERE kind = 'say' AND state IN ('sent', 'changed', 'kept') ORDER BY (state != 'sent') DESC, at DESC LIMIT ?", (n,)).fetchall()
        out = []
        for r in got:
            mid = self.real(rows, r['final']) if r['final'] and r['state'] != 'kept' else ''
            out.append((clip(r['text'], 140), mid, (rows.get(mid) or {}).get('title') or '', r['state']))
        return out

    def learned_text(self):
        """Where the person's earlier words went in the end, one line each, as a model reading new words is told."""
        by = {m['id']: m for m in self._titles_now()}
        return '\n'.join(f"- <<<{t}>>> -> {f'matter {mid} ({name})' if mid else 'kept as an idea'}{' (the person changed it to this)' if st == 'changed' else ''}" for t, mid, name, st in self.learned(by))

    def judge_prompt(self, text, cards, now=None):
        pages = self.pages_of()
        lines = [f"{c['id']} | {c['title']} | {c['st']} | {clip(c.get('last') or c.get('text'), 90)} | {', '.join(pages.get(c['id']) or []) or '-'}" for c in cards]
        return JUDGE.format(matters='\n'.join(lines) or '(none yet)', examples=self.learned_text() or '(none yet)', text=str(text)[:READ_MAX])

    @staticmethod
    def _json(reply, most=40000):
        """The first JSON object in a model's reply, or None. A reply is read no further than its first MOST characters
        and tried from no more than its first forty braces: a reply that is nothing but braces costs no time."""
        s = str(reply or '')[:most]
        i, tries = s.find('{'), 0
        while i >= 0 and tries < 40:
            tries += 1
            depth, quote, esc_ = 0, False, False
            for j in range(i, len(s)):
                ch = s[j]
                if quote:
                    if esc_:
                        esc_ = False
                    elif ch == '\\':
                        esc_ = True
                    elif ch == '"':
                        quote = False
                elif ch == '"':
                    quote = True
                elif ch == '{':
                    depth += 1
                elif ch == '}':
                    depth -= 1
                    if not depth:
                        try:
                            v = json.loads(s[i:j + 1])
                            if isinstance(v, dict):
                                return v
                        except ValueError:
                            pass
                        break
            i = s.find('{', i + 1)
        return None

    def judge_read(self, reply, ids, pages=None, offered=None):
        """A judging as it may be acted on: a matter is named only by an id that was in the list, and without one words
        are never 'say'. A page is named only by a name the matter's pages have (PAGES: {matter: [name]}). OFFERED (an
        agent that looked things up): what its look-ups said of where products can be seen; an address for the product
        is taken only when it stands there as it was given (an address of the web or this machine, or a page built in
        the folder, "file:<path>"), and what the agent says to the person (a note) is kept."""
        j = self._json(reply) or {}
        kind = j.get('kind') if j.get('kind') in ('show', 'say', 'ask', 'idea') else 'idea'
        matter = j.get('matter') if isinstance(j.get('matter'), str) and j.get('matter') in ids else ''
        if kind == 'say' and not matter:
            kind = 'idea'
        card = j.get('card') if isinstance(j.get('card'), str) and j.get('card') in CARDS else ''
        if kind == 'show' and (not card or (CARDS[card] and not matter)):
            kind = 'ask'  # (asked to be shown something no card is for: the nearest thing is to answer from the record)
        terms = [clip(t, 40) for t in (j.get('terms') if isinstance(j.get('terms'), list) else []) if isinstance(t, str) and len(t.strip()) >= 2][:4]
        days = j.get('days') if isinstance(j.get('days'), (int, float)) and not isinstance(j.get('days'), bool) else 7
        if kind == 'show' and card not in MATTER_CARDS:
            matter = ''  # (a page that is no matter's is nobody's: it is not said to be the one the reading named beside it)
        said = ' '.join(j.get('page').lower().split()) if isinstance(j.get('page'), str) else ''
        page = next((n for n in (pages or {}).get(matter) or [] if ' '.join(n.lower().split()) == said), '') if kind == 'show' and card == 'product' and said else ''
        url = j.get('url').strip() if isinstance(j.get('url'), str) else ''
        if not (kind == 'show' and card == 'product' and matter and not page and offered is not None and url and url in offered
                and (self.web_address(url) or re.fullmatch(r'file:[\w.\-/ ()（）]{1,200}', url) and '..' not in url)):
            url = ''
        note = clip(j.get('note'), 300) if offered is not None and isinstance(j.get('note'), str) else ''
        return {'kind': kind, 'matter': matter, 'why': clip(j.get('why') if isinstance(j.get('why'), str) else '', 120), 'terms': terms, 'days': int(min(90, max(1, days))),
                **({'note': note} if note else {}),
                **({'card': card, 'span': j.get('span') if j.get('span') in ('day', 'week', 'month') else 'day', 'page': page, **({'url': url} if url else {})} if kind == 'show' else {})}

    def material(self, terms, days, matter, tasks, now=None, room=14000):
        """What a question is answered from, read from the record: where its words occur in what was said (each turn
        once, the part of it around the words), the reports of the days asked about, the tasks of the matter in
        question (else those that moved last), with what they made. Returns (the text for the model, the sources:
        [{id, kind, label, …}]): each piece carries a mark the answer names, and what it takes to open the original.
        No more than ROOM characters in all, marks and labels counted."""
        now = now or time.time()
        g = self.gather(now)
        rows, kept = g['rows'], g['kept']
        title = lambda mid: (rows.get(mid) or {}).get('title') or os.path.basename((rows.get(mid) or {}).get('key') or '') or ''
        day = lambda t: time.strftime('%Y-%m-%d %H:%M', time.localtime(t)) if t else '?'
        src, out, used = [], [], 0

        def add(kind, ref, label, body):
            nonlocal used
            body = str(body).strip()
            piece = f'[S{len(src) + 1}] {label}\n{body}'
            if not body or used + len(piece) + 2 > room:
                return False
            src.append({'id': f'S{len(src) + 1}', 'kind': kind, 'label': clip(label, 140), **ref})
            out.append(piece)
            used += len(piece) + 2
            return True

        def around(text, term, width=700):
            """The part of a long text the words stand in."""
            text = ' '.join(str(text or '').split())
            i = text.lower().find(term.lower())
            if len(text) <= width or i < 0:
                return clip(text, width)
            a = max(0, min(i - width // 3, len(text) - width))
            return ('…' if a else '') + text[a:a + width] + ('…' if a + width < len(text) else '')
        seen = set()
        for term in terms:
            took = 0
            for hit in self.book.find(term, limit=60):  # (many of them may be one turn's: each turn counts once, eight turns a term)
                if took >= 8:
                    break
                if (hit.get('at') or now) < now - days * 86400 or hit['who'] not in ('user', 'assistant'):
                    continue
                with self.book.read() as c:  # (the word of the person that began the turn it stands in: what the source opens)
                    w = c.execute("SELECT seg, n, text FROM said WHERE kept = ? AND who = 'user' AND (seg < ? OR (seg = ? AND n <= ?)) ORDER BY seg DESC, n DESC LIMIT 1",
                                  (hit['kept'], hit['seg'], hit['seg'], hit['n'])).fetchone()
                    m = c.execute('SELECT matter FROM went WHERE kept = ? AND seg = ? AND n = ?', (hit['kept'], w['seg'], w['n'])).fetchone() if w else None
                if not w or (hit['kept'], w['seg'], w['n'], hit['who']) in seen:
                    continue
                seen.add((hit['kept'], w['seg'], w['n'], hit['who']))
                mid = self.real(rows, m['matter']) if m and m['matter'] else ''
                k = kept.get(hit['kept']) or {}
                who = 'the person said' if hit['who'] == 'user' else 'the agent answered'
                body = around(hit['text'], term) + (f'\n(in answer to: {clip(w["text"], 200)})' if hit['who'] == 'assistant' else '')
                took += add('turn', {'kept': hit['kept'], 'seg': w['seg'], 'n': w['n'], 'matter': mid, 'at': hit.get('at'), 'who': hit['who'], 'of': title(mid), 'session': k.get('title') or k.get('name') or ''},
                            f"{day(hit.get('at'))} · {title(mid) or '—'} · {k.get('title') or k.get('name') or ''} · {who}", body)
        for i in range(min(days, 31)):  # (the reports of the days asked about, the latest first, while there is room)
            key = time.strftime('%Y-%m-%d', time.localtime(day_start(now) - i * 86400 + 3600))
            r = self.book.review('day', key)
            try:
                b = json.loads(r['body']) if r and r.get('body') else None
            except ValueError:
                b = None
            if not isinstance(b, dict):
                continue
            rows_ = lambda k: [x for x in (b.get(k) or []) if isinstance(x, dict)]
            lines = [str(b.get('headline') or '')]
            lines += [f"- did ({w.get('project') or ''}): {w.get('thing') or ''}: {'; '.join(map(str, w.get('did') or []))} ({w.get('state') or ''})" for w in rows_('work')]
            lines += [f"- not finished: {o.get('what') or ''}; next: {o.get('next') or ''}" for o in rows_('open')]
            lines += [f"- problem: {x.get('what') or ''}; cause: {x.get('cause') or '?'}; {'solved' if x.get('fixed') else 'not solved'}" for x in rows_('problems')]
            lines += [f"- lesson: {x.get('what') or ''}" for x in rows_('lessons')]
            if used + 200 > room or not add('review', {'span': 'day', 'key': key}, f'the report of {key}', '\n'.join(l for l in lines if l.strip())[:2400]):
                break
        scope = self.key_of(rows[matter]['key']) if matter in rows and rows[matter]['kind'] == 'repo' else None
        mine = [t for t in tasks if (t.get('scope') == scope if scope else True) and t.get('status') != 'dropped']
        of = {self.key_of(m['key']): m['id'] for m in rows.values() if m['kind'] == 'repo'}
        for t in sorted(mine, key=lambda t: -(t.get('at') or 0))[:10 if scope else 8]:
            ds = [f"{'the person' if d.get('by') == 'user' else 'the agent'} decided: {clip(d.get('what'), 160)}" for d in (t.get('decisions') or [])[-3:] if isinstance(d, dict)]
            made = [f'made: {clip(x, 160)}' for x in (t.get('results') or [])[-3:]]
            body = '\n'.join(x for x in (f"status: {t.get('status')}", f"now: {clip(t.get('now'), 300)}" if t.get('now') else '', f"next: {clip(t.get('next'), 200)}" if t.get('next') else '', *ds, *made) if x)
            mid = self.real(rows, of.get(t.get('scope'), '')) if of.get(t.get('scope')) else ''
            add('task', {'task': t['id'], 'matter': mid, 'of': title(mid) or t.get('scope_name') or '', 'title': clip(t.get('title'), 100), 'at': t.get('at')},
                f"task · {title(mid) or t.get('scope_name') or ''} · {clip(t.get('title'), 100)} (last change {day(t.get('at'))})", body)
        return '\n\n'.join(out), src

    @staticmethod
    def blocks_read(blocks, ids=(), text=None):
        """The blocks an answer carries, as the page may show them: only the kinds there are templates for, every entry
        text of a fitting length, a source's mark only when it is one that was handed in; what is empty is left out. A
        page to open is a whole http(s) address, and, when the TEXT a model was given is at hand, one that stands in
        it: an address is found in the record, not made up."""
        # (text as it can be kept and shown: a number is its figures, nought too; half a character is no character)
        s = lambda v, n: clip(str(v).encode('utf-8', 'ignore').decode('utf-8'), n) if isinstance(v, (str, int, float)) and not isinstance(v, bool) else ''
        mark = lambda v: v if isinstance(v, str) and v in ids else ''
        rows = lambda v, n: [x for x in (v if isinstance(v, list) else [])[:n * 2] if isinstance(x, (dict, list))][:n]
        out = []
        for b in (blocks if isinstance(blocks, list) else [])[:BLOCK_MAX * 3]:
            if not isinstance(b, dict):
                continue
            kind, title = b.get('kind'), s(b.get('title'), 80)
            if kind == 'numbers':
                items = [{'label': s(x.get('label'), 40), 'value': s(x.get('value'), 24), 'note': s(x.get('note'), 80)} for x in rows(b.get('items'), 6) if isinstance(x, dict)]
                items = [x for x in items if x['label'] and x['value']]
                got = items and {'kind': kind, 'items': items}
            elif kind == 'table':
                cols = [s(c, 40) for c in (b.get('columns') if isinstance(b.get('columns'), list) else [])[:6]]
                body = [[s(c, 200) for c in r[:len(cols)]] + [''] * (len(cols) - len(r)) for r in rows(b.get('rows'), 20) if isinstance(r, list)]
                body = [r for r in body if any(r)]
                got = len(cols) >= 2 and all(cols) and body and {'kind': kind, 'title': title, 'columns': cols, 'rows': body}
            elif kind in ('timeline', 'list'):
                items = [{'when': s(x.get('when'), 24) if kind == 'timeline' else '', 'text': s(x.get('text'), 300), 'note': s(x.get('note'), 160), 's': mark(x.get('s'))} for x in rows(b.get('items'), 20) if isinstance(x, dict)]
                items = [x for x in items if x['text'] and (kind == 'list' or x['when'])]
                got = items and {'kind': kind, 'title': title, 'items': items}
            elif kind == 'choices':
                opts = list(dict.fromkeys(o for o in (s(o, 160) for o in (b.get('options') if isinstance(b.get('options'), list) else [])[:40]) if o))[:4]
                got = opts and {'kind': kind, 'question': s(b.get('question'), 160), 'options': opts}  # (one next question that is plainly the one to ask is a choice too)
            elif kind == 'page':
                url = b.get('url') if isinstance(b.get('url'), str) else ''
                # (an address that stands in the text by itself, as it is written there: not a part of a longer one, not one
                # that is only named inside another, and without the full stop or bracket that follows it in a sentence)
                there = None if text is None else {re.split('[，。；：！？、（）【】「」『』《》“”‘’]', m.group(0))[0].rstrip('.,;:!?)]}>') for m in WEB.finditer(text)}  # (in a Chinese sentence an address ends where its punctuation begins)
                got = (bool(WEB.fullmatch(url)) and (there is None or url in there) and not any(o['kind'] == 'page' for o in out)
                       and {'kind': kind, 'title': title, 'url': url})
            else:
                got = None
            if got and len(out) < BLOCK_MAX:
                out.append(got)
        return out

    def answer_read(self, reply, src, material=None):
        """An answer as the page shows it: its text, the sources it names (those that were handed to it), and the blocks
        it carries."""
        j = self._json(reply, 200000)  # (an answer with full blocks is long)
        if j is None and str(reply or '').lstrip().startswith('{'):
            raise ValueError('the answer came as something that could not be read')  # (not shown as it came: braces and quotes are no answer)
        text = (j.get('answer') if j and isinstance(j.get('answer'), str) else str(reply or '').strip()).encode('utf-8', 'ignore').decode('utf-8')
        used = (j or {}).get('used')
        blocks = self.blocks_read((j or {}).get('blocks'), {x['id'] for x in src}, material)
        marks = set(re.findall(r'\[(S\d{1,3})\]', text)) | {u for u in (used if isinstance(used, list) else []) if isinstance(u, str)} \
            | {x['s'] for b in blocks for x in b.get('items') or [] if x.get('s')}
        return text[:12000], [x for x in src if x['id'] in marks], blocks

    # ---------- a matter's product, where it is a page, and what the person remarks on it ----------

    @staticmethod
    def page_name(name):
        """A page's name as it is kept: one line of at most forty characters, or None for what is no name (not text,
        longer, or with what a line does not hold). '' is the name of the page that was given none."""
        if name is None:
            return ''
        if not isinstance(name, str):
            return None
        n = ' '.join(name.split())
        return None if len(n) > PAGE_NAME_MAX or any(ord(ch) < 32 or ord(ch) == 127 or 0xD800 <= ord(ch) <= 0xDFFF or ch in '<>"`\\' for ch in n) else n

    @staticmethod
    def _name_key(name):
        """What two names of a page are the same by: letters of either case and width, and spaces however many."""
        return ' '.join(unicodedata.normalize('NFKC', str(name)).casefold().split())

    @staticmethod
    def web_address(url):
        """A whole http or https address a browser takes, of some host, with no name and password in it: it (as it
        is kept and shown), or None."""
        if not isinstance(url, str):
            return None
        url = url.strip()
        try:
            url.encode('utf-8')
            u = urllib.parse.urlsplit(url)
            u.port  # (a port that is none is no address a browser takes)
        except (ValueError, UnicodeError):
            return None
        return url if WEB.fullmatch(url) and u.scheme in ('http', 'https') and u.hostname and not u.username and not u.password else None

    def _pages(self, c, rows, mid):
        """The pages of a matter and of those merged into it, its own first, as they were made: (all of them, {name
        as it is told apart: the one that has it})."""
        family = [mid] + [m for m in rows if m != mid and self.real(rows, m) == mid]
        got = [dict(r) for r in c.execute(f"SELECT * FROM pages WHERE matter IN ({','.join('?' * len(family))}) ORDER BY (matter = ?) DESC, made, name", (*family, mid))]
        have = {}
        for r in got:
            have.setdefault(self._name_key(r['name']), r)
        return got, have

    def product_set(self, mid, url, name='', was=None, by='', now=None, ask=False):
        """A page of a matter's product given, by its name ('' for the one with no name), or taken away (no address):
        whether it was. The address: see `web_address`.
        WAS (the person changes a page that is there, by the name it had): its name, its address, or both; refused
        when that page is gone, or when another page has the new name or the new address.
        With no WAS, the person gives a page: a name is one page's (said again with another address, the page is now
        there), and an address is one page's (given another name, that page has it now, unless the name is another's).
        BY (a session shows a page): it adds pages and moves its own and other sessions'. What the person gave it does
        not change: their page keeps its address and the name they gave it (one of theirs with no name may be given
        one), and a page shown under a name of theirs is kept beside it under a name of its own. ASK: the address is out
        on the web, and is not to be loaded until the person says so."""
        rows = self.rows()
        mid, changing = self.real(rows, mid), was is not None
        name, was = self.page_name(name), self.page_name(was) if changing else None
        if mid not in rows or not isinstance(url, str) or name is None or (changing and was is None):
            return False
        url = url.strip()
        if url and self.web_address(url) is None:
            return False
        by, now, key = ''.join(ch for ch in str(by or '') if ord(ch) >= 32 and not 0xD800 <= ord(ch) <= 0xDFFF)[:80], now or time.time(), self._name_key
        same_row = lambda a, b: bool(a and b) and (a['matter'], a['name']) == (b['matter'], b['name'])
        try:
            with self.book.tx() as c:
                got, have = self._pages(c, rows, mid)
                put = lambda r, **f: c.execute('UPDATE pages SET name = ?, url = ?, at = ?, by = ?, ask = ? WHERE matter = ? AND name = ?',
                                               (f.get('name', r['name']), f.get('url', r['url']), now, f.get('by', r['by']), f.get('ask', r['ask']), r['matter'], r['name']))
                old = have.get(key(was)) if changing else None
                if changing and not old:
                    return False  # (the page that was to be changed is there no more: nothing else is touched in its place)
                if not url:
                    gone = old if changing else have.get(key(name))
                    if gone:
                        c.execute('DELETE FROM pages WHERE matter = ? AND name = ?', (gone['matter'], gone['name']))
                    return True
                bare = lambda x: x[:-1] if x.endswith('/') and x.count('/') == 3 else x  # (http://host:port and http://host:port/ are one address)
                same, named = next((r for r in got if bare(r['url']) == bare(url)), None), have.get(key(name))
                if changing:
                    if (named and not same_row(named, old)) or (same and not same_row(same, old)):
                        return False  # (another page has the name, or the address)
                    put(old, name=name, url=url, by='', ask=0)
                    return True
                if by and same:  # (a session shows an address that is a page already: shown again; one with no name may be given one)
                    put(same, **({'name': name} if name and not same['name'] and not named else {}))
                    return True
                if by and named and not named['by']:  # (… under a name the person gave another page: kept beside it, under a name of its own)
                    name = next((n for n in (f'{name} {i}' for i in range(2, 10)) if len(n) <= PAGE_NAME_MAX and key(n) not in have), None)
                    if name is None:
                        return False
                    named = None
                if not by and same:  # (the person gives an address that is a page already: it is theirs now, by the name they say)
                    if name and key(same['name']) != key(name) and named:
                        return False
                    put(same, by='', ask=0, **({'name': name} if name else {}))
                    return True
                if named:  # (the page of that name is now there)
                    put(named, name=name, url=url, by=by, ask=1 if by and ask else 0)
                    return True
                if len(got) >= PAGES_MAX:
                    return False
                c.execute('INSERT INTO pages (matter, name, url, made, at, by, ask) VALUES (?, ?, ?, ?, ?, ?, ?)', (mid, name, url, now, now, by, 1 if by and ask else 0))
        except sqlite3.IntegrityError:  # (two at once gave one name: the second is not taken)
            return False
        return True

    def product_ok(self, mid, name):
        """The person says a page a session put there, of an address out on the web, may be opened: whether there is
        such a page."""
        rows = self.rows()
        mid, name = self.real(rows, mid), self.page_name(name)
        if mid not in rows or name is None:
            return False
        with self.book.tx() as c:
            r = self._pages(c, rows, mid)[1].get(self._name_key(name))
            if r:
                c.execute('UPDATE pages SET ask = 0 WHERE matter = ? AND name = ?', (r['matter'], r['name']))
        return bool(r)

    def product(self, mid):
        """A matter's product and what was remarked on it: {id, title, pages: [{name, url, at, by, ask}] (as they
        were made; those of matters merged into it with them), page (the name of the one last given or shown), url
        (its address, '' with none), repo, notes: [...]}, the notes the newest first, those dropped left out."""
        rows = self.rows()
        mid = self.real(rows, mid)
        m = rows.get(mid)
        if not m:
            return None
        with self.book.read() as c:
            pages = [{'name': r['name'], 'url': r['url'], 'at': r['at'], 'by': r['by'], 'ask': bool(r['ask'])} for r in sorted(self._pages(c, rows, mid)[1].values(), key=lambda r: (r['made'], r['name']))]
            # (those still to be dealt with first: what was dealt with long ago does not push them off the page)
            notes = [dict(r) for r in c.execute("SELECT * FROM notes WHERE matter = ? AND state != 'dropped' ORDER BY (state IN ('open', 'sending')) DESC, at DESC LIMIT 300", (mid,))]
            for n in notes:
                n['state'] = 'open' if n['state'] == 'sending' else n['state']  # (in hand this moment: still open, as far as the page is told)
        cur = max(enumerate(pages), key=lambda x: (x[1]['at'], x[0]))[1] if pages else None  # (two given at one moment: the later made)
        return {'id': mid, 'title': m['title'] or os.path.basename(m['key']), 'pages': pages, 'page': cur['name'] if cur else '', 'url': cur['url'] if cur else '', 'repo': m['kind'] == 'repo', 'notes': notes}

    def note_add(self, mid, text, url='', x=None, y=None, w=None, h=None, now=None):
        """A remark on a matter's product, at a spot of what was in view or on the whole: its id, or None. One too long is
        refused (ValueError), not cut short."""
        rows = self.rows()
        mid, text = self.real(rows, mid), str(text or '').strip()
        if mid not in rows or not text:
            return None
        if len(text) > NOTE_MAX:
            raise ValueError('long')
        part = lambda v: float(v) if isinstance(v, (int, float)) and not isinstance(v, bool) and 0 <= v <= 1 else None
        size = lambda v: int(v) if isinstance(v, (int, float)) and not isinstance(v, bool) and 0 < v <= 20000 else None
        x, y = part(x), part(y)
        if x is None or y is None:
            x = y = None
        now = now or time.time()
        nid = 'n-' + hashlib.sha1(f'{now}\x1f{os.urandom(4).hex()}'.encode()).hexdigest()[:10]
        with self.book.tx() as c:
            c.execute('INSERT INTO notes (id, matter, url, x, y, w, h, text, at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)',
                      (nid, mid, str(url) if WEB.fullmatch(str(url or '')) else '', x, y, size(w), size(h), text, now))
        return nid

    def note_set(self, mid, nid, state):
        """A remark of a matter dropped, or one that was dropped taken up again: whether it was. Nothing else is set
        this way: one that went to a session or became a task stays what it is."""
        rows = self.rows()
        mid, frm = self.real(rows, mid), {'dropped': 'open', 'open': 'dropped'}.get(state)
        if mid not in rows or not frm or not isinstance(nid, str):
            return False
        with self.book.tx() as c:
            return c.execute('UPDATE notes SET state = ?, done = ? WHERE id = ? AND matter = ? AND state = ?', (state, None if state == 'open' else time.time(), nid, mid, frm)).rowcount > 0

    def notes_take(self, mid, nids):
        """The open remarks named, of one matter, taken in hand to be told or kept as tasks: (the matter as it now is,
        the remarks the oldest first, the words for its session). Taken once: asked for again, by another page or
        after a failure that was no failure, they are not there to take. Where a remark was put is said as parts of
        what was in view: the page inside cannot be read from here."""
        rows = self.rows()
        mid = self.real(rows, mid)
        want = list(dict.fromkeys(n for n in nids if isinstance(n, str))) if isinstance(nids, list) else []
        if mid not in rows or not want:
            return mid, [], ''
        with self.book.tx() as c:
            notes = [dict(r) for r in c.execute(f"SELECT * FROM notes WHERE matter = ? AND state = 'open' AND id IN ({','.join('?' * len(want))}) ORDER BY at", (mid, *want))]
            for n in notes:
                c.execute("UPDATE notes SET state = 'sending' WHERE id = ? AND state = 'open'", (n['id'],))
        if not notes:
            return mid, [], ''
        where = lambda n: '' if n['x'] is None else f" [at {round(n['x'] * 100)}% from the left, {round(n['y'] * 100)}% from the top of a view {n['w'] or '?'}x{n['h'] or '?'}]"
        urls = list(dict.fromkeys(n['url'] for n in notes if n['url']))
        head = f"Remarks on the product as it is shown at {urls[0]}" if len(urls) == 1 else 'Remarks on the product'
        page = lambda n: f" ({n['url']})" if len(urls) > 1 and n['url'] else ''
        lines = [f"{i}.{where(n)}{page(n)} {n['text']}" for i, n in enumerate(notes, 1)]
        return mid, notes, head + (':\n' if len(notes) > 1 else ': ') + ('\n'.join(lines) if len(notes) > 1 else lines[0][3:])

    def notes_went(self, nids, state):
        """What became of remarks that were taken in hand: sent, task, or open again (they did not go)."""
        if state not in ('sent', 'task', 'open'):
            return 0
        with self.book.tx() as c:
            return sum(c.execute("UPDATE notes SET state = ?, done = ? WHERE id = ? AND state = 'sending'", (state, None if state == 'open' else time.time(), n)).rowcount for n in nids)

    # ---------- a sync on a matter: what happened, what was thrown in, a check of the person's picture, what is open ----------

    def _checks(self, m, ps, repo, mine, lv, now):
        """A few questions on how a matter stands, each with the answer the record gives: asked of the person at a sync,
        so that only where their picture differs is told. Each is asked only where the record has one answer: whether
        what is done was released (where the main branch stands on a release), who decided what was decided lately
        (where the record names one side for it), which part is still open (of three that read differently), whether
        a session waits on them."""
        qs = []
        if repo and repo['since']:
            qs.append({'kind': 'release', 'tag': repo['since'], 'n': repo['ahead_n'], 'options': ['released', 'unreleased', 'unsure'], 'truth': 'unreleased' if repo['ahead_n'] else 'released'})
        decs = sorted(((d['at'], t, d) for t in mine for d in t.get('decisions') or [] if isinstance(d, dict) and d.get('what') and d.get('by') in ('user', 'agent')
                       and isinstance(d.get('at'), (int, float)) and now - 14 * 86400 <= d['at'] <= now), key=lambda x: -x[0])
        sides = {}  # (a thing the record has as decided by both is no question: either answer would be told wrong)
        for _, t, d in decs:
            sides.setdefault(fp(d['what']), set()).add(d['by'])
        for by in ('agent', 'user'):  # (the latest one decided for them, and the latest they decided themselves)
            hit = next((x for x in decs if x[2]['by'] == by and len(sides[fp(x[2]['what'])]) == 1), None)
            if hit:
                qs.append({'kind': 'decided', 'what': clip(hit[2]['what'], 200), 'fp': fp(hit[2]['what']), 'task': hit[1]['id'], 'options': ['you', 'agent', 'none'], 'truth': 'you' if by == 'user' else 'agent'})
        tasks_ = [p for p in ps if p['kind'] == 'task']
        open_ = sorted((p for p in tasks_ if p['stage'] in ('wait', 'doing')), key=lambda p: -(p.get('at') or 0))
        done = sorted((p for p in tasks_ if p['stage'] in ('done', 'out') and (p.get('closed') or 0) >= now - 30 * 86400), key=lambda p: -(p.get('closed') or 0))
        if open_:
            reads = lambda p: ' '.join(str(p['title']).casefold().split())
            taken, others = {reads(p) for p in open_}, []  # (a done part that reads as an open one does is no choice: to the eye it is open)
            for p in done:
                if reads(p) not in taken and len(others) < 2:
                    taken.add(reads(p))
                    others.append(p)
            if len(others) == 2:
                opts = sorted([open_[0], *others], key=lambda p: hashlib.sha1(p['id'].encode()).hexdigest())  # (in an order that is no hint, and the same each time)
                qs.append({'kind': 'open', 'options': [p['id'] for p in opts], 'titles': {p['id']: clip(p['title'], 120) for p in opts}, 'truth': open_[0]['id']})
        if lv:
            qs.append({'kind': 'waiting', 'options': ['yes', 'no'], 'truth': 'yes' if any(x.get('st') == 'prompt' for x in lv.values()) else 'no'})
        return [{'id': f'q{i}', **q} for i, q in enumerate(qs)]

    @staticmethod
    def _still(q, ps, repo, mine, lv):
        """Whether a question asked a while ago still has the answer it had then: the record has not moved under it."""
        if q['kind'] == 'release':
            return bool(repo and repo['since'] == q['tag'] and ('unreleased' if repo['ahead_n'] else 'released') == q['truth'])
        if q['kind'] == 'decided':
            t = next((t for t in mine if t['id'] == q['task']), None)
            by = {d.get('by') for d in (t or {}).get('decisions') or [] if isinstance(d, dict) and d.get('what') and fp(d['what']) == q['fp']}
            return by == {'user' if q['truth'] == 'you' else 'agent'}
        if q['kind'] == 'open':
            st = {p['id']: p['stage'] for p in ps if p['kind'] == 'task'}
            return all(st.get(o) in (('wait', 'doing') if o == q['truth'] else ('done', 'out')) for o in q['options'])
        return q['truth'] == ('yes' if any(x.get('st') == 'prompt' for x in lv.values()) else 'no')

    def _stand(self, mid, live, tasks, now):
        """A matter as a sync reads it, read now: (its id, its row, its parts, its repository, its tasks, its sessions)."""
        g = self.gather(now)
        rows = g['rows']
        mid = self.real(rows, mid)
        m = rows.get(mid)
        if not m:
            return None
        ks = [kid for kid, x in g['of'].items() if x == mid and kid in g['kept'] and not g['kept'][kid]['archived']]
        ps, repo = self.parts(m, tasks, now, fresh=True)
        scope = self.key_of(m['key']) if m['kind'] == 'repo' else None
        return g, mid, m, ps, repo, [t for t in tasks if scope and t.get('scope') == scope], {kid: live.get(kid) or {} for kid in ks}

    def _asked(self, mid, cid, last, make, now):
        """The check a sync shows: the one the page has (by its id); else the one answered since the matter was last
        gone through (answered once: a page opened again shows how it went); else, for a page whose own is gone, the
        one that waits (two pages come to share one); else a new one in place of any that waits."""
        with self.book.tx() as c:
            row = c.execute('SELECT * FROM checks WHERE id = ? AND matter = ?', (cid, mid)).fetchone() if cid else None
            row = row or c.execute('SELECT * FROM checks WHERE matter = ? AND done IS NOT NULL AND at > ? ORDER BY done DESC LIMIT 1', (mid, last)).fetchone()
            if not row and cid:
                row = c.execute('SELECT * FROM checks WHERE matter = ? AND done IS NULL AND at > ? ORDER BY at DESC LIMIT 1', (mid, last)).fetchone()
            if row:
                return row['id'], json.loads(row['qs']), json.loads(row['result']) if row['result'] else None
            c.execute('DELETE FROM checks WHERE done IS NULL AND (matter = ? OR at < ?)', (mid, now - 86400))
            c.execute('DELETE FROM checks WHERE done IS NOT NULL AND id NOT IN (SELECT id FROM checks WHERE done IS NOT NULL ORDER BY done DESC LIMIT 300)')
            qs = make()
            if not qs:
                return '', [], None
            cid = os.urandom(6).hex()
            c.execute('INSERT INTO checks (id, matter, at, qs) VALUES (?, ?, ?, ?)', (cid, mid, now, json.dumps(qs, ensure_ascii=False)))
            return cid, qs, None

    def sync(self, mid, live, tasks, now=None, check=''):
        """A matter gone through with the person: what happened since they last went through it (their words, the
        commits, the releases, the parts that moved, what was decided: each as a count of all there is and a list of
        the latest), what they threw in for it, the questions of the check (without what the record answers), and what
        is open. What has a time to the second (commits, tags) is taken up to the second before this one, so that the
        next sync, which begins at this one's time, neither misses nor repeats any."""
        now = now or time.time()
        got = self._stand(mid, live, tasks, now)
        if not got:
            return None
        g, mid, m, ps, repo, mine, lv = got
        rows = g['rows']
        last = float(self.book.meta(f'sync:{mid}') or 0)
        since = last or now - 7 * 86400
        a, b = int(since), int(now)
        mids = [x for x in rows if self.real(rows, x) == mid]
        marks = ','.join('?' * len(mids))
        with self.book.read() as c:
            said_n = c.execute(f"SELECT COUNT(*) FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter IN ({marks}) AND w.at > ? AND w.at <= ?", (*mids, since, now)).fetchone()[0]
            ideas = [dict(r) for r in c.execute(f"SELECT * FROM ideas WHERE (matter IN ({marks}) AND (state = 'open' OR at > ? OR closed > ?)) OR (matter = '' AND state = 'open' AND at > ?) ORDER BY at DESC", (*mids, since, since, since))]
        said = [w for w in self.words(since=since, matter=mid, limit=14, g=g, live=live) if since < w['at'] <= now][:12]
        decided = sorted(({'what': clip(d.get('what'), 300), 'by': {'user': 'you', 'agent': 'agent'}.get(d.get('by'), ''), 'at': d['at'], 'task': t['id'], 'in': clip(t.get('title'), 120)}
                          for t in mine for d in t.get('decisions') or [] if isinstance(d, dict) and d.get('what') and isinstance(d.get('at'), (int, float)) and since < d['at'] <= now), key=lambda d: -d['at'])
        moved = sorted(({'id': p['id'], 'title': p['title'], 'stage': p['stage'], 'now': clip(p.get('now'), 200), 'at': p['at']} for p in ps if p['kind'] == 'task' and isinstance(p.get('at'), (int, float)) and since < p['at'] <= now), key=lambda p: -p['at'])
        commits, commits_n, commits_more = self.repo.since(m['key'], a, b) if repo and repo['there'] else ([], 0, False)
        tags = [t for t in (self.repo.tags(m['key'], 300) if repo and repo['there'] else []) if a <= t['at'] < b]
        cid, qs, result = self._asked(mid, check if isinstance(check, str) and re.fullmatch(r'[0-9a-f]{12}', check) else '', last, lambda: self._checks(m, ps, repo, mine, lv, now), now)
        return {'id': mid, 'title': m['title'] or os.path.basename(m['key']), 'last': last, 'since': since, 'now': now,
                'said': said, 'said_n': said_n, 'commits': commits, 'commits_n': commits_n, 'commits_more': commits_more, 'tags': tags[:12], 'tags_n': len(tags),
                'moved': moved[:30], 'moved_n': len(moved), 'decided': decided[:30], 'decided_n': len(decided),
                'ideas': [{k: i[k] for k in ('id', 'text', 'at', 'matter', 'state', 'used')} for i in ideas[:40]], 'ideas_n': len(ideas),
                # (a question as the page is sent it says nothing of its answer: not the answer, and no count that gives it away)
                'check': cid, 'checks': [{k: v for k, v in q.items() if k not in ('truth', 'n', 'fp')} for q in qs], 'result': result,
                'open': [p for p in ps if p['kind'] == 'task' and p['stage'] in ('wait', 'doing')], 'ships': bool(repo and repo['tags'])}

    def check(self, mid, cid, answers, live, tasks, now=None):
        """The person's answers set against the record, for the questions they were shown (the check CID, as it was
        kept): {results: [{id, kind, yours, right, moved, truth, …}], asked, wrong, moved}. A question whose answer the
        record no longer gives as it did when it was asked has moved: it is said to have, and is not counted. A check
        is answered once: asked again, it gives what it gave. None: no such check, or nothing answered."""
        now = now or time.time()
        got = self._stand(mid, live, tasks, now)
        if not got or not isinstance(answers, dict) or not isinstance(cid, str):
            return None
        g, mid, m, ps, repo, mine, lv = got
        with self.book.tx() as c:
            row = c.execute('SELECT * FROM checks WHERE id = ? AND matter = ?', (cid, mid)).fetchone()
            if not row:
                return None
            if row['result']:
                return {'id': mid, 'check': cid, **json.loads(row['result'])}
            out = []
            for q in json.loads(row['qs']):
                yours = answers.get(q['id'])
                if not isinstance(yours, str) or yours not in q['options']:
                    continue
                still = self._still(q, ps, repo, mine, lv)
                out.append({**{k: v for k, v in q.items() if k != 'fp' and (still or k not in ('truth', 'n'))}, 'yours': yours, 'moved': not still, 'right': still and yours == q['truth']})
            if not out:
                return None
            res = {'results': out, 'asked': sum(1 for q in out if not q['moved']), 'wrong': sum(1 for q in out if not q['moved'] and not q['right']), 'moved': sum(1 for q in out if q['moved'])}
            c.execute('UPDATE checks SET done = ?, result = ? WHERE id = ?', (now, json.dumps(res, ensure_ascii=False), cid))
        return {'id': mid, 'check': cid, **res}

    def synced(self, mid, at=None, now=None):
        """The person has gone through a matter: the next sync tells what happened from here on. AT: the time of what
        they were shown (the page's reading), so that what came between that reading and their click is not passed
        over; never later than now, never back before the last time."""
        now = now or time.time()
        rows = self.rows()
        mid = self.real(rows, mid)
        if mid not in rows:
            return False
        at = float(at) if isinstance(at, (int, float)) and not isinstance(at, bool) and 0 < at <= now else now
        last = float(self.book.meta(f'sync:{mid}') or 0)
        self.book.meta(f'sync:{mid}', repr(max(at, last)))  # (to the last digit: what happened in that very instant is before it)
        return True

    def remembered(self, tasks, rem, now=None):
        """The page of what is remembered: the rules the agents carry (memory files, standing instructions), what was
        decided (the tasks' own notes), what the bot learned from where the person sent their words, the skills,
        and the tools used in the last thirty days."""
        now = now or time.time()
        g = self.gather(now)
        rows, kept = g['rows'], g['kept']
        title = lambda mid: (rows.get(mid) or {}).get('title') or os.path.basename((rows.get(mid) or {}).get('key') or '') or ''
        folders = {p['path']: sp['name'] for sp in g['spaces'] for p in sp['places']}
        folders.update({m['key']: m['title'] or os.path.basename(m['key']) for m in rows.values() if m['kind'] == 'repo'})
        for k in kept.values():
            folders.setdefault(k['folder'], os.path.basename(k['folder'] or ''))
        with self.book.read() as c:
            convs = {r['conv']: r['kept'] for r in c.execute('SELECT kept, conv FROM segs')}
            # (in the order the next judging takes them: what the person changed or kept first, then the latest)
            learned = [dict(r) for r in c.execute("SELECT id, text, at, state, matter, final FROM asks WHERE kind = 'say' AND state IN ('sent', 'changed', 'kept') ORDER BY (state != 'sent') DESC, at DESC LIMIT 200")]
        rules = rem.rules(folders)
        for r in rules:
            r['origin'] = convs.get(r['origin'], '')  # (the session it came from, when the record has it)
        of = {self.key_of(m['key']): m['id'] for m in rows.values() if m['kind'] == 'repo'}
        decided = sorted(({'what': clip(d.get('what'), 300), 'topic': clip(d.get('topic'), 40), 'by': 'you' if d.get('by') == 'user' else 'agent', 'at': d.get('at') or 0,
                           'task': t['id'], 'in': clip(t.get('title'), 120), 'matter': self.real(rows, of[t['scope']]) if t.get('scope') in of else '', 'of': title(self.real(rows, of[t['scope']])) if t.get('scope') in of else t.get('scope_name') or ''}
                          for t in tasks for d in t.get('decisions') or [] if d.get('what')), key=lambda d: -d['at'])
        for x in learned:
            x['text'], x['to'] = clip(x['text'], 200), title(self.real(rows, x['final'])) if x['final'] else ''
            x['was'] = title(self.real(rows, x['matter'])) if x['matter'] else ''
        mine, theirs = [d for d in decided if d['by'] == 'you'], [d for d in decided if d['by'] != 'you']
        return {'rules': rules, 'decided': sorted(mine[:200] + theirs[:200], key=lambda d: -d['at']), 'decided_n': len(decided), 'decided_you': len(mine), 'learned': learned,
                'skills': rem.skills([m['key'] for m in rows.values() if m['kind'] == 'repo' and not m['hidden']]), 'tools': tools_used(self.book, now - 30 * 86400)}

    def forget(self, aid):
        """One thing the bot learned from where the person sent their words, taken back out."""
        with self.book.tx() as c:
            return c.execute("DELETE FROM asks WHERE id = ? AND kind = 'say' AND state IN ('sent', 'changed', 'kept')", (aid,)).rowcount > 0

    def model(self, tasks):
        """How the back is organised, with what is in it now: the concepts and the ties, each with its count; for the
        tie from a word to a matter, how many are counted by each rule and how many the person set."""
        with self.book.read() as c:
            one = lambda q, *a: c.execute(q, a).fetchone()[0] or 0
            how = {r['how']: r['n'] for r in c.execute("SELECT how, COUNT(*) n FROM went WHERE matter != '' GROUP BY how")}
            n = {'word': one("SELECT COUNT(*) FROM said WHERE who = 'user'"), 'idea': one("SELECT COUNT(*) FROM ideas WHERE state = 'open'"),
                 'scope': one('SELECT COUNT(*) FROM spaces WHERE archived IS NULL'), 'matter': one('SELECT COUNT(*) FROM matters WHERE into_ IS NULL AND hidden IS NULL'),
                 'session': one('SELECT COUNT(*) FROM kept'), 'turn': one("SELECT COUNT(*) FROM said WHERE who = 'user'"),
                 'step': one("SELECT COUNT(*) FROM said WHERE who = 'tool'"), 'review': one('SELECT COUNT(*) FROM reviews'),
                 'check': one('SELECT COUNT(*) FROM checks WHERE done IS NOT NULL')}
        n['rule'] = sum(len(t.get('decisions') or []) for t in tasks)
        n['card'] = len(CARDS)
        n['part'] = sum(1 for t in tasks if t.get('status') != 'dropped')
        ties = []
        for a, verb, b, known, where in TIES:
            row = {'from': a, 'verb': verb, 'to': b, 'known': known, 'where': where}
            if (a, verb) == ('word', 'went'):
                row['how'] = how
                row['n'] = sum(how.values())
                row['said'] = how.get('said', 0)
            elif (a, verb) == ('word', 'became'):
                row['n'] = sum(1 for t in tasks for d in t.get('decisions') or [] if d.get('by') == 'user')
            elif (a, verb) == ('part', 'done_by'):
                row['n'] = sum(len(t.get('sessions') or []) for t in tasks)
            ties.append(row)
        return {'concepts': [{'id': i, 'layer': layer, 'where': where, 'n': n.get(i)} for i, layer, where in CONCEPTS], 'ties': ties}
