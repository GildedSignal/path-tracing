# Lane `mutants`: planted defects the bridge must find

**Goal:** a set of law mutants, one planted defect each, across the world's mechanics, and a command that prints the bridge's recall: the share of them the system turns into distinct tasks.

## Where

`engine/law/Cargo.toml` (`[features]`: one `mutant-<name>` each), one `#[cfg(feature = "mutant-<name>")]` line pair per
mutant in the law file it touches, and a new `oracles/nature/recall.sh`. Nothing else. A mutant never changes the law
without its feature: `bash oracles/nature/judge.sh` must show no change at all.

## What

Twelve mutants, each a small, realistic defect in a mechanism `SimWorld` runs (the existing five plant player-movement
defects `SimWorld` never runs; leave them). Cover, at least: a fluid's spread delay; a fluid's level drop; the falling
block's drag; a body's friction; a scheduled tick's delay by one; the neighbour-update order of two directions; a piston's
push limit; a repeater's delay; a redstone wire's power decay; a random draw skipped; a random draw added; a comparison
`<` written `<=` in a contact rule. Each must change behaviour somewhere the corpus or a generated world can reach.

`recall.sh`: for each mutant, `JUDGE_FEATURES=<mutant> bash oracles/nature/judge.sh`, the scenarios whose verdict
changed against `oracles/nature/verdicts.txt`, their signatures (by `queue.sh`'s rule), and one line:
`recall: <found>/<total>; distinct signatures: <k>; blind: <mutants no scenario catches>`.

## Gate

Every mutant compiles and the unmutated law is unchanged (`judge.sh` with no feature: no verdict changes, and
`cargo test --release --manifest-path engine/law/Cargo.toml` passes). `recall.sh` runs and prints its line. A mutant the
corpus is blind to is kept and named: it is the generator's first target.

## Report

`mutants: 12 planted; recall <f>/12 on the hand corpus; blind: <names>`
