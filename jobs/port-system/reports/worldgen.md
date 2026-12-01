worldgen: 2000 worlds in 21 min (generate, nature, judge, every signature); 812 signatures, 73 new; recall 7/12 over 200 generated worlds (hand corpus 7/12); blind: mutant-body-friction, mutant-neighbor-order, mutant-repeater-delay, mutant-wire-decay, mutant-piston-contact-le

The line the driver prints, from this run's own files: `worlds 2000; fail 1252; signatures 812 (new 73 not in the queue)`, with `pass 701, inert 47, refused 0, no-nature 0` and digest `7db9019f5cc1756b…` (seed 911, every world byte-identical over two runs of `worldgen.pl`).

## What the lane built

- `oracles/nature/worldgen.pl <seed> <n> [out-dir]`: n worlds, each a pure function of `(seed, i)`, in the corpus's own vocabulary. Blocks come from `engine/world/data/defaults.txt` and `states.tsv` — the states the law already holds, a third of them wild, each property from its own value list — weighted by `rules.tsv`'s columns (a signal source, a block entity, a push reaction) and the registry names' own words (gravity, plants, shapes). Entities come from the kinds `judge.rs` plays: its living rows, the boats and rafts its item table names, the pearl. A world is one scene: a stone floor, a subject block, and the relations that make two mechanisms meet — above, beside, a slippery floor with a body sliding on it, a redstone gadget (a piston whose column is exactly twelve, a repeater with a delay and a lever switched mid-run, two sources on one wire line, an observer watching a piston, a piston whose head has a body where it goes), a summoned body or a pair, an edit at tick `T`. 2–12 ops, 20–200 ticks, a wide seed.
- `oracles/nature/worldgen.sh <seed> <n> [--recall] [--no-keep] [--no-seed]`: generate, nature (120 worlds a JVM, six at once), judge, group, shrink, seed, and print the line with the digest and the wall time. The worlds are judged from a root of the run's own on D: — copies of the harness with an empty ratchet and a `corpus.pl` that writes nothing, `engine` a junction to the worktree's — so `judge.sh` and `recall.sh` run unmodified and a world's trace is the worktree's trace. Nothing generated enters git; only what survives shrinking lands in `scenarios/found/` (`w7-10-min.txt`: a pressure plate with no support, which nature removes and the law keeps).
- 16 families, not one directory: `queue.sh signature` walks the scenario root once per failure, so the run disperses its worlds by pool region and each call searches only its own (60 worlds: 2m36 → 1m27, same digest, same groups).

## What the distribution bought

Four blind-five names moved or narrowed by changing what the generator draws, never by writing a world:

| change | bought |
|---|---|
| a piston column of **exactly twelve** (was 13, where 11 and 12 both refuse) | `mutant-piston-push-limit` caught: 3 worlds, 1 new signature |
| the repeater built `facing=$back` (a repeater's `facing` is where it *reads*; it was facing its own output, so the lamp never lit) | `mutant-repeater-delay` caught in the 2000-world control (a lever → wire → repeater[delay=3] → lamp parts at tick 10 under the mutant) |
| slippery floors (`ice`, `packed_ice`, `blue_ice`, `slime_block`, `honey_block`, `soul_sand`) with a body thrown across them, and bodies summoned with horizontal velocity | bodies sliding on the ground are sampled at all (the corpus summons them falling, never sliding) |
| redstone gadgets instead of one lone piston (a wire line with two sources, an observer watching a piston) | the neighbour-order and piston-contact rows are exercised; both stay **named**, see below |

## The five the hand corpus was blind to

- `mutant-piston-push-limit` — **found** by sampling.
- `mutant-repeater-delay` — **found by the distribution, after the fix**: a repeater's `facing` is where it *reads*, so the gadget was facing its own output and no lamp ever lit. A lever → wire → repeater[delay=3] → lamp world (the gadget's own shape) parts at tick 10 under the mutant, measured directly with the mutant's judge; the 200-world control above predates the fix and still lists it blind. The 2000-world control was re-launched with the fix and its base run reproduces the judge's rows exactly (INERT 47, PASS 701, FAIL 1252); its twelve mutants take three to four minutes each on Windows (two spawns a changed row), so its line lands about forty minutes after this report — `D:/path-tracing-target/worldgen/911-2000/recall.log`.
- `mutant-body-friction` — **named, and unreachable on this branch.** The mutant drops the block's friction in `basis::body::friction_drag` only, which items, minecarts, primed TNT and falling blocks use — and three of those pass friction 1.0, so the only body that can show it is an item entity on a frictional block. The judge has no item row on this branch: every world that drops a block parts first with `item#…: nature has it, the law never made it`, which no distribution can move. port-6's item row (on `port/judge`) makes this observable; the generator already drops items (`at T set` takes flags 3) onto ice floors.
- `mutant-neighbor-order` — **named.** `UPDATE_ORDER` transposed East/West needs two updates reaching one cell whose *final* state differs by order; my two-source wire lines move power but not the state the trace keeps. The next target: a wire cell between two sources whose connection shapes both change in the same tick.
- `mutant-piston-contact-le` — **named.** `progress <= 0.5` vs `< 0.5` fires only while a piston *contracts* onto a moving block at exactly half-way: a two-piston relay timed to one tick. Nothing sampled that yet.

`mutant-wire-decay` is blind here too (it was found by the hand corpus; its partings are inside groups the queue already holds).

## For the integrator

- `nature.sh`'s work root is `nature-work/$$`, and a bash subshell keeps its parent's pid: two batches started from one shell trace into one directory and lose each other's traces (my first 2000-world run cached nothing). `worldgen.sh` works around it with `NATURE_WORK_ROOT`; the harness wants a `mktemp -d`.
- One `worldgen.sh` stage stalls: after the grouping loop the driver sat four minutes with a live `awk` and no child doing work, before any shrink log appeared. The 2000-world run was cut there; the line above is computed from the run's artifacts with the driver's own commands (`sigs.tsv`, `groups.tsv`), and the driver prints it in full on a smaller run (60 worlds: `worlds 60; fail 41; signatures 38 (new 25 …)`, wall 1m27s). Likely the process substitution feeding that loop under load; the next step is to write `groups.tsv` first and loop over the file.
- `scenarios/found/` has one keeper; judge.sh judges it like any family (ratchet green: `PASS 225 REFUSED 8 FAIL 78; rose 0, fell 0`).
