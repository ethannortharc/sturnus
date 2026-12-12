# Sturnus 0.50.0 · English README media

## Brief

Show a developer who has several terminals open how to find one blocked session, check the work and recover a decision later. Keep a single example throughout. The rate limiter returns fractional seconds. The HTTP response needs whole seconds. The project records where to round up.

The [project walkthrough](../docs/demo.md#project-walkthrough) follows a client requirement from Overview to the modules, the issue, and the decision. The [Desk walkthrough](../docs/demo.md#desk) follows that project from a request to a report, a live preview and a new board task. The [Sessions walkthrough](../docs/demo.md#branch-review) follows the implementation and review. All three use the same sample data in separate trials.

## Capture

The three walkthroughs use separate runs of the same sample workspace. The browser connects to a local Sturnus 0.50.0 service with fictional project data and stand-ins for the agent CLIs. Browser actions drive the real interface. The videos add chapter titles and a visible pointer. The [versioned media](../docs/media/v0.50.0/) include silent MP4s, animated previews, and lossless screenshots.

## Deliverables and checks

| File | Format | Size in bytes |
| --- | --- | ---: |
| `branch-light.webp` | 2720 × 1620, lossless | 369,576 |
| `branch-dark.webp` | 2720 × 1620, lossless | 396,204 |
| `desk-light.webp` | 2720 × 1620, lossless | 1,214,246 |
| `desk-dark.webp` | 2720 × 1620, lossless | 799,388 |
| `cost-light.webp` | 2612 × 988, lossless | 57,210 |
| `cost-dark.webp` | 2612 × 988, lossless | 58,500 |
| `context.webp` | 1360 × 810, lossless | 111,614 |
| `remark.webp` | 1360 × 810, lossless | 82,578 |
| `desk.mp4` | 1440 × 952, H.264, 25 fps, 35.68 s, silent | 3,791,780 |
| `feedback.gif` | 1008 × 666, 10 fps, 12.8 s | 4,298,202 |
| `review.gif` | 1008 × 666, 10 fps, 13.6 s | 4,666,830 |
| `review.mp4` | 1440 × 952, H.264, 25 fps, 27.28 s, silent | 1,757,500 |
| `explore.mp4` | 1440 × 952, H.264, 25 fps, 27.56 s, silent | 1,230,941 |
| `explore.gif` | 1008 × 666, 10 fps, 13.8 s | 3,262,394 |

- The [visual guide](../docs/desk.md) and README add two Overview stills, ten detail views and three dark variants for the top bar, all 2720 pixels wide, lossless WebP. Checked the six chapters of the project video and its double-speed GIF. The apps and post are local examples. No deployment, scheduled job, or post was triggered.
- The trial served the shipping UI on loopback. Its seven simulated sessions covered four sample repositories. The captures passed checks for private strings, external requests and browser errors. The film adds a pointer, click feedback and a chapter frame outside the dashboard.
- Inspected the stills and sampled all eight Desk chapters and all six Sessions chapters, including both GIFs. Tested the local Markdown preview at 390 and 1160 pixels in both color schemes, checked relative links and decoded all three MP4s in Chromium.
- Saving the pinned remark added exactly one task to the sample workspace. Verified its title under **Waiting** on the Desk board and checked the API total rose from 12 to 13.
- The Sessions walkthrough opens a prompt with no attached terminal. You would answer in the original window. It demonstrates navigation and review only. No live agent, model request, team launch, approval or message delivery was needed.

## Notes for the next capture

The default Changes panel clips the example header, so the recording widens it with the built-in drag handle. The cost screenshot uses the bounds of the two tables to keep the whole comparison visible. The seed restores readable Codex names before creating tasks and posts. A simulated session cannot start a team, so the sample omits that step.
