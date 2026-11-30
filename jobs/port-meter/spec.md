# The port meter: how far from finished, as one number a command prints

Julien, 2026-11-30: "you should have a meter or % or something like that towards how far you are from finishing
the port that way it forces you to map what's left to be done and gives an anchor and reminder."

The port is finished when the law reproduces every mechanism of the game the bot can touch and every mechanism that
can reach it: rendering, sound and networking stay out. Today nothing says how far along that is, so "what is left"
is prose in a lane report and every wave re-derives it. This is the meter.

## The one line it prints

```
port 41.2 % covered (612 of 1486), 18.7 % covered and judged; weighted 63.4 % of what a bot meets first
```

- **covered** — census rows whose evidence a command finds in the tree.
- **covered and judged** — of those, the ones a *test* names at the boundary (the same judgement the yardstick's
  judged fraction uses, so the two numbers cannot disagree).
- **weighted** — the same coverage, weighted by what a bot on his server meets in its first thousand ticks. A port
  that adds twenty flowfavours must not move the number that matters.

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

`scripts/port.map.tsv`, one line per census row we claim: `name<TAB>state<TAB>evidence<TAB>note`, where

- `state` is `covered`, `partial` (it counts half) or `absent`;
- `evidence` is `module:<path>::<fn>`, `table:<name>.tsv#<test file>`, or `-` for absent;
- `note` names what is missing, in his vocabulary, when it is not plain.

`scripts/port.sh --check` enforces:

1. every `covered` line's module and function exist, and its test file names it;
2. every `covered` table line's witness binary exists and passes (`cargo test -p law --test <name>`), so a covered
   claim is a verdict and not a comment;
3. every census row is either in the map or reported as a gap — a row with no line is **absent**, and the number falls
   by default rather than by omission;
4. `absent` lines may carry a `named-in:` note pointing at the module that refuses them (`Refusal`, `Unsupported`,
   `NeedsJoints`), because a refusal with a witness is worth more than a silence;
5. no line may cite a deleted path, and a `partial` must say which half is missing.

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
  commit that lowers a `covered` row without a note saying which mechanism moved.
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
