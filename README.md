<div align="center">
  <img src="web/icon.svg" width="64" alt="">
  <h1>Sturnus</h1>
  <p><strong>Manage Claude Code, Codex, and Cursor in one local dashboard.</strong></p>
  <p>See which agents need you, trace a request to the code, and pick up a session where you left off.</p>
  <p><a href="#desk">Desk</a> · <a href="#sessions">Sessions</a> · <a href="#quick-start">Quick start</a> · <a href="docs/desk.md">Visual guide</a> · <a href="https://github.com/ethannortharc/sturnus/releases/latest">Download</a></p>
</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/desk-dark.webp">
  <img src="docs/media/v0.50.0/desk-light.webp" alt="Desk shows four projects beside a running API console and today's requests, each with its status and responsible session.">
</picture>

**Desk** groups work by project, even when several agents share it. **Sessions** takes you into a specific conversation, terminal, and Git diff.

## Desk

### What needs my attention?

Open **Waiting on you** to answer a blocked agent, or **Done, not read** to catch up on finished work. On a wide screen, drag cards side by side to keep an app, your projects, and today’s requests in view.

Ask the bot *“What did we decide about Retry-After?”* for an answer with sources. To assign work, pick the project in the input bar. Sturnus can [route your request](docs/operations.md#matters) to a running session, resume one, or start a new one.

Switch to **Overview** to compare repositories. Here, two projects need input, `pocket-cli` has uncommitted files, and `atlas-api` meets seven of ten requirements.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/overview-dark.webp">
  <img src="docs/media/v0.50.0/overview-light.webp" alt="Overview compares activity, Git status, deployment addresses, requirements, and open issues across projects.">
</picture>

### Who decided how retries should work?

A client hits a rate limit. How long should it wait? Open **Needs and features** to find the feature behind that requirement. Follow the API call in **Architecture** to see the rate limiter’s source path and open issue.

In [**Intel**](docs/desk.md#requests-and-decisions), **Carried out** links your original request to the exact conversation turn. **Align** shows who chose to round up the wait time in the HTTP response.

[![Follow a requirement from Overview through the architecture to src/limits.rs, then review requests and decisions in Intel.](docs/media/v0.50.0/explore.gif)](docs/media/v0.50.0/explore.mp4)

[Watch the project tour · 28 seconds](docs/media/v0.50.0/explore.mp4) · [Step by step](docs/demo.md#project-walkthrough) · [Set up the diagrams](docs/desk.md#project-maps)

The diagrams come from a **Package**, a project description that you or an agent can maintain alongside the code.

### Explore the top bar

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/desk.md#apps"><strong>Apps</strong></a><br>
      Keep a local console running and let a monitor alert a session.
      <p><a href="docs/desk.md#apps"><picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/apps-dark.webp">
        <img src="docs/media/v0.50.0/apps.webp" alt="Two local apps with status updates and controls to deploy, stop, or open each one.">
      </picture></a></p>
    </td>
    <td width="50%" valign="top">
      <a href="docs/desk.md#briefings"><strong>Briefings</strong></a><br>
      Read daily and weekly reports. Compare estimated API costs by project.
      <p><a href="docs/desk.md#briefings"><picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/cost-dark.webp">
        <img src="docs/media/v0.50.0/cost-light.webp" alt="Estimated costs for Claude Code and Codex by project and session.">
      </picture></a></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/desk.md#shared-memory"><strong>Intel</strong></a><br>
      Review what agents learned and correct a note before the next session uses it.
      <p><a href="docs/desk.md#shared-memory"><picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/learned-dark.webp">
        <img src="docs/media/v0.50.0/learned.webp" alt="Project lessons that you can rewrite or set aside.">
      </picture></a></p>
    </td>
    <td width="50%" valign="top">
      <a href="docs/desk.md#publish"><strong>Publish</strong></a><br>
      Draft a release post for each platform, edit the text, and send it yourself.
      <p><a href="docs/desk.md#publish"><picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/publish-dark.webp">
        <img src="docs/media/v0.50.0/publish.webp" alt="The same release has a Reddit draft and a final Hacker News post.">
      </picture></a></p>
    </td>
  </tr>
</table>

### Give agents work

- **Review an app.** [Point and say](docs/demo.md#desk) turns a remark on a live preview into a board task. [Watch the 36-second demo](docs/media/v0.50.0/desk.mp4).
- **Work in parallel.** [A team](docs/desk.md#run-a-team) splits a goal across Claude Code worktrees and tests the combined changes before you merge.
- **Repeat a check.** [By the clock](docs/desk.md#scheduled-sessions) can start a fresh session every weekday to review yesterday’s commits.

## Sessions

Open a waiting prompt from Desk or browse sessions by branch. Here, Claude Code is waiting to run tests while Codex reviews the same worktree. Expand **Changes** to read the diff beside the conversation.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/v0.50.0/branch-dark.webp">
  <img src="docs/media/v0.50.0/branch-light.webp" alt="Claude Code and Codex share the feat/usage-limits worktree, two commits ahead of main with one uncommitted file.">
</picture>

Reply in the browser when the terminal is attached, or in the original window otherwise. After a session stops, choose **Go on** to resume it or **Go on with another agent** to edit the handoff and share the transcript.

[Watch a two-agent review · 27 seconds](docs/media/v0.50.0/review.mp4) · [Try it with amail](docs/demo.md#branch-review) · [File conflict alerts](docs/operations.md#sessions-that-change-the-same-files)

*The demos show Sturnus 0.50.0 with sample projects and simulated sessions. The GIF plays at double speed.*

## Quick start

On **macOS or Linux** (Intel or ARM), install and sign in to at least one supported agent CLI. Add **tmux** or **Zellij** to launch and resume sessions from the browser.

Unpack the `sturnus-*.tar.gz` archive from the [latest release](https://github.com/ethannortharc/sturnus/releases/latest). Run these commands in the extracted folder.

```sh
./sturnus install
export PATH="$HOME/.local/bin:$PATH"
sturnus token
sturnus open
```

The installer adds `sturnus` and `amail`, registers agent hooks, and starts a service under your user account. Sign in at [127.0.0.1:7788](http://127.0.0.1:7788) with the printed token.

Start your agent in a repository and ask *“Compare this branch with main. Which changes need tests?”* Select the request in **Desk → What you said today** to find the session. From a terminal, `sturnus ls` lists sessions and `sturnus open 2` opens session 2.

[Build from source](docs/operations.md#building) · [Upgrade or uninstall](docs/operations.md#install) · [Phone alerts](docs/operations.md#push-to-the-phone) · [Automatic resume](docs/operations.md#sessions-that-last)

## Data and access

Sturnus stores session history on your machine. With Tailscale, you can connect from [your other devices](docs/operations.md#from-another-computer). Set `"tailnet": false` for localhost-only access.

Summaries, briefings, and the bot send relevant context to the configured CLI or model provider. The defaults use Claude Code. Choose a provider in **Settings → Assistant & models** and review [what gets sent](docs/operations.md#data-sent-to-providers).

## License

[MIT](LICENSE). Bundled xterm.js uses the MIT license. Bundled fonts use the [SIL Open Font License](web/fonts/OFL.txt).
