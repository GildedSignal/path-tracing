# The pipeline

Parallelism is bounded by verification, not by agents. So: one branch per generator, one gate per
branch, one merge queue. Nothing writes in a worktree another agent is using.

## Lanes

| lane | who | does |
|---|---|---|
| generator | one agent per generator | works in its **own** worktree from the session HEAD, on branch `w2/<name>`, commits only when `cargo test -p law` is green there, never pushes |
| gate | one agent, reused | takes a branch name, builds it, runs `--lib`, `--test jar`, `--test replay`, returns one verdict line and the exact failing row if any |
| integrator | the session agent | merges gate-blessed branches into the session worktree, one at a time, rebuilding between; owns `map/` and the yardstick |

## Branch protocol

1. `git worktree add D:/path-tracing-wt/w2-<name> -b w2/<name> <session HEAD>` — never work in the
   session worktree, never branch off another lane's work.
2. `CARGO_TARGET_DIR=D:/path-tracing-target/w2-<name>`.
3. Commit only green. The message says the generator, the lines before → after, and the rows run.
4. Report: branch name, lines before → after, rows run, and the one riskiest thing touched.

## The invariants no lane may break

- A witness row does not move: not a bit, a tick, or an entry in a write log.
- No tolerance, no `#[allow]`, no test weakened to make a fold pass.
- `map/` is the integrator's. If the map must change, say so in the report.
- A lane that cannot keep its rows green reverts its own hunk and reports the row and the delta.

## The bottlenecks, in order

1. The cell query: the interface planning needs, and what makes the unflown law runnable.
2. The cascade as data: `sim`'s one impl is the world model's step.
3. The law only the jar tests reach — wire it into the world model or archive it, per generator.
4. Scale defects: the crowd index rebuilt per mover, a vector of shapes per body per tick, the
   allocations in the movement path. A billion bots decide these, not the line count.
