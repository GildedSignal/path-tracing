# The port meter: how far from finished, as one number a command prints

Julien, 2026-11-30: "you should have a meter or % or something like that towards how far you are from finishing
the port that way it forces you to map what's left to be done and gives an anchor and reminder."

The port is finished when the law reproduces every mechanism of the game the bot can touch and every mechanism that
can reach it: rendering, sound and networking stay out. Today nothing says how far along that is, so "what is left"
is prose in a lane report and every wave re-derives it. This is the meter.

## The one line it prints

```
port 41.2 % (612 of 1486) — rows 22.4 %, silos 18.8 % (9 named), judged 18.7 %; weighted 63.4 % of what a bot meets first
yarn 6 generators + 2 kernels, 9 silos named, 14 reduced
```

- **the percentage** — census rows weighted by rung (`absent` 0, `silo` ¼, `row` and `kernel` and `reduced` 1), so a
  mechanism spoken for by its own code moves it a quarter of the way, and only a row moves it fully.
- **rows / silos** — the same sum split by rung: how much of nature is a parameter row of a generator, and how much is
  still its own mechanism, named.
- **judged** — of the claimed rows, the ones a *test* names at the boundary (the yardstick's own judgement, so the two
  instruments cannot disagree).
- **weighted** — the same coverage, weighted by what a bot on his server meets in its first thousand ticks. A port that
  adds twenty flowers must not move the number that matters.
- **yarn** — how many generators carry the whole law, how many kernels stay whole with a written folding condition, how
  many silos are named as knots, and how many mechanisms were *deleted* because another explained them.

## The port means the folding too

Julien, same turn: "when i speak of the port i speak of folding and finding the generators too… just to be clear." A
mechanism that has a module and a witness is **spoken for**, not **finished**: a silo is the yarn still knotted. So
every census row carries a **rung**, and only the top two rungs count as the port:

| rung | what it means | counts |
|---|---|---|
| `absent` | no law at all | 0 |
| `silo` | ported as its own mechanism, not a row of a generator — must name `why-not-a-row` and its folding condition | 0.25 |
| `row` | a parameterised row of an existing generator (`body`, `sweep`, `ray`, `clock`, `cell`, `contact`) | 1 |
| `reduced` | it turned out to be another mechanism's special case and its code was **deleted**; the row names what absorbed it | 1, and it raises `yarn` |
| a `kernel` | a true non-affine mechanism kept whole, with a written folding condition (`elytra`'s `‖v_xz‖`, the piston's candidate set) | 1, and it costs `yarn` |

Evidence, per claimed row: `module:<path>::<fn>`, `table:<name>.tsv#<test file>`, or `-`. `--check` enforces:

1. every `row`/`silo`/`kernel` line's module and function exist, and the named test names it and passes;
2. a `silo` with no `why-not-a-row` note fails the commit — an un-named knot is the defect this meter exists for;
3. a `kernel` with no folding condition fails, and the count of kernels prints: the target is the map's ~5 generators,
   so a sixth kernel is a question, not a number;
4. a `reduced` row must name the mechanism that absorbed it, and that mechanism must be in the census;
5. every census row is in the map or reported as a gap — a row with no line is `absent`, so the number falls by default
   rather than by omission;
6. no line cites a deleted path.

**The yarn number**, printed beside the percentages: `yarn 6 generators + 2 kernels, 9 silos named`. Fewer generators
is better, a named silo is a to-do, and a `reduced` row is the only way the count of code can fall without the port
falling with it — which is his whole thesis, as a number.

## The denominator is nature's inventory, frozen

`scripts/port.census` holds one line per mechanism: `kind<TAB>name<TAB>weight`, generated **once** from
`server-26.2.jar` and then frozen:

