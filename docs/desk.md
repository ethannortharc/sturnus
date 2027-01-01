# A visual guide to Desk

[Back to the README](../README.md) · [Watch the project tour](media/v0.50.0/explore.mp4) · [Watch feedback become a task](demo.md#desk)

You asked for per-key rate limits. One agent implemented them, another reviewed them, and you have a question before releasing. **If the API rejects a request, will the client know when to retry?** Here’s how to check in Sturnus.

## Arrange your desk

Start with **Matters** on the left and **Said today** on the right. Open your console in the middle. On a wide screen you can drag a card by its header, stack it with another, and switch between their tabs. Pin a waiting list to keep it visible after the last prompt clears. Your browser remembers the layout.

Select a project to see its sessions, your tasks for it, what has changed, and what happened lately. **Record** holds what is settled and what is still open; **Files** its pages and files. The [Desk walkthrough](demo.md#desk) shows how to go from a request to the agent’s report and the running console.

## Project maps

In **Overview**, find `atlas-api` under **How far the needs are met**. Seven requirements are complete and three are still in progress. Open the project, select **Under way**, and pick the requirement about wait time. The lines connect it to **Rate limits per key** and the two modules that implement it.

![The selected client requirement connects to Rate limits per key, then to Routes and Rate limits.](media/v0.50.0/needs.webp)

In **Architecture**, play **A key over its limit**. The route asks the limiter for a wait time, then returns HTTP 429 with a `Retry-After` header. You can replay the four steps without sending a request.

![The architecture diagram highlights the path from Clients to Routes, through Rate limits, and back to Routes.](media/v0.50.0/flow.webp)

Select **Rate limits**. The panel lists the file `src/limits.rs`, the `Limits::check` interface, the caller, and an open issue about whole seconds. You now know where to start reviewing.

![Rate limits shows its source path, the rounding issue, and the interface that returns a wait time.](media/v0.50.0/module.webp)

**Set this up in your repository.** The diagrams come from the project’s [Package](package.md). Ask your agent to describe the project using `amail pack format`, including at least one need, its feature, and a flow through the modules. If it saves the result as `docs/package.json`, run these commands from the repository root.

```sh
amail pack check docs/package.json
amail pack docs/package.json
```

Sturnus can [update parts of the description from commits](package.md#keeping-it-current). Keep the needs and flows current when the product changes.

## Requests and decisions

**Intel → Carried out** lets you look up a request by what you said. Filter by **Under way**, find the review request, and select **See the turn** to read it in context. Use **Change** if Sturnus associated it with the wrong project.

![Five requests still under way, each with its project, agent session, and link to the turn.](media/v0.50.0/requests.webp)

**Intel → Align** shows what changed since your last review. Here the agents chose to round up in the HTTP response. Expand **Decided** and **What is open**, then answer the questions you care about. **Check** compares your answers with the project record and highlights differences. If you disagree with an agent’s decision, **Overturn** quotes it in the project input so you can write a correction before sending.

![Align shows two waiting sessions, decisions made on the user's behalf, and a check on who chose the rounding rule.](media/v0.50.0/align.webp)

## Shared memory

Use **Intel → Remembered** to inspect rules, decisions, skills, and tools. **Intel → Learned** shows notes agents left for future sessions. In this example, the note distinguishes the precise wait time inside the limiter from the whole seconds sent to clients.

![Learned groups project notes by repository and offers Set aside and Rewrite controls for each.](media/v0.50.0/learned.webp)

Agents write notes with `amail learn` and search them with [`amail find`](record-for-agents.md). Choose **Rewrite** to correct a note or **Set aside** to retire it.

## Run a team

Suppose you want to display the retry time in the console, cover the HTTP response with a test, and update the docs. Open the project in **Matters**, select **···**, and choose **A team**. Select a [workflow](workflows.md), set the goal, choose how many agents can work at once, and enter a check command.

![The team form specifies three concurrent agents and cargo test -p atlas-api as the check.](media/v0.50.0/team.webp)

Teams use Claude Code. A planner splits the work, workers edit separate Git worktrees, and the check runs on the combined changes before each merge into the team branch. A final agent reviews the result against the goal. You decide when to merge into your main branch. **Intel → Workflows** shows the steps and rules behind each workflow.

## Scheduled sessions

Use **By the clock** to start a fresh session every day, on weekdays, or at an hourly interval. Choose the folder and agent, then write the prompt. Here a weekday check asks for yesterday’s commits, test failures, and open tasks. You can reopen the session after its terminal stops.

![The schedule form is set to start a Claude Code release check at 9 a.m. on weekdays.](media/v0.50.0/schedule.webp)

## Apps

Hand a local tool to [Apps](apps.md) to keep it running. Check its latest status, open it, or deploy an update from its row. A monitor can [alert a named session](apps.md#what-an-app-says) when it needs attention.

![Apps lists the running Atlas console and notes preview, with their latest status and controls.](media/v0.50.0/apps.webp)

Open the Atlas console and use **Point and say** to pin feedback to the count of over-limit keys. Choose **Keep as a task** to put it on the board, or **Tell its session** to send the remark now. [Follow the clicks](demo.md#desk).

## Briefings

Read a [daily briefing](operations.md#briefings) based on conversations and tasks, or zoom out to a week, month, or year. In **Overview**, press **Cost** in the row of today's figures to see which projects, sessions, and models account for the most usage.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/v0.50.0/cost-dark.webp">
  <img src="media/v0.50.0/cost-light.webp" alt="Two atlas-api sessions account for $70.22 of the $126.02 estimated total in this sample.">
</picture>

[Cost estimates](usage.md#what-the-agents-work-costs) use Claude Code and Codex token counts at API list prices. Your bill may differ.

## Publish

Once the feature ships, turn one release note into versions for different audiences. In [Publish](publish.md), the Hacker News version is final while the Reddit draft still needs review. You edit each version and send it yourself. Sturnus can track the links and public engagement afterward.

![A draft Reddit post about per-key rate limits alongside a finalized Hacker News version.](media/v0.50.0/publish.webp)

*These screenshots use the Sturnus 0.50.0 interface with sample data. The team and schedule forms show setup only. No team was launched, schedule enabled, or post sent.*
