# Sturnus in motion / 操作演示

[English README](../README.md) · [中文 README](../README.zh-CN.md) · [0.13.1 操作演示](#earlier-workspace-tour)

## Project walkthrough

[Watch the 28-second project tour](media/v0.50.0/explore.mp4) · [Double-speed GIF](media/v0.50.0/explore.gif) · [Visual guide to Desk](desk.md)

A client needs to know how long to wait after a rate limit. Follow that requirement through the sample project’s [Package](desk.md#project-maps), then check what the agents decided.

| Time | What to look for |
| --- | --- |
| 0:00 | **Overview** compares four projects. Select `atlas-api` under **How far the needs are met**. |
| 0:04 | Under **Needs and features**, filter by **Under way**. The wait-time requirement leads to **Rate limits per key**, then to **Routes** and **Rate limits**. |
| 0:10 | Open **Architecture → A key over its limit**. Watch the path from the client through both modules and back to the HTTP response. |
| 0:15 | Select **Rate limits**. Its panel lists `src/limits.rs`, the interface, and an issue about rounding. |
| 0:18 | In **Intel → Carried out**, select **Under way**. The review request is linked to `atlas-review`. |
| 0:22 | Open **Intel → Align**. Expand the decisions made for you and check who decided to round up in the HTTP response. |

## Desk

[Watch the 36-second Desk demo](media/v0.50.0/desk.mp4) · [Feedback preview](media/v0.50.0/feedback.gif) · [Capture notes](../.demo-studio/english-050.md)

In `atlas-api`, the console shows which keys are over their limit, but leaves out when they can retry. The walkthrough follows a request from the project history to the running console, then turns an observation into a task.

| Time | What to look for |
| --- | --- |
| 0:00 | Look across four projects on **Desk**. The console sits beside the requests in **What you said today**. |
| 0:03 | Select `atlas-api` in **Matters**. The next step needs permission to run the test suite. |
| 0:07 | Open the earlier review request. Expand **Settled**, **Still open** and **Sessions** to see the decision, outstanding work and agents involved. |
| 0:13 | Under **Pages and files**, open the Markdown report the agent left for the project. |
| 0:15 | Type *Open Atlas console* in the project input. The saved page opens inside Sturnus. |
| 0:20 | Select **Point and say**, click beside the count of keys over their limit and enter *Show when each key can retry.* |
| 0:27 | Choose **Keep as a task**. The remark is saved for later. No agent receives a message. |
| 0:32 | Return to **Desk → Board**. The new task appears in **Waiting**. |

The GIF covers the last four steps at 1.6× speed. The recording uses an isolated Sturnus 0.50.0 service, a local example app and simulated sessions. The saved remark and task are real changes to the sample workspace.

### Inspect the project without playing the video

![The original request and Codex response alongside the project's settled decisions, open tasks, sessions, report and app.](media/v0.50.0/context.webp)

**One place to pick up the work.** The reply sits in the middle. On the left, expand **Sessions** to see everyone who worked on this project. On the right, follow **The next step is yours** to the waiting agent, or open a report in **Pages and files**.

![A numbered pin on the Atlas console links the count of over-limit keys to a remark asking for retry times.](media/v0.50.0/remark.webp)

**Two ways to act on a remark.** Choose **Tell its session** to pass the comment to the agent, or **Keep as a task** to put it on the board for later. The video takes the second path.

## Branch review

[Watch the 27-second review](media/v0.50.0/review.mp4) · [Double-speed GIF](media/v0.50.0/review.gif) · [Capture notes](../.demo-studio/english-050.md)

The English README shows Sturnus 0.50.0 running on an isolated local service. The projects, agent events, discussions and costs are examples. The recording follows real clicks in the dashboard. Local stand-ins replace the model CLIs. No messages or approvals were sent during the recording. The video is silent, with six chapter captions and a visible pointer.

| Time | What to look for |
| --- | --- |
| 0:00 | Two sessions share the `feat/usage-limits` worktree. One is waiting and the other is working. |
| 0:03 | Open `atlas-limits`. Claude Code wants to run `cargo test -p atlas-api`. Under **Changes**, expand `docs/limits.md` and widen the panel to read the HTTP 429 behavior. |
| 0:13 | Open `atlas-review`. Codex flags the difference between a fractional wait time and the whole seconds the client expects. |
| 0:17 | Search for `atlas-api` and select the project among the matching sessions and conversations. |
| 0:21 | Open **Channels**. The agents discuss rounding up when the route writes the header and keeping the limiter precise. |
| 0:25 | Return to **Overview**. The project's **Decisions** panel records the rule for future sessions. |

### Ask a second agent to review a branch

A running Claude Code session can use the bundled `amail` CLI to start a Codex review and receive the answer in its conversation.

```sh
amail session start --agent codex \
  --here "Review Retry-After rounding.
  Report findings without edits."
```

`--here` shares the checkout, including uncommitted files. The reviewer still has permission to edit files. For parallel implementation, use `--worktree` to give the second agent a separate branch and folder. See [bringing in another session](workflows.md#one-more-session-asked-for-by-a-session) and [worktree setup](operations.md#new-worktrees-ignored-files-brought-over-a-setup-command).

## Earlier workspace tour

[Full MP4 / 完整视频](media/v0.13.1/walkthrough.mp4)

The 36-second video follows one task through the actual Sturnus **0.13.1** frontend. The [earlier GIF](media/v0.13.1/walkthrough.gif) shows the same sequence at **2× speed** (about 18 seconds). Both are silent; chapter captions are part of the video.

36 秒视频沿着一项工作浏览 Sturnus **0.13.1 的真实前端**。README 中的 GIF 是同一段操作的 **2 倍速版本**，约 18 秒。两者均无声，视频内含章节说明。

## What you are seeing / 画面说明

All projects, paths, agent names, messages, reports, and task results are fictional sample data. The capture uses the repository's unmodified frontend with local API fixtures. Clicks, keyboard search, tabs, and page navigation operate the real interface. No agents are run, messages sent, terminals controlled, or model calls made during the recording. This is a UI walkthrough, not evidence of a completed coding task or a delivery test.

项目、路径、Agent 名称、消息、报告和任务结果均为虚构的示例数据。拍摄使用仓库中未经修改的前端，由本地固定数据响应 API。点击、键盘搜索、标签切换和页面跳转都在真实界面中完成。录制过程不运行 Agent、不发送消息、不操作终端，也不调用模型；它展示界面操作，不代表一次真实编码任务或消息投递测试。

## Walkthrough / 文字版

Times are approximate. 时间为近似值。

| Time | Action and purpose | 操作与用途 |
|---|---|---|
| 00:00 | Start on the Studio dashboard: one session needs review, two agents are working, and three work items remain in progress. | 从 Studio 仪表盘开始：一个会话待验收，两个 Agent 工作中，三个工作项仍在进行。 |
| 00:04 | Open Work items, then atlas-api. See branch progress and the two sessions sharing the usage-limits worktree. | 打开工作项，再进入 atlas-api，查看分支进度和共用 usage-limits worktree 的两个会话。 |
| 00:11 | Open release-review, then Conversation, to read the sample review context. | 打开 release-review，再进入对话，阅读示例检查记录。 |
| 00:18 | Switch to Report for the goal, completed work, decisions, and next step. | 切到报告，查看目标、已完成事项、决定和下一步。 |
| 00:22 | Press Cmd+K, search for api-builder, and open it. Sub-agent activity appears beneath the parent session. | 按 Cmd+K 搜索 api-builder 并打开；子 Agent 活动列在父会话下方。 |
| 00:27 | Return to the project and open Channels to read the shared release discussion. | 返回项目并打开讨论区，阅读共享的发布讨论。 |
| 00:32 | Return to the workspace dashboard. | 返回工作区仪表盘。 |

## Stills / 截图

### Workspace / 工作区

![Studio dashboard with a review request and work-item progress.](media/v0.13.1/workspace.png)

### Project / 项目

![atlas-api project with worktrees, agent sessions, decisions, and an output reference.](media/v0.13.1/project.png)

### Channel / 讨论区

![Shared project discussion with agent identities, a mention, and a user decision.](media/v0.13.1/channel.png)

## Production / 制作

Screenshots are 2880 × 2000 PNGs. The video is 1440 × 1000 H.264 MP4; the GIF is 1008 × 700. Media is versioned under `docs/media/v0.13.1/` so future UI changes can get a new capture set.

The [capture runbook](../.demo-studio/runbook.md), [fixture data](../.demo-studio/source/v0.13.1-readme/fixtures.cjs), [capture script](../.demo-studio/source/v0.13.1-readme/capture.cjs), and [export script](../.demo-studio/source/v0.13.1-readme/export.py) are included for reproduction. Production tools are separate from Sturnus's runtime dependencies.
