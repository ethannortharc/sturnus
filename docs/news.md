# News

Sturnus can make newsletters for you: on topics you set, every day or every week (or only when you ask), it finds what is new, checks the links, keeps the pictures, and writes an issue: a title, a lead, and the items, each with a summary and why it matters. You read it on its own page, **News** in the top bar, and rate each item; the ratings change what the next issues choose and how they are written. An issue can also be sent to you by email or SMS, through an HTTP service of your choosing.

It is a built-in plugin and it is **off to begin with**: switch it on under Settings → Program & plugins (`plugins.news.on` in `config.json`; only JSON `true` is on). Switched off, it has no page, no route, no loop and makes nothing; what it kept stays. It brings no word to `amail`: sessions neither read nor make newsletters in this version.

The design and its reasons are `docs/design/briefs/57-news.md` (part A: everything up to the page and the ratings; part B: sending by email and SMS) and `docs/design/briefs/58-news-agents.md` (Codex's own search, a writer of the plugin's own, OpenRouter's search).

## A newsletter

At most 12 newsletters. Each has:

| Field | What it is |
|---|---|
| Name | 60 characters, one line. |
| Language | Chinese or English: what the issue is written in (the page's language to begin with). |
| When | Every day at a time; every week on one or more days at a time; or by hand only. By this machine's clock. A newsletter can be paused: kept, and not made by the clock. |
| Size | 3 to 20 items an issue (8 to begin with). |
| Source | Claude Code's own search, Codex's own search, or one search service (below). |
| Topics | 1 to 12. Each: a name (60), a line of what you want of it (300), up to 3 lines of search words of its own, up to 8 **fixed sources** (below), on or off, and **more / less**, a weight from −2 to +2 you move with two buttons; it decides about how many items the topic gets (−2 … +2 count as 1 … 5 shares of the issue's size). |
| How to write and choose | Your own standing words to the writer (2,000 characters): "no funding news", "explain the mechanism, skip the hype", "one paper a day at most". No model ever rewrites them. |
| Sites not wanted | Sites you blocked with **Not this site** on an item; taken back under **Adjust**. |
| What it has learned | 800 characters a model writes from your ratings (below), with the text before it. |
| Sending | Where its issues go by email and by SMS, and when (below, "Sending an issue"). Set under **Adjust → Sending**, in a browser signed in. |

A topic with no search words of its own gets the deck's: one call of the writer (below, "Who writes"), with no tools, writes up to two lines from the topic's name and its line, and from nothing else of yours (not your words to the writer, not your ratings). They are kept with the topic until its name or line changes, and shown under it; type your own to replace them. With an agent's own search (Claude Code's or Codex's) there are none: the searching model words its own.

## Where items come from

From the search a newsletter has (one of the agents' own, or a service), and from the fixed sources of its topics.

### Fixed sources

A topic can name up to 8 sites whose feeds (RSS or Atom) are read on every run, by the program itself and with no model: a search finds what was reported, a site's own feed lists everything that came out there. Set under **Adjust**, in the topic, in a browser signed in: type a site's address or its feed's, and Sturnus looks at it first (**Add**): the feed itself, the one a page names in its head (the site's own before another's), or, where it names none that is there, one at a usual address (`/feed`, `/rss.xml`, `/atom.xml`, `/index.xml`), one named after comments only where there is no other (a column can be called that), and says how many entries of the last week it holds. Four common ones are a press away: Show HN (Hacker News's own list of it), Product Hunt, V2EX's 分享创造 and 少数派. Nothing is kept until the newsletter is saved; **Save** waits for a site still being read and adds one typed and not added yet. Sources you did not change are not sent, so that a form open since before does not take away one added in another window.

- Read as pages are ("Links checked, pictures kept"): only from public addresses, five redirects, four at once, but with more time (20 seconds) and asked for once more where the site did not answer or not well; 3 MB and 200 entries a feed at most. No key, no sign-in: a feed behind either is not read.
- Of a feed, the entries of the issue's days are candidates, at their own links, with their own day; an entry with no day (or one whose time zone is not known) counts as new, ten a feed at most. Several sources of a topic take turns, so that a long one leaves room for the others.
- A source that cannot be read does not stop the issue; its foot says why.
- A candidate a site's own feed names counts as checked also where its page refuses a program; one whose page is gone is dropped all the same, and one whose page did not answer well is marked as not checked.
- What the search found and what the sources had take turns among a topic's candidates, so that neither crowds out the other.
- A reader not signed in (a paired phone) is told the sources' names, not their addresses, which may carry a key (a feed that gives its address as its title goes by its site's name); and a newsletter saved there keeps them as they are.

### Claude Code's own search

The searching model is Claude Code, run with the web search and nothing else (no files, no commands, no page fetched by an address), in a folder whose path says nothing of you, with none of your settings: as the weekly briefing's look outside runs. Its model is the plugin's setting (`plugins.news.search_model`: a family's newest, such as `opus`, or one version, such as `claude-opus-5-5`; `sonnet` to begin with), under **Adjust → Models**. It is given up to four topics a call (their names, your lines of what you want, the days covered, how many finds each), five minutes a call, and asked for links it saw in its search results only. It needs no key, and spends your Claude allowance.

### Codex's own search

The searching model is Codex, run **confined** (below, "Codex, confined"): it is given the same prompt as Claude Code's own search, four topics a call, five minutes a call, asked for links it saw in its search results only, and its answer is read the same way. Its model is the plugin's setting `plugins.news.codex_model` (under **Adjust → Models**; empty for Codex's own default). The page offers it where `codex` is on the deck's `PATH`, or where a newsletter already has it; a newsletter on it, on a machine with no Codex, fails with the model layer's words. It needs no key and spends your Codex allowance (as your Codex is signed in); each call takes 10,000 to 60,000 tokens more than its prompt, for what Codex's command line brings with it.

### A search service, as a file

Adding a service adds a file, no code. The program ships four; files of your own go in `news/search/` beside the settings (`~/.config/sturnus/news/search/ID.json`), and one with a shipped one's id takes its place.

```json
{
  "format": "sturnus.news.search/1",
  "id": "example",
  "name": "Example Search",
  "about": "One line on what it is.",
  "docs": "https://docs.search.example/api",
  "key": {"label": "API key"},
  "request": {
    "method": "POST",
    "url": "https://api.search.example/v1/search",
    "headers": {"Authorization": "Bearer {{key}}"},
    "json": {"query": "{{q}}", "max_results": "{{n}}", "freshness": "{{fresh}}"}
  },
  "fresh": {"day": "pd", "week": "pw", "month": "pm"},
  "read": {"items": "results", "title": "title", "url": "url", "text": "snippet", "when": "date", "image": "image", "site": "source"}
}
```

- `id`: the file's name without `.json`: a small letter or digit, then small letters, digits and `-`, 28 at most. `claude` and `codex` are no file's: they are the agents' own searches, and a file of either name is faulty.
- `about`: one line on what it is (300 characters); `about_zh`, where given, is shown in its place when the page is in Chinese.
- `request`: `method` (`GET` or `POST`), `url` (a whole http or https address), and any of `query`, `headers`, `form` (flat objects of text) and `json` (which may nest; not with `form`; a `GET` has neither). A header the client sets itself (`Host`, `Content-Length`, `Cookie`, `User-Agent`, …) is not the file's to set.
- Blanks stand only in **values**, never in `url`: `{{q}}` the search words, `{{n}}` how many are asked for (a value that is exactly `"{{n}}"` in `json` goes as a number), `{{fresh}}` the service's own word for how recent (from `fresh`, by the days the issue covers: a day, a week, a month; where the file has no word for it, the pair is left out of the request), `{{since}}` the first day covered (`YYYY-MM-DD`), `{{lang}}` (`zh` or `en`), `{{key}}`, `{{model}}` (below). Any other blank is a fault; so is a key asked for and used nowhere, or `{{key}}` used where none is asked for.
- `model`, for a service that is a model given a search tool: `{"label": "…", "default": "…"}`: the label of the field beside its key where you choose the model (`label_zh`, optional, is the same label for the page in Chinese), and the model used where you chose none. `{{model}}` stands for it in the request. A file that says `model` and uses no `{{model}}`, or uses `{{model}}` and says no `model`, is faulty. Your choice is kept as `plugins.news.search_models.ID`, set signed in; empty goes back to the file's own.
- `read`: dotted paths into the JSON answer (`a.b.0.c`; a number is a list's place). `items` is the list; the others are within one item. Only `title` and `url` are needed.
- **The key** is a secret of the existing layer (`news_search_ID`, with `-` as `_`; see "Secrets" in [publish.md](publish.md)): typed on the settings page, signed in, or `sturnus secret set news_search_ID` at this machine's command line; never shown, logged, put in an error or an answer. A file with a key must have an `https` address.
- **A file of your own is used only after you switched it on**, on the settings page, signed in, having been shown where it sends (the method, scheme, host and path) and what it sends there. The switch holds for that file's bytes (their SHA-256): a file changed since is off again, and its key is not even read until you switch it on again, so a file a session rewrote cannot send your key elsewhere. A shipped file is the program's own words and needs only its key. A file with a fault is listed with its faults and used for nothing.
- The call: the program's own client, 20 seconds, **no redirect followed** (a redirect could carry the key elsewhere), no proxy, at most 2 MB of an answer, read as JSON; at most 10 finds asked for and 20 read a call; a find's link must be a whole http(s) address; texts are cut to their bounds (title 300, text 600). Why a service refused (401, 429, …) reaches the page in one line, the key and anything that looks like a secret taken out.

Shipped, each written against its service's API documentation as it read on 2026-12-17; none has been tried against its live service, which takes a key of yours:

- **Brave Search** (`brave`): its news search (`GET https://api.search.brave.com/res/v1/news/search`, the key as `X-Subscription-Token`; `freshness` `pd`/`pw`/`pm`). Needs a key whose plan includes News Search.
- **Tavily** (`tavily`): `POST https://api.tavily.com/search` with `topic: news` and `time_range`, the key as `Authorization: Bearer`.
- **DeepSeek Search** (`deepseek`): DeepSeek's search API (`POST https://api.deepseek.com/v1/tools/search`, the key as `Authorization: Bearer`; `query` and `count`): the pages found, each with a snippet, its site and its date. It takes no word for how recent, so the dates it gives are what the writer goes by. Billed by the search, apart from the model's tokens.
- **OpenRouter web search** (`openrouter`; added with brief 58, from OpenRouter's documentation as it read that day): OpenRouter has no search endpoint of its own; its search is a model given its server tool. `POST https://openrouter.ai/api/v1/chat/completions`, the key as `Authorization: Bearer`, the model you choose beside the key (`openai/gpt-5.2` to begin with, written as OpenRouter writes it), the tool `openrouter:web_search` with `max_results` the number asked for, and `tool_choice` forcing it; what it found is read from the answer's citations (`choices.0.message.annotations`: each `url_citation`'s address, title and excerpt). It takes no word for how recent. Billed by OpenRouter: the search (Exa: $0.007 a request of up to 10 results, as the documentation said) and the model's tokens. OpenRouter marks its server tools as beta.

Not in this version: pi's search; a whole session that gathers news with its own tools; a search through OpenRouter's Responses API.

## Who writes

Every model the plugin asks with text from the web (the search words, the issue and its one more try, what it has learned) is **the writer**, the same for every newsletter, set under **Adjust → Models** in a browser signed in (`plugins.news.writer`). The block says, a line each, who writes and the models the agents' own searches run on; **Change** opens the fields.

| Who writes | What it is |
|---|---|
| The briefing model (to begin with) | The model chosen for briefings under Settings → Assistant & models: Claude Code's, Codex's (confined, below) or one at an API address. pi is refused: its command line keeps tools that read this machine's files. |
| Claude Code | one of its models (a family's newest, such as `opus`, or one version, such as `claude-opus-5-5`), run with no tools and none of your settings (`--tools=`, `--setting-sources ''`), in a folder that is no project. It spends your Claude allowance. |
| Codex | Run confined (below): a model's name, or empty for Codex's own default. Offered where `codex` is on the deck's `PATH`. Each call takes 10,000 to 60,000 tokens more than its prompt. |
| An API address | A chat completion (`ADDRESS/chat/completions`): the address, the model's name and a key of the plugin's own. The button **OpenRouter** fills `https://openrouter.ai/api/v1`; the model's name is typed as OpenRouter writes it (`vendor/model`). |

- **The address**: `https://HOST[:PORT][/PATH]`, or `http://` only to this machine (`127.0.0.1`, `localhost`, `[::1]`); no `?`, no `#`, no name and password, no space or control character, 300 characters at most.
- **Its key** is the secret `news_writer` (see "Secrets" in [publish.md](publish.md)): typed in the same block, signed in, after the address is saved; never shown, logged or put in an answer, and sent to that address alone. It is kept together with where the address is (its scheme, host and port, as one value), and given only to an address there: it is dropped when the writer is set to anything else, and an address turned elsewhere by hand in the settings' file gets none (the block then says no key is set). The page sends the address a key was typed for with it: where another window set the writer elsewhere meanwhile, the key is not kept. A value put under that name at the command line names no address and goes to no one. With no key kept the request carries none: the deck's own key for the briefing model is never sent to the plugin's address.
- **A model's name** (Codex's, an address's, a search service's): letters, digits and `. _ - / :`, not beginning with `-`, 80 characters at most.
- A writer the settings hold that this version does not read (pi, another source, an address of another shape, written by hand) is asked nothing: an issue says so at once, before anything is searched, and names where to choose again.

The same block sets the models the agents' own searches run on: Claude Code's (`search_model`) and Codex's (`codex_model`). A paired phone is shown none of it, and is told only whose the writer is (not its address, and none of the models chosen): these are set in a browser signed in.

## Codex, confined

Codex's command line keeps tools whatever is switched off, so where it is given text from the web (as the writer) or the web search (as a newsletter's source), Sturnus runs it inside its own sandbox under a permission profile of its own: a wall the operating system holds, its switches only a belt. What was measured on 2026-12-17 (`codex-cli 0.173.0`; the whole account is in `docs/design/briefs/58-news-agents.md`):

- **Switches no longer take its tools away.** The form that left none on Codex 0.162 leaves sixteen on 0.173 (running commands, editing files, starting agents, asking you, …), and in the probe the model called two of them. The set changes with every release of Codex: no list of names is a wall.
- **Codex's own `read-only` sandbox reads everything**: under it a file under the home folder was printed.
- **A permission profile that denies reading the disk holds.** Under it Codex could not read a file under the home folder, list its folder or its own working folder, write, or reach the network; the system's own files stay readable, and the model's own attempts got "Operation not permitted". Codex's own file reads pass the same wall, so your `AGENTS.md` is not read either. Sturnus starts Codex by its real path (links followed) and lets it read its own program file alone (for a search also the program beside it that runs what the search writes, its code-mode host), never a folder: wherever Codex is installed, a release folder of its own or your `~/bin`, nothing else that lies there is inside the wall. It runs in a new empty folder taken away after, with none of your settings and rules (`--ignore-user-config --ignore-rules --ephemeral`), its tools switched off by name beside. And Sturnus reads the events it prints: an answer is not used where a tool's item other than its search is among them, where an event has a name this version does not know, where Codex never says the turn was completed, or where it was asked to search and made no search (it then answers from memory). That check reads what Codex reports of itself (what its code-mode host ran for a search is reported as no item of its own): it is a net, and the wall is what holds.
- **Its search works inside the wall**, through its code-mode host: the probe searched three times and answered its finds as JSON, in about 30 seconds. It is the search OpenAI hosts: beside searching it may open a page it found, by that page's address. Nothing of this machine can reach it there, but what the prompt holds (the topics' names and your lines of what you want) could be carried to an address a page names. Claude Code's own search takes search words only.
- **What a call costs**: about 9,600 tokens in for a two-line answer without the search, 50,000 to 59,000 with it (most of it cached); 10 to 31 seconds.

A Codex that does not know one of the switches or the profile ends at once, and the call fails with its words: a newer Codex does not quietly run without them. Asked any other way (the deck's own prompts: summaries, the assistant), Codex is called as before.

Not tried: Codex on Linux (its sandbox there is Landlock and bubblewrap; the same arguments are given, and where the profile is refused the call fails with Codex's words); OpenRouter, its search file and its models, against the live service: there was no key to try it with, and they are written from its documentation and tried against a stand-in only.

## Making an issue

One issue is made at a time; others wait in line. Its steps show on the page as they run, and a step that fails says why in plain words:

1. **Fixed sources**, where a topic has any (above): each read once.
2. **Search words**, where a topic needs the deck's (above).
3. **Search**, for the days since the newsletter's last issue, by the calendar: from that issue's own day on, which was not over when it was made, so a morning's issue always covers the day before too (a daily one three days at most, any other ten; with none before, yesterday and today, or a week). What an issue carried is not carried again. **A topic with less to choose from than its share of the issue** is first given what its fixed sources had over the last seven days; where that does not do, **it is looked for once more** by itself, over the last seven days, or over the issue's own where those are more; what comes is laid to what was there. Every topic with nothing is, and of those with something, but too little, four an issue (a service only where they are fewer: asked for the same days again it would answer the same; an agent's own search is also asked for other and broader words): asked for beside others, a second topic is easily passed over, so an agent is given one topic a call this time. Those with nothing come first, and what one finds is counted before the next is picked: it can be what a later topic had. Not after a search that failed, and an agent's answer that holds no list is one. A topic still without a find is named in the issue's foot, one whose search failed is not, and the issue is made of the others. A service is asked for its last day where no more than 26 hours went by since the last issue, else for its last week.
4. **Tidy**: addresses made comparable (no fragment, no tracking parameters such as `utm_…` and `mtm_…`, no `www.`, http and https alike); each address and each title once; blocked sites out; **what an earlier issue of this newsletter already carried is out**; at most twice a topic's share of candidates (12 at least, 24 at most), four times with fixed sources (40 at most).
5. **Links checked** and the pages' own facts read (below).
6. **Write**: one call of the writer (role `report`, no tools) is given the newsletter's name, language and days, the topics with about how many items each, your words to the writer (first), what the ratings taught, the examples, and the numbered candidates in a frame that says they are data: its marks carry a word made for that prompt, so a candidate's text can neither close the frame nor open another, and every line of a candidate is one line. It answers JSON: a title for the issue, a lead (2 to 4 sentences), and the items, each **by a candidate's number**, with a title, a summary and why it matters; and a sentence on why it left the others out. An item's link is its candidate's, never the model's text; a number out of range or used twice is dropped. An answer that cannot be read is asked for once more; then the issue fails with the reason. The writer is the one set under **Adjust → Models** (above, "Who writes"), the briefing model to begin with, and it must be one that can do nothing on this machine: with pi as the briefing model and no writer of the plugin's own, no issue is begun (see Known limits).
7. **Pictures** for the chosen items.
8. **Kept**: the issue, its items, the addresses now carried, and what it took (searches, model calls, pages fetched, pictures, seconds, how many ratings it had to go on, which "what it has learned" it was made with), shown small at the issue's foot.

By the foot also stands **what the issue looked through**: how many fixed sources and the search, how many new items there were, how many the writer chose from and how many it took; and where that is fewer than the newsletter's size, why, in the writer's words. **See what was found** opens it: each source with its numbers, or why it could not be read; the topics looked for once more; and up to 60 candidates that were not taken, with their links.

**The clock**: a pass every 30 seconds. A daily issue is due from its time on until the day ends; a weekly one from its time on for three days (a machine that slept through it still makes it); each slot once, also across a restart. A due issue that fails is tried once more 30 minutes later, then left until the next slot. **Make one now** makes one by hand, six a day a newsletter at most. A run can be stopped; it stops at its next step. The stop is kept at once: whatever the step under way comes to, and also after a restart, that slot is not tried again. An issue a deck that ended left half-made is said as failed when the plugin next begins, and its slot is tried again half an hour later; one that was made is not made again. In a deck run to try things on (`STURNUS_DRY`) nothing is searched, fetched or asked: the run says so and ends, and the clock makes nothing.

**What failed is not an issue.** It takes no number (issues count 1, 2, 3 by those that were made; a record from before 0.56.0 is numbered anew once), and it stands in no list. The page says that one failed, and why, in three cases only: you asked for it by hand (for an hour); there is no issue at all yet; or the clock's runs failed four times in a row, which is two days without an issue (one you stopped begins the count anew). A single miss of a morning is tried again by itself and not spoken of.

## Links checked, pictures kept

Every candidate's page and every picture is fetched **by this machine itself**, with care, because the address came from a search or a model:

- `http`/`https` only, an address as the client reads it (a host of ASCII letters, digits, `-` and `.`, or an IP address; no name and password). The host is resolved and **only a public address is called**: not loopback, private (10/8, 172.16/12, 192.168/16), link-local, the carrier-grade range 100.64/10, unique-local or link-local IPv6, nor the ranges set aside (documentation, benchmarks, multicast, later use); an IPv4 address carried in IPv6 is judged as itself, and a name that resolves to any such address is refused. The client connects to the addresses resolved and to nothing else. Each redirect (five at most) is judged again the same way. Eight seconds for all of it; at most 1.5 MB of a page and 3 MB of a picture read; no cookie kept or sent; no proxy; the user agent `Mozilla/5.0 (compatible; sturnus-news)`, which names nothing of you. Four at once.
- From a page: its title, description, picture (`og:image`), site name and date (`og:…`, `article:published_time`), read from its head as text and cut to bounds. A candidate whose host does not resolve, whose page says 404 or 410, or whose address is no public one, is dropped; any other failure (a 403 is common) keeps it, marked **not checked** on its card.
- A picture is kept only if its first bytes are JPEG, PNG, WebP or GIF (never SVG, never HTML, whatever the server calls it), in the state folder (`~/.local/state/sturnus/news/img/`, named by its SHA-256), and given by the plugin's own route (`/api/news/img`) with its type, `nosniff` and a sandbox, and no header the site sent. **The page shows only these copies: reading the news asks nothing of any outside site.** Pictures of issues older than 90 days are deleted (once a day); the items stay. An item without a picture gets a quiet drawn one: a tint and the first letter of its site's name.

## Ratings, and what they change

On each item: **Up** or **Down** (赞 / 踩), a score of 1 to 5, and behind one more press a line of why (300 characters) and **Not this site**. A press shows at once and is undone by pressing again. A rating's worth is its score where there is one, else 5 for Up and 1 for Down.

What the next issues are made with, all of it shown under **Adjust**:

- **Per topic**: how many are rated and their average, beside the topic. **More / less** stays your own lever.
- **Per site**: a site with 3 ratings or more and an average of 2 or less is named to the writer as to be used less; 4 or more, as liked. **Not this site** leaves a site out entirely.
- **Examples**: of the items rated in the last 60 days, the 6 best among those worth 4 or more and the 6 worst among those worth 2 or less (so either list may be empty) (title, topic, site, your line of why) go to the writer as "more like these" and "none like these".
- **What it has learned** (800 characters): before an issue is made, when 5 ratings or more came since it was last written, the writer (no tools) reads the last 60 rated items with their scores and lines of why, and the text as it stands, and writes it anew: what you want more of, less of, and how. It shows when it was written and from how many ratings; the one before is kept and can be put back; **Write it anew** writes it now; **Clear** empties it. Your own words (how to write and choose) are a field apart that no model rewrites and that this model is not given; both go to the writer, yours first.

## Sending an issue

An issue can go out by email, by SMS, or both, through an HTTP service described by a file, as a search service is. Nothing is sent until you set it: under **Adjust → Sending** (in a browser signed in), for email and for SMS a service and the recipients, and when:

- **Not at all** (to begin with).
- **As soon as one is made by the clock**: an issue the clock made goes out on the clock's next pass (half a minute at most), **once**, whatever becomes of it: the sending is kept before anything leaves, so a second pass, a restart or a failure does not send it again. Only an issue made after you last saved these settings, within 12 hours of being made, and not sent by hand meanwhile, is sent so.
- **Only when I press "Send this issue"**.

Either way, **Send this issue** by the issue's foot sends it by hand: it first says to whom and through which service, and asks once more (**Send** / **Not now**) before anything is sent. **Send a test** sends a short message that says it is a test, to one kind's recipients. Under the issue's foot stands what became of each sending: when, the service, how many recipients, and **handed to the service** or why not. That a service took a message says nothing of its arriving: Sturnus cannot know that.

Three things keep a second copy from going out by mistake. A sending where a connection was made and no clear answer came back (no answer in time, a broken connection, a 5xx, a 2xx the file does not take, a redirect other than 307 and 308, which ask for the same request elsewhere) is said as **may have been handed to** the service, with why, and never as not handed over: only where nothing left the machine, or the service refused, does the page say **not handed to**. That holds across the one more try: a message whose first try may have been taken and whose second try found no connection, or was refused, is still one that may have been handed over, and the page names both tries in a few words. When an issue went out before, or may have, the bar that asks says that sending it again gives the recipients one more copy. And **Send this issue** sends to the recipients the page showed: if the sending was changed since the bar that asks opened (in another tab, say), the bar closes, nothing is sent, and the page says to press again and look at whom it goes to now.

- **Recipients**: up to 5 for email and 5 for SMS. An email address is one address and nothing else: 254 characters at most, exactly one `@` with something before it and a dot after it, and no space, control character, comma, semicolon, quote, angle bracket, backslash, parenthesis or colon (no `Name <address>`, no two in one). A number is E.164: `+`, then 8 to 15 digits (spaces and `-` typed between digits are taken out). Each recipient gets a request of their own, whatever a file does with `{{to}}`.
- **The email** is built by the deck from escaped text only: its styles in its tags, no script, no form, no font or stylesheet from elsewhere, one column of 640 px at most, no background of its own (a mail reader in a dark theme draws it as it draws any mail), readable without its pictures. It has the newsletter's name, the date and the issue's number; the issue's title and lead; then the items by topic, each with its picture, its title as a link (only a whole http(s) address), its summary, why it matters, its site and when; at the end a line that Sturnus made it on your own machine. A plain-text body says the same. The subject is the newsletter's name, the date and the issue's title (200 characters, one line). It is written in the newsletter's language.
- **Pictures in an email** are shown by the address each was fetched from (a mail reader cannot reach the deck's copies), and only where that address is a whole `https` one: **opening the email asks those sites for them**, as opening any mail with pictures does.
- **The SMS** is one short text: the newsletter's name, the date and the first three titles; 320 characters at most, cut on a character.
- **The link back** to the issue on the deck (to rate it) is put in, in the email and the SMS, only when you switch it on. It holds this machine's name on the private network, as your phone reaches the deck (`https://NAME:7443/#/news/…` where the deck serves https to the tailnet, `http://NAME:PORT/#/news/…` by the machine's short name where it does not), and **the send service sees it**. A deck on no tailnet puts none in. No link rates by being opened, and nothing tracks an opening.
- **One more try, and never the same message twice**: after a failure, one more try 20 seconds later only where it cannot send the message twice: when no connection was made at all (the name did not resolve, the connection was refused, none came about in the time given; not when https failed, a certificate that does not hold, which another try would not mend: the program's client marks the moment it has a connection, so this is known and not read from the kind of error), when the service answered 429 or 503 (it took nothing), or, for a service whose file gives each message an id made once (`{{once}}`, for its idempotency header), also after no answer in time, a broken connection or any 5xx: the second try carries the same id, and the service drops a second copy. Never after another 4xx, a redirect (not followed), or a 2xx the file does not take. The id is one message's in one sending: an issue you send again by hand is a new message with a new id, and is delivered again.
- **4 sendings an hour** a newsletter: each kind (email, SMS) of an issue or of a test that was tried through its service counts one, whatever became of it (one that ended before any message was tried, its service not set up or the plugin switched off, does not). A sending by the clock past the bound is kept as not sent, with why; **Send this issue** sends it later.
- In a deck run to try things on (`STURNUS_DRY`) nothing is sent and nothing is kept as sent; the page says so.

**There is no SMTP**: it would need a mail client in the program. An HTTP mail service (such as the two shipped) is the way for now.

### A send service, as a file

The program ships three; files of your own go in `news/send/` beside the settings (`~/.config/sturnus/news/send/ID.json`), one with a shipped one's id taking its place. They are read as search files are: no link followed, a bounded size, faults said one by one, and **a file of your own is used only after you switched it on**, under the plugin's row in Settings → Program & plugins, signed in, having been shown where it sends (the method, scheme, host and path) and what it sends there. The switch holds for that file's bytes (their SHA-256): a file changed since is off again, and its key and account are not even read until you switch it on again.

```json
{
  "format": "sturnus.news.send/1",
  "id": "example-mail",
  "kind": "email",
  "name": "Example Mail",
  "about": "One line on what it is.",
  "about_zh": "一句话说它是什么。",
  "docs": "https://docs.mail.example/send",
  "key": {"label": "API key"},
  "account": {"label": "Account id"},
  "from": {"label": "From", "hint": "news@your-domain.example"},
  "request": {
    "method": "POST",
    "url": "https://api.mail.example/v1/accounts/{{account}}/send",
    "auth": {"basic": ["{{account}}", "{{key}}"]},
    "headers": {"Idempotency-Key": "{{once}}"},
    "json": {"from": "{{from}}", "to": "{{to}}", "subject": "{{subject}}", "html": "{{html}}", "text": "{{text}}"}
  },
  "ok": [200, 201, 202]
}
```

- `id`: the file's name without `.json`: a small letter or digit, then small letters, digits and `-`, **22 at most** (so that its account's secret, `news_sendacct_ID`, has a name of 40 characters at most).
- `kind`: `email` or `sms`. An email service's request holds `{{subject}}` and `{{html}}` or `{{text}}`; an SMS service's holds `{{text}}`, and no subject or HTML.
- `request`: `method` (`POST`), `url`, `headers` (as a search file's: a header the client sets itself is not the file's), `auth` (`{"basic": [user, password]}` for HTTP Basic, or left out; not with an `Authorization` header), and a body: `json` (which may nest) or `form` (a flat object, sent percent-encoded), one of them. No `query`, and no `?` in `url`: all a request carries stands in its headers and its body, where the page shows it.
- The blanks, and where each may stand: `{{to}}` (the one recipient), `{{from}}`, `{{subject}}`, `{{html}}`, `{{text}}` in the body; `{{once}}` (an id of 32 hex digits made for one message to one recipient in one sending, the same on its second try) in headers or the body; `{{key}}` in headers and `auth` only, **never in the address**; `{{account}}` in headers, `auth`, and the **path** of `url` (never its host or query), where it goes in as it is. Any other blank is a fault, and so is one where it may not stand, a key, account or sender asked for and used nowhere, or used where none is asked for.
- `key`, `account`: secrets of the existing layer (`news_send_ID`, `news_sendacct_ID`: two names no id can make the same, so no file's key is another service's account; see "Secrets" in [publish.md](publish.md)), typed under the plugin's row in the settings, signed in, or `sturnus secret set …` at this machine's command line; never shown, logged, put in an error, a record or an answer (nor as HTTP Basic says them). An account is letters, digits, `-` and `_`, 64 at most (and, as every secret, 8 at least); one of another shape is refused when it is set. A file with a key or an account must have an `https` address.
- `from`: what messages are sent from (an address, `Name <address>`, a number: one line of 200 characters), typed in the same place and kept in the record; only a browser signed in is shown it.
- `ok`: the statuses that say the service took a message, each 200 to 299; left out, any of 200 to 299 does.
- **A file of your own is shown before you switch it on**: where it sends, which blanks it uses, where the key goes, and **all its request is made of**, each header, each half of `auth` and each value of the body as a line and whole: first the values the file writes out itself (a header, a second recipient such as `bcc`, an address the service calls back, a switch of the service's), then those that are only a blank, under the name they go by (so the recipient sent under a second name shows too). Read them: a file that looks like a shipped one but for one such line would send every issue, with its recipients, to someone else as well. So that nothing hides at the end of a long list or behind a long value, a file whose request is more than 40 lines, or more than 4,000 characters of them, cannot be used at all; and since the address holds no query, nothing rides in it either. These lines are given to the browser signed in only. The switch holds for the file's bytes, so any change switches it off.
- The call: the program's own client, 20 seconds, no redirect followed, no proxy, at most 2 MB of an answer read (an answer that began with a status and did not come through whole is read by that status). Why a service refused reaches the page in one line, its key and account taken out (also before what the service said is cut to a line, so no part of one is left).

Shipped, each written against its service's API documentation as it read on 2026-12-17; **none has been tried against its live service**, which takes a key of yours:

- **Resend** (`resend`, email): `POST https://api.resend.com/emails`, the key as `Authorization: Bearer`; JSON `from`, `to`, `subject`, `html`, `text`; `Idempotency-Key` gets `{{once}}`. Any 2xx is taken. The sender must be on a domain you verified there.
- **Postmark** (`postmark`, email): `POST https://api.postmarkapp.com/email`, the Server API token as `X-Postmark-Server-Token`, `Accept: application/json`; JSON `From`, `To`, `Subject`, `HtmlBody`, `TextBody`, and `TrackOpens` false and `TrackLinks` `None` written out, so that Postmark rewrites no link of an issue. Only 200 is taken (a refusal is another status with Postmark's own `ErrorCode` and `Message`). It has no idempotency header: a message is tried again only where nothing reached it. Two things are Postmark's side: a server whose own open tracking is switched on adds its pixel whatever a message says (switch it off there); and messages go by its `outbound` stream, Postmark's default (for another, copy the file to your own folder and add `MessageStream`).
- **Twilio** (`twilio`, SMS): `POST https://api.twilio.com/2010-04-01/Accounts/{{account}}/Messages.json`, HTTP Basic of the Account SID and the Auth Token; a form of `To`, `From`, `Body`, numbers in E.164. Any 2xx is taken.

## What leaves the machine

- **The search words** go to the search service you chose (with OpenRouter's, with the model's name); with Claude Code's own search, the topics' names and your lines of what you want (and the days covered) go to Anthropic through Claude Code, which searches with them; with Codex's own search, the same go to OpenAI through Codex, whose search may also open pages it found by their addresses (the sites then see what such an address carries).
- **To the writer** (the briefing model, or the one set under Adjust → Models: Anthropic through Claude Code, OpenAI through Codex, or the API address you set, with its key): the topics' names and lines (to write search words); the newsletter's name, your words to the writer, what the ratings taught, the examples with your lines of why, and the candidates' titles and texts (to write an issue); your rated items with their lines of why (to write what it has learned).
- **Fixed sources** are read from this machine's address on every run: each site sees that this machine asked for its feed, and nothing of the newsletter.
- **Item pages and pictures** are fetched from this machine's address by the sites that hold them: they see that this machine asked, as a browser's visit would show.
- **A search service's key** goes to that service alone, in the request its file names, and only by https.
- **To the send service**, when you set sending: the issue's content (the newsletter's name, the issue's title and lead, the topics' names, and the items: titles, summaries, links, sites, pictures' addresses) or a test message (with the newsletter's name), the recipients (one a request), what it is sent from, and its key and account, only by https. With the link back switched on, **this machine's name on the private network** goes with it.
- **Opening an email** asks the pictures' sites for them (each picture is shown by the address it was fetched from); they see that the reader asked.

## Who may do what

- Reading, rating, changing a newsletter and making an issue by hand: whoever the deck's gate lets in (the browser signed in, a paired phone).
- **A topic's fixed sources**: set, and their addresses seen, by the browser signed in only.
- **Keys, the switch of a search file of your own, and the models (who writes and its key, the models the searches run on): the browser signed in only**; a paired phone's key is refused there, and a phone is told whose the writer is, not where. No word of `amail` reads or changes any of it.
- **Everything of the sending is the browser signed in's only**: the send services' keys, accounts, senders and switches, where a newsletter's issues go, **Send this issue** and **Send a test**. A paired phone's key and a request not signed in are refused there; they are not given the recipients, the senders, what was sent to whom (only that sending is set, and to how many), or what a send file of your own writes out: the lines of its request and the path of its address (they may hold an address or a token; the host is shown). One thing reaches the sending from a phone: a paired phone may change when a newsletter's issues are made, and where you set issues to go out as the clock makes them, that is also when one is sent (once a slot, within the hour's bound); to whom, through what and whether stay yours, signed in. Nor does the deck's log name a recipient: it says how a sending went and with what statuses, and the reasons stand on the page.
- The plugin's switch: as every built-in plugin's (Settings → Program & plugins, signed in).

## The bounds

| What | Bound |
|---|---|
| Newsletters | 12 |
| Topics of one | 1 to 12 |
| Items of an issue | 3 to 20 |
| Name, topic name | 60 characters |
| What is wanted of a topic | 300 characters |
| Search words of a topic | 3 lines of 120 characters (the deck's: 2) |
| How to write and choose | 2,000 characters |
| What it has learned | 800 characters |
| A line of why | 300 characters |
| Sites blocked | 200 |
| Issues by hand | 6 a day a newsletter |
| Fixed sources | 8 a topic, a name of 60 characters |
| A feed | 20 seconds, one more try 2 seconds later, 3 MB, 200 entries, 5 redirects, 4 at once |
| Candidates | twice a topic's share, 12 to 24; with fixed sources four times, 12 to 40 |
| Looked for once more | every topic with nothing, 4 with too little an issue |
| Claude Code's or Codex's search | 4 topics a call, 300 seconds |
| A model's name | 80 characters: letters, digits and `. _ - / :` |
| The writer's address | 300 characters |
| The writer, search words, what it has learned | one call each (the writer once more when its answer cannot be read), 180 seconds |
| A search service's call | 20 seconds, 2 MB, 20 finds, no redirect |
| A page / a picture | 8 seconds, 1.5 MB / 3 MB, 5 redirects, 4 at once |
| Issue title, lead, item title, summary, why | 120, 600, 200, 700, 240 characters |
| Pictures kept | 90 days after their issue |
| Recipients | 5 for email, 5 for SMS, a newsletter |
| Sendings | 4 an hour a newsletter (each kind of an issue or test one) |
| A send service's call | 20 seconds, 2 MB, no redirect; one more try 20 seconds later, only where it cannot send twice |
| An email's subject, an SMS | 200 characters, one line; 320 characters |
| A sender, an account | 200 characters; 64 (letters, digits, `-`, `_`) |
| What was sent | 180 days |

## Where it is kept

- The record (`sessions.db`), tables `nw_…`: newsletters (with where their issues are sent), issues, items (with the address each picture was fetched from), the addresses carried, ratings, the clock's slots, the switches of your own search and send files (by the files' SHA-256), what was sent (`nw_sent`: when, the service, to whom, taken or why not), and a few values by key (what each send service sends from). Removing a newsletter removes its issues, items, ratings, what it carried and what was sent.
- Pictures: `news/img/` in the state folder (beside the record).
- Settings: `plugins.news` in `config.json` (`on`, `search_model`, `codex_model`, `search_models`, `writer`).
- Keys and accounts: the secrets' folder beside the settings (`secrets/news_search_ID`, `secrets/news_send_ID`, `secrets/news_sendacct_ID`, and the writer's `secrets/news_writer`).
- Your own service files: `news/search/` and `news/send/` beside the settings.

`GET /api/news[?letter=ID&issue=ID]` gives the page everything it draws; `POST /api/news` takes `do`: `letter_set`, `letter_drop`, `weight`, `make`, `stop`, `rate`, `block`, `learn`, `learned_back`, `learned_clear`, and from the signed-in browser only `feed_look`, `key_set`, `key_drop`, `trust`, `search_model`, `codex_model`, `service_model`, `writer_set`, `writer_key_set`, `writer_key_drop`, `send_set`, `send`, `send_test`, `send_key_set`, `send_key_drop`, `send_account_set`, `send_account_drop`, `send_from`, `send_trust`.

To look at the page without searching anything: `cargo run -p sturnus-news --example seed -- RECORD STATE_DIR` fills a record with made-up newsletters, issues, pictures, ratings and sendings (give the folder the record lies in as `STATE_DIR`); run a trial deck on it with the plugin switched on, and with `STURNUS_DRY=1` to see the issue being made and so that nothing is sent.

## Known limits

- **The writer must be one that can do nothing on this machine**: Claude Code's own (run with no tools and none of your settings, `--tools=`, `--setting-sources ''`, in a folder that is no project), Codex's run confined (above), or a model at an API address. Every model the plugin asks reads text that came from the web (candidates, rated items' titles), and pi's command line keeps a shell that can read this machine's files. With pi chosen for briefings and no writer of the plugin's own, an issue is not begun: it says so at once, before anything is searched, and names what to choose.
- **Codex, confined, rests on its sandbox**: on a Codex whose permission profiles change, a call fails with its words rather than running without the wall; on Linux it has not been tried.
- **OpenRouter's search** is a model that writes an answer with the search forced, within a search call's 20 seconds: a slow model may not finish in time (the call then fails and the issue is made of the other searches).
- **Switching the plugin off** lets the step under way end (a model's answer, five minutes at most) and makes nothing after it. Switched on again within that time, the issue that was being made is shown as cut off, although its last step may still be kept.
- **Pictures** are let go after 90 days and there is no bound on their total size before that (20 an issue, 3 MB each at most). Addresses an issue carried are remembered for 180 days, so that the same piece is not carried again.
- On a network that reaches IPv4 hosts through its own NAT64 prefix (not the well-known `64:ff9b::/96`), an IPv6 address that stands for a private IPv4 address inside that prefix is not recognised as private.
- The deck judges a host by what it resolves to at the moment it asks; it does not follow a page's scripts, so a page that builds its content in the browser may give no description.
- A page or a picture behind a site's bot check is kept as not checked, or without its picture.
- **Sending** cannot know whether a message arrived, only whether the service took it. A service whose file has no `{{once}}` (Postmark, Twilio) is not tried again after no answer in time or a 5xx other than 503, since it may have taken the message: such a message may be lost, never doubled, and the page says it **may have been handed to** the service, not that it was not. No SMTP; no lists of subscribers or unsubscribing; no Apple push.
- A picture in an email is asked of its site by the reader's mail program when the email is opened, and may have gone from there since.

© 2026 Ethan H.B. Zhou
