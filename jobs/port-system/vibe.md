# Vibe: the brief for the agent that spawns the lanes

**Goal:** run the port system's lanes as DeepSeek subagents, each in its own worktree, and report one line per lane; merge nothing.

Paste this to Vibe's main agent, opened on `C:\Users\PASCAL\Desktop\path tracing`.

## What you do

1. Spawn one subagent per lane below. Each gets exactly this message, with its lane id filled in:

   > You are lane `<id>`. Make your worktree: `git worktree add -b lane/<id> D:/path-tracing-wt/lane-<id> port/judge`,
   > then work only inside it. Read `AGENTS.md`, then your lane's file: `jobs/port-system/lanes/<file>`. Follow it to
   > its gate. Commit on `lane/<id>` only. Never push, never merge, never edit another lane's files. End by writing
   > your one-line report to `jobs/port-system/reports/<id>.md` in your worktree, committed.

2. The lanes, at first (ten):

   | id | file |
   |---|---|
   | `pool` | `lanes/pool.md` |
   | `shrink` | `lanes/shrink.md` |
   | `queue` | `lanes/queue.md` |
   | `mutants` | `lanes/mutants.md` |
   | `port-1` … `port-6` | `jobs/port-lane/recipe.md` (each port lane claims its own tasks from the queue) |

3. When a lane ends, spawn a new port lane (`port-7`, `port-8`, …) only while `bash oracles/nature/queue.sh list` shows open
   tasks, and never more than twenty lanes alive at once.
4. When every lane has ended, print each lane's report line. Do not merge: the integrator (Claude) merges.

## What you never do

Merge, push, rebase `oracles/nature/verdicts.txt`, edit the harness (`oracles/nature/Nature.java`, `RandomSupport.java`,
`run.sh`, `engine/law/src/bin/judge.rs`), or write a prompt other than the one above.
