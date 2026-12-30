# Publish

Publish is where a project's news is written for the places it is to be seen: Hacker News, Reddit, X, YouTube, 小红书, 公众号, and any other you add. You say once what there is to say; a version is written for each platform by that platform's rules; you read and mend each one, say it is final, and send it yourself. Then Sturnus keeps the link and reads the post's public numbers back every day. It has a way in of its own in the top bar, **发布 / Publish**, beside Apps.

**Nothing is ever sent by Sturnus.** Every post is shown to you first and sent by your hand (or filled in your browser by a session that stops before the last button, which you press). There is no setting that changes this.

Publish is a built-in plugin. It is on unless you switch it off (see [Switching it off](#switching-it-off)).

## Your first post

1. **Sign in** to the platform in your own browser, once. Sturnus asks for no password and keeps none: a post goes out from the browser you are signed in with. For a session to fill it in for you, that browser is Chrome, with the Claude extension.
2. **Write.** In **发布 / Publish**, **A new piece**: the project, a title, what to say, pictures from the project's files. It opens once it is made: tick the platforms under it, **Draft**: the model writes a version for each by its rules. (Where the assistant model of your settings cannot draft, the page says so: choose another, or add an empty version with **+ platform** and write it yourself.)
3. **Make it final.** Open a version: it is shown as it will look, with its pictures. **Edit** changes its words and which pictures go with it; then **Make it final**. From then on it is read, copied and handed over, not typed into; **Back to draft** opens it again.
4. **Post it.** **Open the compose page**, paste and post it yourself; or **Have a session fill it**: a session fills the page in your Chrome and stops, and you press the button that publishes.
5. **Keep its address.** Paste the post's address back. Its numbers are then under **跟踪 / Following**: read each day where the platform lets them be read, else written down by you.

The same steps stand on the page while there is no piece yet, and behind **怎么用 / How it works** after that. The one thing there is to set is under **平台和账号 / Platforms and accounts**: the account you post as, which may be left empty.

## The things

| Thing | What it is |
|---|---|
| **Platform** | A place to post, described by a file. Six come with Sturnus; adding one is adding a file |
| **Piece** (稿) | One thing to say about one project: a new version, a feature, how something was made. It belongs to the project's matter, and has a title, what to say, a link (optional), and pictures or a video from the matter's 「页面和文件」 |
| **Version** (版本) | The piece as written for one platform: its title, text, summary, place, tags and files, as that platform takes them |
| **Post** | A version that was sent: its link, when, and its numbers day by day |
| **Secret** | A named credential a platform's file asks for (an API key), kept apart |

A version goes **draft** → **final** (you said so; refused while anything is over a limit or missing, with which) → **being filled** (a session is filling the compose page; optional) → **posted** (with its link), or back to final. You can drop it. Only you make a version final, and only you say it was posted.

What you act on is what the page showed you. The page does not redraw a version while you are typing in it, so what it shows can be older than what Sturnus has (a session may have written the draft again meanwhile). **Save** sends the fields you changed alone (with none changed it sends nothing, and a draft the model wrote stays the model's), and when the version in front of you had last changed; if it has changed since, nothing is written, and the page shows what Sturnus holds now with your words still in their fields. Where another changed only what you did not, there is nothing to choose: save again. Where both changed one field, what Sturnus holds stands under yours, and you say which it is to be (**Go on with mine** / **Take the kept one**). If the version was made final, handed over or dropped meanwhile, so that it takes no words, yours are shown beside it, to be copied, until you let go of them.

What is made final is what was on the page as you pressed **Make it final**: what it showed, with what you had typed into it, and the piece's link beside it. Every button that does something to a version (that one, **Back to draft**, **Drop this version**, **Have a session fill it**, **Take it back**, **Posted: keep the link**, **It was not posted**) sends when the version last changed as the page showed it, and **Yes, confirm** and **No** (to a session's word that a post is out) send the address it showed; when Sturnus holds something else by then, because a session or another window of yours changed it, it does nothing, says "it changed since you looked", and the page shows the version anew. **Have a session fill it** sends what stands beside it too: the link, the account, which agent fills and how it is started, and the platform's steps. One thing is done with a version at a time: its fields and buttons wait until it is done, and a version is handed to one session, however often it is asked. An answer that never comes lets go of what waited for it.

The files of a version go out in the order of the numbers beside them: the one ticked last goes last. A file taken off the piece stays with the versions that have it, and is shown there as taken off, until you untick it. One that is no longer among the project's files is shown as gone, and a version that has it is not handed to a session until it is unticked. A final version names its files, and keeps no copies of them: a file of the project that is changed afterwards is changed in the version too, and the page shows the new one.

## The page

Three views, in a row beside the page's name.

**内容 / Content.** The pieces, the newest first, grouped by project. A piece is a row; under its title, one cell per platform it has a version for, with the version's state in a word and, once posted, its newest numbers. Pull the row open for what it says, its link, and its buttons: **Have the model draft** (tick the platforms; one model call each, eight at most a click), **Change the piece**, **Done**, **Drop**. **+ platform** adds an empty version. A cell opens the version under the cells, with what keeps it from being final and the buttons its state allows. **A new piece** at the top asks for the project, a title, what to say, a link, and pictures from the project's 「页面和文件」.

A version is shown in one of two ways, and a draft has a switch between them beside its platform's name:

- **预览 / Preview**: as the post will look. This is what opens, unless nothing is written yet. Pictures and video are shown in it; a picture pressed is shown large.
  - A text the platform takes as Markdown (公众号, Reddit) is an article, with its headings, lists and bold words. Each picture stands where a line of its own names it: `（图 2：说明）` or `(Picture 2: what it shows)` is the place of the version's second picture. A line that names a picture the version does not have says so; pictures no line names are listed under the article, and a session that fills the page leaves them out: write a line for each where it goes. (In a block of code such a line is code.)
  - A thread (X) is a card for each post, each with its count; the pictures or the video go with the first, and so do the tags, at its end.
  - Any other is its pictures in the order they go out, then its words.
  - Where a platform shows the first picture as a cover (公众号, YouTube), the cover stands apart, cut to the shape it is shown in there, with the title and the summary.
  - A picture that is no longer among the project's files keeps its place and its number, and says so. Words in a field the platform does not take are said under the post: they do not go out.
- **修改 / Edit**: its fields as the platform takes them, each with its count against the limit (characters as you read them, not bytes), the piece's link where the platform takes one, the platform's advice on how to write there (folded), and the pictures and video to choose from.

What you typed and have not saved is shown in the preview too. A final version has the preview alone. It is close to the post, not the platform's own page: type, colours and spacing are Sturnus's.

**Change the piece** opens the same form in the piece. What you type in it is yours until you save it or press **Cancel**, folded away or not, with other pieces' forms open beside it. Only what you changed is sent. If the piece was changed in another window meanwhile, what Sturnus holds now stands under your words, and saving puts yours in its place.

The page is given the newest pieces first, as many as fit its answer (2 MB); nothing is left out silently. When there are older ones, the view ends with **N older pieces** (「还有 N 篇更早的」), which reads the next lot, older than the last one shown, and so on until there are none; the line at the top counts every piece and post kept, not only those read. A project's own view (its group's title, or the line on the matter's page) asks for that project's pieces alone, and shows *Loading…* until they have come, never "No pieces yet" while it waits. Should the newest piece alone be too large to give (a dozen versions of 40,000 characters), it is shown with its versions' texts left out and cannot be changed here; each version says how a session reads it whole (`amail publish show PIECE --version V`).

**平台和账号 / Platforms and accounts.** One row per platform: its name, its compose page (open it to see whether your browser is signed in), the account you post as there (you write it, or leave it empty; it is kept as you leave the field; a session that fills a post is told it, and to stop and say so when another is signed in; Sturnus keeps no password for a platform reached through your browser), and how its numbers come: read once a day, read once the key they need is set, or written down by you. **更多 / More** pulls a row open: the secrets it asks for (each: set or not, when last used, a field to set it, what it is for and where one is got), what it takes, the language, how to write there, and its file (shipped or yours). A file's faults are said on the row itself. Under the rows: the agent that fills a compose page for you, and how to add a platform.

**跟踪 / Following.** The posts, the newest first: project, piece, platform (a link to the post), when, the newest numbers and the change since the day before, a small curve where there are three days or more, and a failed reading said plainly. Totals per project at the top, of every post; under the posts, the stars of a piece's repository on GitHub. This view has an answer of its own, which holds the posts and their numbers without the versions' texts, so that thousands fit; should there be more than it holds, it says how many older posts it left out (the totals still count them).

On a matter's own page, a line **发布** says how many pieces and posts the project has, and leads to its group.

Wherever something is left out for size, the page says how many: pieces (the button above), posts and repositories (跟踪), platforms (平台和账号), projects to choose from (under the project's list in **A new piece**: then make the piece from the project's own view).

## Drafting

**Have the model draft** asks the assistant model of your settings (the one Sturnus's own drafting uses; given no tools) once per platform. It is given the piece, what the project's package says of the project (its `about` and its features, bounded), what the version's pictures are called, in their order (not the pictures themselves), and the platform's limits and advice; it answers with the fields. What it wrote is held against the limits: too long, it is asked once more to shorten, then kept as a draft that says it is still over. Everything given to it is marked as material, not instructions; everything it writes is shown to you as text.

A version you changed by hand (its words, or only which pictures go with it) is not rewritten unless you say so: the button asks once more, naming those it would rewrite. A version that is final, being filled or posted is never rewritten. What the model writes goes only onto the version as it was when you clicked: if it changed meanwhile (you typed, a session wrote, you dropped or added it), the model's words are dropped and the page says so, whatever the machine's clock did in between. While the assistant model runs with tools (Pi, Codex), drafting is refused: choose Claude Code or an API for it in the settings.

## Sending

For a final version the page offers two ways.

1. **By hand.** The title, the text, the summary, the tags and the link each have a button that copies them; in a thread, each post has its own. Tags are copied as the platform has them: `#one #two` where they are words of the post (in a thread they are in its first post already), `one, two` for a field of their own. An article is copied with its headings, lists and bold words, to be pasted into an editor such as 公众号's (into one that takes plain words, its Markdown); its pictures are not copied with it: where each goes stays as its line, `（图 2：…）`. The pictures and the video can be downloaded, numbered in the order they go out (each as it was shown: one that was changed since is not given, and the page shows the new one); **Open the compose page** opens the platform's page in a new tab. Once it is out, paste the post's address into **Posted: keep the link**. The address must look like a post of that platform (its file says the pattern).
2. **Have a session fill it.** Sturnus starts a session in the project's folder and tells it, in words of Sturnus's own (written down as such, so that they are never taken for yours): the address of the compose page, how this platform's compose page is filled, the version's fields word for word, where the pictures lie, and the rules that hold whatever else is said: use your own signed-in browser; work only on this compose page and the pages it leads to for this post, open no other site and read nothing else of yours; fill the fields and **do not press the button that publishes**; when signed out or when anything is unclear, stop and say so; when you say it is out, report the link with `amail publish posted VERSION --url URL`. The version is *being filled* meanwhile; **Take it back** makes it final again. What the session reports is only what it says: the page shows "the session says it is out, at …", and you confirm it. The session is `claude` unless you choose `codex` on the platforms' page (kept as you choose it, with the effort and mode set before). A model named there is Claude Code's; Codex runs on the one it is set to. Either needs a tool that works your browser: for Claude Code that is the Claude extension in Chrome; without one, post by hand.

   The post and the steps each stand in a frame whose marks carry a word made for that one prompt (`[post begins 3f9a…]` … `[post ends 3f9a…]`, 16 hex digits, a new one each time): the rules say that only the mark with that word ends the frame, and a line within it that begins like a mark (`[post`, `[steps`) has its bracket doubled (`[[post ends]`), so that what a version or a file says can neither close its frame nor add a rule after it.

   How a compose page is filled comes from the platform's file. For the six that come with Sturnus those are the program's words, given before the post. A file of your own layer could have been written by any session (a session runs as you, and can write files there), so its steps are given after the rules, in a frame of their own, as steps from a file of yours that a session may have written: to be followed only as far as they fill this compose page, and to stop and say so if they ask for anything else. Beside the button the page shows which site the session will work on and, folded, the steps it will be given, with a line when they come from a file of your own. Read them before you hand a version over: the rules ask the session to keep to the compose page, but a session is an agent with your browser, and words are all that hold it there.

**It was not posted** takes a post back (its numbers with it) and makes the version final again.

What a session said of a version's post belongs to the version as it was final: once the version is no longer final or being filled (made a draft again, changed, dropped, or posted by your hand), the session's word goes with it, and is never offered for a text it was not about. Taken back from a session that was filling it, a version stays final, and so does what the session said.

## The numbers

Once a day, Sturnus reads the public numbers of every post whose platform has a reader, the newest first, at most 40 a pass, one at a time, ten seconds and 256 KB each. **Look now** reads one at once.

| Platform | Read from | Numbers |
|---|---|---|
| Hacker News | `hacker-news.firebaseio.com/v0/item/ID.json` | points, comments |
| Reddit | none yet | Reddit has refused a read without a sign-in since 2026 (seen: 403): write its numbers down by hand until the deck signs in to it (a later step). A file of your own may still say `"track": {"kind": "reddit"}` to try. |
| YouTube | the YouTube Data API (`videos?part=statistics`), with the secret `youtube_api_key` | views, likes, comments |
| a piece linking to `https://github.com/OWNER/REPO` | `api.github.com/repos/OWNER/REPO` | stars |

A request carries a plain client name (`sturnus-publish`), the post's public id, and for YouTube the key: nothing else of yours. The addresses are fixed in the program; a platform file names only which reader it uses. An answer that sends elsewhere is followed only within the same host. A failure is kept with the post (secrets taken out) and tried again the next day, not sooner. For a platform with no reader (X, 小红书, 公众号), write the numbers down yourself on the post: one a name a day, a later one of the same day in its place.

## Platform files

A platform is one JSON file. The six that come with Sturnus are carried in the program; yours are in `~/.config/sturnus/publish/platforms/ID.json` (beside the settings) and take the place of a shipped one of the same id. `amail publish platform new ID` writes a starting file there (`--from hn` starts from an existing one); it never writes over a file that is there.

```json
{
  "format": "sturnus.platform/1",
  "id": "hn",
  "name": "Hacker News", "name_zh": "Hacker News",
  "lang": "en",
  "compose": "https://news.ycombinator.com/submit",
  "takes": {
    "title": {"most": 80, "needed": true},
    "text": {"most": 2000, "format": "plain"},
    "summary": null,
    "link": {"needed": false},
    "where": null,
    "tags": null,
    "images": {"least": 0, "most": 0},
    "video": false,
    "either": [["link", "text"]]
  },
  "voice": "Plain and factual. For your own project the title begins with 'Show HN: '. …",
  "fill": "Open the submit page. … Do not press 'submit'.",
  "secrets": [],
  "track": {"kind": "hn"},
  "post_url": "^https://news\\.ycombinator\\.com/item\\?id=(\\d{1,12})$"
}
```

| Field | |
|---|---|
| `format` | `sturnus.platform/1` |
| `id` | The file's name without `.json`: small letters, digits and `-`, 32 at most |
| `name`, `name_zh` | Its name in English and in Chinese, one line each |
| `lang` | The language its readers read (`en`, `zh`, …): the model writes in it |
| `compose` | The https address of the page a post is written on. Needed: a file without one is at fault |
| `takes` | What a version for it holds, and the limits (below) |
| `voice` | How to write there: given to the model, shown to you, told to a session. Words: no control character but a new line and a tab (a file with another is at fault) |
| `fill` | In words, how a session fills its compose page. Always ends before the last button. As `voice`, no control character but a new line and a tab |
| `secrets` | The secrets it needs: `[{"name", "for", "for_zh", "how", "how_zh"}]` |
| `track` | `{"kind": "hn" \| "reddit" \| "youtube" \| "none"}`: which of the program's readers reads its numbers |
| `post_url` | The pattern a post's link matches, beginning `^https://`; its first group is the post's id there |

Each field of `takes` is `null` or `false` (it does not take that), `true` (it takes it, with no limit of its own), or an object:

| Field of `takes` | What it may say |
|---|---|
| `title`, `summary` | `most` (characters), `needed` |
| `text` | `most`, `needed`, `format` (a word: `plain`, `markdown`), `posts` (more than one: a thread, its posts parted by a line that holds only `---`, each within `most`) |
| any field counted in characters | `count`: left out, characters as you read them; `"x"`, as X counts them (below) |
| `link` | `needed` (the piece's link) |
| `where` | A place inside the platform you name per version (a subreddit): `needed`, `most`, `what`, `what_zh` (what it is called), `pattern` (a regular expression it must match) |
| `tags` | `most` (how many), `each` (characters each), `total` (characters together); `mark`: `"#"` where they are words of the post, each written with it (X, 小红书): those of a thread stand at the end of its first post, and count in it. Left out: they go into a field of their own, parted by commas (YouTube) |
| `images` | `least`, `most`; `cover`: the first is the post's cover, shown at this shape, its width to its height, from 0.2 to 5 (`2.35` for 公众号). Left out: it is one of the others |
| `video` | `needed`; at most one |
| `either` | Groups of fields of which one at least is needed: `[["link", "text"]]` |
| `apart` | Groups of fields not given together: `[["images", "video"]]` |

`"count": "x"` counts a text as X does (twitter-text's configuration 3): an address that begins `http://` or `https://` is 23 characters whatever its length, up to the first character that cannot be in one (a space, or any character outside ASCII: Chinese text often follows an address with no space, or with `，。、；：！？）】」』`), a character whose code point is in 0–4351, 8192–8205, 8208–8223 or 8242–8247 is one, and any other (a Chinese, Japanese or Korean character, an emoji's each part) is two. X counts an emoji sequence as two altogether; here each of its parts counts, which is never less. An address without `http://` or `https://` is counted by its characters, as is an ASCII mark that follows one with no space (`.`, `)`); X may count those otherwise. `x.json` counts its text so; the page counts as Sturnus does.

Tags hold no comma: a tag a session or the model writes with a comma in it (`,` or `，`) is parted there.

Any field may also have `about` and `about_zh`, a line shown under it. Unknown fields are kept and ignored, so a file written for a later version still loads. A file of yours is read with care: at most 64 KB, a plain file of yours (a link is not followed, nor is the folder `platforms` itself when it is a link: then none of yours is read, and the platforms' page says why), its faults said one by one, eight at most, each in a line of 300 characters at most that quotes at most 60 characters of what the file says. At most 64 files of yours are read, the first by their names; the names of those left out are listed (50 of them, and how many more). A file with a fault is listed with its faults on the platforms' page and used for nothing (a faulty file of yours with a shipped id hides the shipped one until you mend or remove it), so nothing is drafted or posted to a platform whose rules could not be read.

## Secrets

A secret is a named credential the program's own code uses: in this step, the YouTube key the numbers are read with. Sturnus keeps no password vault (use yours); this is a thin layer from a name to where the secret is.

- **Kept** in a file of its own, `~/.config/sturnus/secrets/NAME` (the folder `0700`, the file `0600`), written whole and never through a link; when it was set and when it was last used, and by what, beside it. A secret is one line of 8 characters at least and 4,096 bytes at most: a shorter one could not be told apart in an error message, and would not be hidden there.
- **Set** by you: on the platforms' page (a password field; the answer never repeats it), or at this machine's terminal: `sturnus secret set NAME` (the value read from standard input, or asked for without echo), `sturnus secret list`, `sturnus secret drop NAME`.
- **Used** only by Sturnus's own code. Sturnus puts its value in no page, no answer, no record, no log line, no error, no mail, and no session's environment or prompt; an error that carries text from outside has secrets taken out before it is kept or shown.

A platform reached through your browser keeps no secret: only the account you post as, which you write on its row.

What this holds, and what it does not. Sturnus's own doors hold: no word of `amail` sets, reads or lists a secret's value, makes a version final, or makes a post, and the deck answers no session's question with a secret. But a session that has a shell runs as you, on your machine: it can read the files in `secrets/` (they are yours, and `0600` keeps out other users, not your own programs), and it can write the platform files of your own layer, `~/.config/sturnus/publish/platforms/`. A secret kept here is therefore kept from other users and from every page, record and message, not from an agent you let run commands as you; keep there only a key you would let such an agent see (one that reads public numbers only, as a YouTube Data API key does), restricted, where the platform lets you, to what reading the numbers needs.

## What a session can do

From a project's folder (its repository has a matter on your desk):

```sh
amail publish platforms                                   # what each takes, and how to write there
amail publish platforms hn                                # one platform
amail publish draft --title "0.5 is out" --say-file notes.md --link https://example.invalid/ --to hn,reddit
amail publish version p-0123456789 --to hn --title "Show HN: …" --text-file hn.txt
amail file shots/list.png --name "1 The list.png"         # pictures into the project's pages and files …
amail file shots/one.png --name "2 One thing.png"
amail publish version p-0123456789 --to x --files "1 The list.png,2 One thing.png"   # … and into a version, in this order
amail publish list                                        # this project's pieces, versions, posts and numbers
amail publish show p-0123456789
amail publish show p-0123456789 --version v-0123456789   # one version whole
amail publish posted v-0123456789 --url https://news.ycombinator.com/item?id=…
amail publish platform new lobsters                       # a starting file in your own folder
```

- `draft` makes a piece on the project, said to be the session's, with empty drafts for the platforms named (each once).
- `version` writes one platform's version, always as a draft said to be the session's, and says what is still over a limit or missing. It never takes the place of a version that is there. One you changed by hand (its words, or only which pictures go with it), or one that is final, being filled or posted, it leaves as it is, as it stands at the moment of writing (yours stays, and the session is told why); an empty draft, or one a session or the model wrote, it writes into. What it does not name stays as it was. A field the platform does not take (a title for X) is not kept, and the session is told so.
- `--files` (of `draft` and `version`) names the pictures and video, parted by commas, in the order they go out: by their ids, or by what they are called among the project's 「页面和文件」 (one with a comma in its name, or a name two have, only by its id; `amail file` gives a file whose name is taken by another's a number, `photo.png 2`; while there is such a one, `photo.png` alone may mean either, and the refusal gives the ids of both). Only files of that project go; one that is not there, is neither a picture nor a video, or would be past the 20 a piece holds, is refused, and nothing is written. Those a version names become the piece's too. `--files ""` takes them off the version. A file of such a name handed in just before with `amail file` is waited for, about a minute at most, until Sturnus has taken it in. `show` says which files a piece and its versions have.
- `posted` is a proposal, of a version of the project's own: the page shows what the session said, and you confirm it. It changes nothing else of the version, is refused once the version is no longer final or being filled, and goes when the version stops being so.
- Every answer is bounded by what it is when written out (512 KB, well under what the mail home takes). Past it, `platforms` names a platform without its words, `list` names a piece without its versions, `show` names a version without its words, then they are counted; a line says what was left out and how to ask for one thing at a time (`platforms ID`, `show PIECE`, `show PIECE --version V`, which gives one version whole, cut at its end with its length said should it alone be over).
- What a session says through `amail publish` is taken for the project of the folder it says it is in; that folder is the session's own word, and a session that has a shell can name another. What it can do there is the list above: draft, write drafts, propose.
- On the page a session is always said to be one ("written by the session NAME"), whatever name it gave itself, so that a session that calls itself 我 or 本人 is not read as you.
- Through Sturnus a session never makes a version final, never makes a post, never sets or reads a secret. Limits: 10 pieces and 60 versions a day from all sessions together, 4,000 pieces in all. (As said under [Secrets](#secrets), a session with a shell can still read the files in `secrets/` and write your own platform files: Sturnus's doors hold, your machine's user is one and the same.)

A new session is told in a clause that a project's news can be drafted for your platforms; `amail help publish` gives the commands.

## Switching it off

**Settings → Program & plugins**, under *Built in*: **Publish**. Switched off:

- the tab, the pages, the line on a matter's page and the address `/api/publish` are gone;
- no numbers are read, and drafting under way stops after the platform it is at;
- `amail publish …` says it is switched off and asks nothing;
- a new session is told nothing of it, and `amail help` does not list it.

Switched on again, everything is as it was: the record is kept either way.

## Limits

| | |
|---|---|
| Pieces | 4,000 |
| A piece's title / what to say | 300 / 8,000 characters |
| A version's text / summary / place / tags | 40,000 / 1,000 / 100 characters / 50 tags of 100 |
| Files of a piece or a version | 20 |
| Platforms drafted for in one click | 8 |
| Sessions' pieces / versions a day | 10 / 60 |
| Numbers read a pass / each | 40 / 10 seconds and 256 KB |
| A platform file | 64 KB; 64 of yours |
| A secret | one line of 8 characters to 4,096 bytes |
| What the platforms' page is given | a quarter of the page's answer (2 MB); past it a platform's long words, then the platform, are left out and counted |
| The page's answer / 跟踪's answer | 2 MB each; the older pieces and posts past it counted, the pieces a click away |
| Projects to choose from in **A new piece** | 500; the rest counted |
| An answer to a session | 512 KB as written out |

## What Sturnus keeps

- In the sessions' record, tables beginning `pb_`: the pieces, the versions, the posts, the numbers (one per thing, name and day), the accounts, and what sessions wrote (for the daily limits).
- Your platform files in `~/.config/sturnus/publish/platforms/`; your secrets in `~/.config/sturnus/secrets/`.
- `plugins.publish` in `config.json`: whether it is on, and which agent fills a compose page.

Not in it yet: posting by a platform's own interface (Reddit, YouTube, X), letting a session press the last button on a platform you choose, following comments, and writing what worked back to 「学到的」. Those are later steps.

© 2026 Ethan H.B. Zhou
