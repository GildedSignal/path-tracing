# A port lane: the recipe

**Goal:** port one family of the game's mechanisms into the law until nature judges it, with nothing that passed falling.

Read `AGENTS.md`, `map/now.md` and `oracles/nature/README.md`; nothing else is required.

## The loop

1. **Your worktree.** `git worktree add D:/path-tracing-wt/<lane> <base branch>`. The judge builds the law
   into `D:/path-tracing-target/<lane>` and works in `D:/path-tracing-target/judge-<lane>`; nature's cache
   (`D:/path-tracing-target/nature-cache`) is shared by every lane, so a scenario runs on the server once, ever.
   Never `git stash`: the stash is one ref shared by every worktree, so a pop takes whichever lane stashed last. Commit work in progress on your branch.
2. **Your task.** First `git merge port/judge` (the integrator lands judged work there; what another lane already ported is then yours to see, not to redo). `bash oracles/nature/queue.sh claim <lane>` moves one task to you and prints its file: a signature
   (one defect) and the failing scenarios that show it. Judge them by name (`bash oracles/nature/judge.sh <name>`).
   When it passes, `bash oracles/nature/queue.sh done <task file> <lane>` and claim the next. A task that needs a
   build (the law lacks a whole entity, its tick, an item or a dimension) is a build named on the frontier
   (`jobs/port-system/frontier.md`, rows `b…`): if no lane holds that build (`mkdir D:/path-tracing-target/queue/family-b<n>`
   claims it; it fails if taken; then write your lane name into it, `echo <lane> > .../family-b<n>/lane`), the build is your work, in small judged steps, each its own commit; if a lane holds
   it, release the task with one line (`queue.sh release <task> "<what is missing>"`) and claim another. A build the
   frontier does not name goes back the same way, and its line names it. When nothing is open, take the first family
   in `jobs/port-system/frontier.md` whose surface nature observes and no lane holds (`mkdir
   D:/path-tracing-target/queue/family-<n>` claims it; it fails if taken), write its scenarios (step 3), judge them,
   and port what fails.
3. **Scenarios first.** Write what the mechanism does as scenarios in `oracles/nature/scenarios/<family>/`
   (format: `oracles/nature/README.md`): the plain case, its extremes, and at least one where it meets another
   mechanism. A scenario is a claim about the game; nature decides it. Names are unique across the corpus.
   For a random mechanism, use wide seeds (`seed 3953665521670261466`, not `seed 1`): `java.util.Random`'s
   first draws barely move for small seeds, so a small seed tests nothing.
4. **Judge.** `bash oracles/nature/judge.sh <family>`: about a second once built (the build is about 16 s).
   Each `FAIL` names the first parting: the cell and its states, or the entity, tick and field, or the random
   ("the law took 4 LCG steps fewer than nature": a draw is missing or extra at that tick).
5. **Port.** Change the law until the family passes. Fold onto the generators (`engine/law/src/basis/`) where
   the mechanism is a row of one; name a silo where it is not. A `REFUSED` names what the judge cannot play;
   if the law lacks the entity or op, porting it is the work.
6. **Gate.** `bash oracles/nature/judge.sh` over everything exits 0 (the ratchet: no `PASS` in
   `oracles/nature/verdicts.txt` fell), and `cargo test --release --manifest-path engine/law/Cargo.toml` passes.
   Then `bash oracles/nature/judge.sh --accept` records the new passes. Commit on your branch. Before your report,
   `git merge port/judge` once more and pass the gate again on the merge: every lane edits `sim.rs`, so the integrator
   can land only a branch that already holds what landed while you worked.

## Never

- Edit `oracles/nature/verdicts.txt` by hand, or run `--rebase` (the integrator's, when the judge itself changes).
- Edit the harness (`Nature.java`, `RandomSupport.java`, `run.sh`, `nature.sh`, `judge.sh`, `judge.rs`): ask.
- Change a scenario to make it pass. A scenario you believe is wrong is reported, not edited.
- Push, merge another lane's branch, or touch `map/`. (Merging `port/judge` into your own branch is step 2.)

## The report: one line in `jobs/port-lane/<lane>.md`

`<lane>: tasks closed <n> of claimed <m>; PASS a -> b; ratchet ok; law +x -y lines; returned: <task: what is missing>`
