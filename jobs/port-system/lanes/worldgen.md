# Lane `worldgen`: worlds sampled from the jar's registries find the defects no one wrote a scenario for

**Goal:** a generator that writes random small scenarios from the game's own blocks and entities, so that nature and the judge find defects by sampling instead of by hand, measured by mutant recall.

## Where

A new `oracles/nature/worldgen.pl` (or `.sh`; one file), its output under `D:/path-tracing-target/worldgen/` (never in
git: generated worlds are regenerated from their seed), and `oracles/nature/README.md`. Nothing else: not the
harness, not the law, not `queue.sh` or `shrink.sh` (call them).

## What

1. `worldgen.pl <seed> <n>` writes `n` scenarios, each a pure function of `(seed, i)`: the standard frame (`box`, a
   floor), `ticks` 20 to 200, a wide `seed`, and 2 to 12 ops drawn from the corpus's own vocabulary (`set`, `fill`,
   `summon`, `at T set`, `at T summon`). Blocks and entities are drawn from the jar's registries (the block states the
   law knows: `engine/law` already holds the 26.2 state table; entities the judge can play), weighted toward
   interactions: things placed next to, above, or falling onto each other; fluids beside them; redstone near them.
2. `worldgen.sh <seed> <n>`: generate, judge (`judge.sh` takes a directory or names; add worlds to the corpus only
   through a path the judge reads, not into `scenarios/`), group the failures by `queue.sh`'s signature rule, and print
   `worlds <n>; fail <f>; signatures <k> (new <j> not in the queue)`. New signatures are shrunk (`shrink.sh`) and then
   seeded into the queue (`queue.sh seed`); only shrunk worlds are kept, in `scenarios/found/`.
3. The control: `recall.sh` (the mutants lane's) run over generated worlds instead of the hand corpus. Raise recall on
   the five mutants the hand corpus is blind to (body friction, neighbour order, piston push limit, repeater delay,
   piston contact) by changing the distribution, never by writing a world for one mutant.

## Gate

1. Same seed, same worlds, byte for byte.
2. 2,000 worlds judged; the line printed; the run's wall time printed.
3. `recall.sh` over 2,000 generated worlds prints its line; recall at least the hand corpus's 7/12, and the blind five
   named or found.
4. `bash oracles/nature/judge.sh` changes no verdict.

## Report

`worldgen: 2000 worlds in <m> min; <k> signatures, <j> new; recall <r>/12 (hand corpus 7/12); blind: <names>`
