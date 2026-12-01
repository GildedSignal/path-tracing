# The port system: a bridge DeepSeek builds while it crosses it

**Goal:** a system in which many cheap lanes port the whole game's causal engine in parallel, each change judged by the server, with the cost of work growing with the number of distinct defects, never with the number of combinations.

## The shape

The engine is a finite set of the server jar's methods reachable from its tick loop. A world generator samples interactions (never enumerates them); nature judges each world in milliseconds; a disagreement is shrunk to its smallest world and grouped by signature; a group is one task in a shared queue; a lane claims it, ports, and the ratchet (`oracles/nature/verdicts.txt`) refuses any fall. Coverage of the jar is the denominator: judged methods over reachable ones.

## Rules that let the bridge be built while it is used

1. **Every piece is usable the day it lands;** no lane waits for "the system".
2. **Every piece is judged by a control, never by review.** The bridge's own test is **mutant recall**: law builds with one planted defect each (`JUDGE_FEATURES=mutant-x`); the share the bridge finds, shrinks and groups into distinct tasks. A bridge change that lowers recall is refused.
3. **Bridge work and port work never touch the same files.** Bridge lanes own `oracles/nature/` tools, one file per tool; port lanes own `engine/law/`. The harness (`Nature.java`, `RandomSupport.java`, `run.sh`, `judge.rs`'s comparison) changes only through the integrator, merged in batches, at most once a day: a harness change re-keys the nature cache.
4. **The trace only grows:** new line types, never changed ones; the judge ignores what it does not know.
5. **Only the integrator merges and rebases the ratchet,** and rebases only when the judge sees more.

## Stages

| # | Piece | Lane | Control |
|---|---|---|---|
| 0 | corpus, nature cache, batch judge, ratchet, random diagnostics, build slots, queue v0 (`queue.sh`) | done | the ratchet refuses a planted fall |
| 1 | port lanes on the queue | `port-*` (recipe) | the ratchet; unaided success rate |
| 2 | reusable regions: milliseconds per scenario | `pool` | pooled traces byte-identical to fresh ones, in any order |
| 3 | shrinker | `shrink` | the shrunk world parts with the same signature |
| 4 | queue v1: signatures with kinds, shrunk representatives, stale claims | `queue` | planted duplicates collapse; mutants land in distinct groups |
| 4b | mutants of the world's mechanics and `recall.sh` | `mutants` | each mutant compiles and changes behaviour; recall printed |
| 5 | world generator from the jar's registries | after 3, 4 | rediscovers every hand-corpus signature; recall |
| 6 | coverage agent | strongest model | identical runs, identical counts |
| 7 | steering by coverage | after 5, 6 | new methods per 10⁴ worlds |
| 8 | the observed surface grows with the law's state | paired lanes | an untraced output counts as unjudged |

Measured at stage 0: the five existing mutants (`mutant-step-up`, `-ceiling`, `-axis-tie`, `-edge-backoff`, `-fluid-wall-above`) plant player-movement defects that `SimWorld` never runs: recall 0 of 5. The world's mechanics need their own mutants (4b), and the player's physics stays judged by the recorder and flights.

## Scale and its gates

Machine: 8 cores; at most 3 law builds at once (`build-slots` on D:), nature JVMs on the rest. Start with the bridge lanes (`pool`, `shrink`, `queue`, `mutants`) and 6 port lanes; grow toward 20 when **lane unaided success ≥ 2/3** (tasks closed with the ratchet green over tasks claimed) and **mutant recall ≥ 90 %**. If either falls, add no lanes: the bridge is the bottleneck.

## Kill criteria

- The generator finds no new signature in 10⁵ worlds while coverage is incomplete: its distribution is wrong; seed it from his tracks and worlds.
- Groups that reopen after their fix: lanes are patching, not folding; the strongest model folds that signature as one generator.

## Roles

The integrator (Claude) writes specs and mutants' targets, keeps the ratchet, merges lane branches in order, runs the fold sweep. Port no mechanism by hand. Vibe's agent spawns the lanes from `jobs/port-system/vibe.md`.
