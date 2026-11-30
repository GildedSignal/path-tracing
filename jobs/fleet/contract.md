# The fleet's contract, after the first three waves

Julien, 2026-11-30: "so nine lanes cannot build at once — that doesn't mean they can't work though, just not build."
He is right, and it is the rule this file exists for.

## The machine is the only shared resource

- **Eight cores. Two lanes compile at a time** (`CARGO_BUILD_JOBS=3` each). A lane that needs a build says so in
  its first message and waits its slot; a lane that only reads, greps the jar, measures in a scratch binary outside
  the tree, or writes a spec costs no CPU and may run twenty at once.
- Every lane gets its own `CARGO_TARGET_DIR=/d/path-tracing-target/<wave>-<name>`. A shared target dir collides
  (`ld: … Permission denied`).
- `C:` is 99 % full. Builds, worktrees and fixtures live on `D:`.

## What a lane never does

- **Never touches `README.md` or `map/`.** The integrator quotes the yardstick line and the port line once per wave.
  Nine lanes quoting one line made fifteen of fifteen pairs conflict, and each conflict cost more than the work.
- Never pushes, never merges to `main`, never re-cuts another lane's branch.
- Never moves a witness row: not a bit, a tick, or an entry in a write log. No `#[allow]`, no tolerance, no weakened
  or deleted `#[test]`. Rows are data and may only go up; whoever adds rows raises `scripts/witnesses.floor` in the
  same commit (12,215 rows in 98 tables, tight).
- Never invents a number. Constants come from the jar (`javap` on the version in `scripts/versions.json`) or from a
  command's output, and a provenance cite names the jar, never one of our commits.

## What a lane always does

- Reads `AGENTS.md` and the one `map/detail/` file its job names — not the whole map. The whole map is the
  integrator's.
- Names the three files it will touch before it touches them.
- Runs every test binary that names a struct it reshapes, and `cargo test --workspace --no-run` if it touches
  `engine/law/tests/support/`.
- Ends with a report in `jobs/yarn-ball/<name>.md`: what it measured, what it refused and why, and the one thing the
  integrator must know before merging.

## What this wave is for

**The fold, not more coverage.** `scripts/port.map.tsv` names 48 silos and each carries its own `why-not-a-row` and
`folds-when`. The generator basis — `body`, `sweep`, `ray`, `clock`, `cell`, `contact` — carries **none** of the 245
rows the map claims, and `reduced` is **0**: no mechanism has ever been deleted for being another's special case.

So the deliverable of a fold lane is a **deletion**, proven sound: the rows stay, the second copy of the rule goes,
and every witness that watched the old path must give the same verdicts afterwards. A fold that adds code is not a
fold; it is a new silo with better manners.