| kind | what it enumerates | why it is in the denominator |
|---|---|---|
| `entity` | every class `EntityTypes` registers | each one can reach the bot or be reached |
| `block` | every block class whose behaviour is more than a shape | shapes are one generator; behaviour is a mechanism |
| `item` | every item whose use writes state | a tool is a law input |
| `effect` | every `MobEffect` | each changes the body's numbers |
| `blocks_entity` | every `BlockEntity` that ticks | a machine that acts with no player |
| `world` | every mechanism that changes blocks with no player present (random tick, scheduled tick, spawn cycle, fluid, fire, weather, lightning) | it reaches the bot wherever it stands |

A census row is **not** a porting unit. The numerator is behaviour: a row is covered when a row of a generator, a
module and a test say so. Enumerating classes is only how the denominator avoids the hole every hand-kept list has —
nature's inventory is complete, and a mechanism we have not thought of is still in it.

**The census may only change with the jar's version.** Adding a row to flatter ourselves is the failure mode this
design exists to forbid, so `scripts/port.sh --check` fails if the census hash differs from the one recorded beside the
jar version in `scripts/versions.json`.

## The numerator is evidence, never a claim

`scripts/port.map.tsv`, one line per census row we claim: `name<TAB>rung<TAB>evidence<TAB>note`, where

- `rung` is `row`, `silo`, `kernel`, `reduced` or `absent` (the ladder above);
- `evidence` is `module:<path>::<fn>`, `table:<name>.tsv#<test file>`, or `-` for absent;
- `note` is `why-not-a-row:` for a silo, `folds-when:` for a kernel, `absorbed-by:` for a reduced row, and plain prose
  otherwise — in his vocabulary, never ours.

`scripts/port.sh --check` enforces:

1. every claimed line's module and function exist, and the named test names it and passes;
2. a `silo` with no `why-not-a-row`, a `kernel` with no `folds-when`, or a `reduced` with no `absorbed-by` fails the
   commit, with the file and the line;
3. every census row is in the map or reported as a gap — a row with no line is `absent`, so the number falls by default
   rather than by omission;
4. `absent` lines may carry a `named-in:` note pointing at the module that refuses them (`Refusal`, `Unsupported`,
   `NeedsJoints`), because a refusal with a witness is worth more than a silence;
5. no line may cite a deleted path.

## Why it cannot be gamed, and why it is not a reward

- **The denominator is frozen and hashed** to the jar, so coverage can only rise by porting.
- **A row costs evidence**: a module, a function, a test that names it. Deleting the test drops the row.
- **Two numbers, not one**: coverage says how much of nature is spoken for; judged says how much of that is checked.
  Both must rise; either alone is a proxy, and LOC proved a proxy is not a target.
- **Weighted coverage is the anchor he asked for**: 100 % count with 30 % weighted means the port is deep in corners
  and shallow where the bot walks, which is the opposite of what the map says matters.

## Where it lives

- `scripts/port.census` — frozen, hashed against `scripts/versions.json`.
- `scripts/port.map.tsv` — the map, one line per claimed mechanism, reviewed in a diff like any table.
- `scripts/port.sh` — prints the line; `--check` is the commit gate; `--gaps KIND` lists what is absent.
- `.git/hooks/commit-msg` gains the edge: **a commit touching `engine/law` prints the line**, and `--check` fails a
  commit that lowers a rung without a note saying which mechanism moved, and one that deletes a module without a `reduced` row pointing at what absorbed it.
- `map/now.md` carries the line beside the yardstick block, in `<!-- port -->` markers, and `map/work.md`'s if-then
  graph gains the row.

## The order of work

1. Generate the census from the jar (the `coverage` lane's inventory is the same list; reconcile the two and the
   census wins).
2. Write the map for what is already ported: every module in `engine/law/src`, every table in `engine/law/tests/data/`.
   This is where "what is left" first becomes a number, and the first printed line will be ugly and low.
3. Wire `--check` and the hook.
4. Quote the line in the docs, and delete the prose list it replaces from `map/now.md` — one number, one place.

## Frozen before its first run

The census's kind set and the three printed numbers. Changing what is counted after seeing the first value is how a
metric becomes a target. If a kind is wrong, the fix is a version bump and a note in his words, never a quiet edit.
