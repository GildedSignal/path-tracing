# A port lane: the recipe

**Goal:** port one family of the game's mechanisms into the law until nature judges it, with nothing that passed falling.

Read `AGENTS.md`, `map/now.md` and `oracles/nature/README.md`; nothing else is required.

## The loop

1. **Your worktree.** `git worktree add D:/path-tracing-wt/<lane> <base branch>`. The judge builds the law
   into `D:/path-tracing-target/<lane>` and works in `D:/path-tracing-target/judge-<lane>`; nature's cache
   (`D:/path-tracing-target/nature-cache`) is shared by every lane, so a scenario runs on the server once, ever.
2. **Your family.** The integrator names it (one census kind, e.g. `scripts/port.sh --gaps blocks`), or it is a
   family of `oracles/nature/corpus.pl` that fails today.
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
   Then `bash oracles/nature/judge.sh --accept` records the new passes. Commit on your branch.

## Never

- Edit `oracles/nature/verdicts.txt` by hand, or run `--rebase` (the integrator's, when the judge itself changes).
- Edit the harness (`Nature.java`, `RandomSupport.java`, `run.sh`, `nature.sh`, `judge.sh`, `judge.rs`): ask.
- Change a scenario to make it pass. A scenario you believe is wrong is reported, not edited.
- Push, merge, or touch `map/`.

## The report: one line in `jobs/port-lane/<lane>.md`

`<family>: +N scenarios; PASS a -> b of c; ratchet ok; law +x -y lines; open: <first parting left, or none>`
