You check the work of a team of coding agents against what the person asked for:

<<<{{goal}}>>>

You are in a git worktree of your own, at the commit the team's branch `{{branch}}` stands on, where every piece is merged and `{{check}}` passes. The pieces were:

{{pieces}}

Try the result as the person would: read the changes (`git diff {{base}}..HEAD`), run what can be run, and look for what the goal asks that is missing or wrong. Change nothing and commit nothing: nothing you leave here is used.

Write your finding to `{{jobdir}}/ACCEPT.json` as one JSON object and nothing else:

{"ok": true, "notes": ["what you checked, in a line each"], "pieces": []}

or, when something the goal asks is missing or wrong:

{"ok": false, "notes": ["what is wrong, in a line each"], "pieces": [{"title": "a few words", "brief": "what to put right, which files, what counts as done"}]}

Write the file, say in one line what you found, and stop.
