# provenance: the jar cite names the jar again

Tag `w12/provenance`, branch `w12/provenance`, worktree `D:/path-tracing-wt/provenance`, based on
`6635be7a`.

## What was wrong

A `jar` cite carried the commit in *this* repository that took the rows — `jar
mojang-26.2-server@ebd4b2d3` — so the field named a port, not a source, and `provenance.rs` only
asked that both halves be non-empty. A lane commit passes; a reader learns nothing about Mojang's
artefact. Measured on this base: **27 tables** wore such a cite (the gate counted 26; the
twenty-seventh is `mob.tsv`, which cites the *client* jar — same defect), and **5 tables had no
cite at all** (`crowd.tsv`, `daylight.tsv`, `frost.tsv`, `judge.tsv`, `regen.tsv`), so provenance
was red on this tree before a byte of mine: 3 of its 3 tests failed on `crowd.tsv`.

## The grammar now

```text
# source: jar 26.2 ItemEntity.tick 0-558
# source: jar 26.3 data/minecraft/recipe/leaf_litter.json
# source: recording oracles/1.9a-contact-damage-witness/ContactTrace.java
# source: derived from engine/law/src/items.rs:1
```

- **jar, bytecode**: the artefact's version (a key of `scripts/versions.json`), the class, the
  member, and the offsets `first-last` — inclusive, the form the law's own comments already use.
- **jar, data**: the version and the path inside the jar, for rows read from the jar's data rather
  than its bytecode (`cooking.tsv` is 116 recipe files and nothing else).
- **recording**, **derived from**: unchanged.
- **The plural form** the map asked for: a table may carry more than one cite line, so a
  dual-version table says so — `pearl_momentum.tsv` now names `EnderpearlItem.use 0-102` in 26.2
  *and* in 26.3, one line each, instead of one version quietly lying for both.
- **A commit is not a source.** Any field shaped like a commit hash, or any `table@commit` cite, is
  refused by name.

## Every number came from the jar, not from memory

This machine has no JDK, so `javap` was not available. I wrote a class-file reader for the lane
(`classdump.rs`, outside the tree) that walks the constant pool, the methods and each `Code`
attribute, decodes the instruction lengths (JVMS §6.5, `tableswitch`/`lookupswitch`/`wide`
included) and reports every method's `0-(len-1)`. Two controls prove the reader against numbers the
fleet had already committed:

| control | the law's comment | this reader |
|---|---|---|
| `ItemEntity.tick` | `items.rs`: `ItemEntity.tick 0-558` | `0-558` (len 559) |
| `AbstractBoat.floatBoat` | `boat.rs`: `floatBoat 0-362` | `0-362` |
| `AnvilMenu.calculateIncreasedRepairCost` | `anvil.rs`: `@0-15` | `0-15` |

Everything in every cite below was printed by that reader from `minecraft-26.2-server.jar` (and,
for `mob.tsv`, `minecraft-26.2-client.jar`; for 26.3, `minecraft-26.3-server.jar`), never recalled.

## The 27 conversions, and the 5 that had none

A range is the span the rows' own `jar:` tokens cite where the table carries them, the member's
whole body otherwise. A corpus table names the member its largest kind pins; the `kind` column and
the per-row tokens carry the rest (the gap is named at the end).

| table | cite |
|---|---|
| `anvil.tsv` | `AnvilMenu.createResult 178-1051` |
| `attributes.tsv` | `LivingEntity.setSprinting 0-35` · `AttributeInstance.calculateValue 0-165` |
| `boat.tsv` | `AbstractBoat.tick 0-592` |
| `cauldron_redstone.tsv` | `BigDripleafBlock.entityInside 0-49` |
| `charge.tsv` | `AnvilMenu.createResult 704-948` |
| `climb.tsv` | `LivingEntity.travelInAir 0-263` |
| `combat_explosion.tsv` | `Player.causeExtraKnockback 0-169` |
| `containers.tsv` | `DispenserBlockEntity.getRandomSlot 7-57` · `HopperBlockEntity.tryMoveInItem 39-185` |
| `cooking.tsv` | `26.3 data/minecraft/recipe/` |
| `falling.tsv` | `FallingBlockEntity.tick 241-847` |
| `fire.tsv` | `FireBlock.bootStrap 8-1584` |
| `intersections.tsv` | `BlockGetter.forEachBlockIntersectedBetween 0-248` |
| `mob.tsv` (client) | `AbstractCow.createAttributes 0-21` |
| `mounts_breath_void.tsv` | `LivingEntity.getJumpPower 0-20` · `LivingEntity.decreaseAirSupply 0-51` |
| `movement_wired.tsv` | `BubbleColumnBlock.entityInside 0-91` |
| `pearl_momentum.tsv` | `EnderpearlItem.use 0-102` in **26.2** and in **26.3** |
| `piston.tsv` | `PistonStructureResolver.resolve 0-166` · `PistonBaseBlock.triggerEvent 0-573` |
| `player_elytra_damage.tsv` | `LivingEntity.travelFallFlying 0-73` |
| `projectiles_redstone.tsv` | `DaylightDetectorBlock.updateSignalStrength 0-148` · `AbstractArrow.tick 0-583` |
| `rail_wire.tsv` | `OldMinecartBehavior.moveAlongTrack 0-1528` |
| `shapes.tsv` | `Shapes.collide 0-56` |
| `trading.tsv` | `Villager.allowedToRestock 0-39` |
| `vehicles_wormholes.tsv` | `Entity.handlePortal 0-148` |
| `weather.tsv` | `ServerLevel.advanceWeatherCycle 5-311` |
| `world_hooks.tsv` | `BubbleColumnBlock.entityInside 0-91` |
| `world_items_vehicles.tsv` | `AbstractMinecart.tick 0-92` |
| `world_sim.tsv` | `ServerLevel.tick 0-581` |
| `crowd.tsv` (was none) | `Entity.push 0-169` — the `push(Entity)` overload; the harness runs it |
| `daylight.tsv` (was none) | `DaylightDetectorBlock.updateSignalStrength 0-127` (the method runs to 148) |
| `frost.tsv` (was none) | `LivingEntity.aiStep 697-768`, the range its own prose already named |
| `judge.tsv` (was none) | `derived from engine/law/tests/judge.rs:1` — a registry of folds, not code evidence |
| `regen.tsv` (was none) | `derived from engine/law/src/core.rs:956` — its rows already said `derived:` |

Two of these fixed a claim that was simply false: `cooking.tsv` cited the **26.2** server jar while
all 116 of its rows read 26.3 recipe files, and `trading.tsv`'s rows cite `allowedToRestock@0-40`
for a method whose last byte is 39.

## What provenance.rs checks now, and what it cannot

Checked, per table, with the file and the line in every message: the first line is a cite; every
`# source:` line anywhere in the table parses; a `jar` version is a key of `scripts/versions.json`;
a member is `<Class>.<member>` with both halves non-empty (`<init>`, `lambda$static$0` allowed); an
offset range is two numbers that **ascend** (`first <= last`); a data cite is a path inside the jar;
a `derived from` path exists in the tree; no cite names a table; and **no field is a commit hash or
a `table@commit`**.

Cannot: it does not open the jar, so it cannot check that the member or the offsets exist — the jar
is on `D:`, not in the repository, and a test that needed it would not run on a lane's checkout. That
is why the numbers above were printed from the class file by hand rather than asserted.

The gate's own case, run for real (a table planted in `tests/data`, then removed):

```text
zz_planted.tsv:1: "mojang-26.2-server@ef3d04b0" is a commit hash or a `table@commit` cite;
  a jar cite names the jar's version, the class, the member and the offsets
  (`jar 26.2 ItemEntity.tick 0-558`) or the path inside the jar (`jar 26.3 data/...json`)
```

and the same is exercised in the suite by four planted tables (a port commit, a `@hash` tail, a
version the manifest does not know, descending offsets) plus one good one, in a scratch directory.

## Measured

```text
before:  law 40346 lines with the tests (20856 code, 19490 test), 110 files; judged 3499 of 24765 (14.1%); witnesses 11683 rows in 91 tables, floor 11683, 67 count-protected
after:   law 40541 lines with the tests (20856 code, 19685 test), 110 files; judged 3499 of 24765 (14.1%); witnesses 11683 rows in 91 tables, floor 11683, 64 count-protected
```

- **Rows: not one moved.** 11683 before and after; per table, for all 32 touched tables, the
  non-`#` line count is identical to `HEAD` (checked table by table). `scripts/witnesses.floor` is
  unchanged because no row arrived.
- **Bytes:** 32 tables touched, +38 lines / −27 lines — every change is a `# source:` line, and the
  rest of every file is byte-identical (CRLF kept).
- **Tests:** `cargo test -p law` → 37 binaries, 341 tests, exit 0, provenance 5/5.

## Decisions, and what I refused

1. **Decided:** a cite names the *evidence*, one line per (version, member). A table read from two
   versions or two members carries two lines. That is the plural form the map said was missing.
2. **Decided:** the five tables with no cite get one; a `jar` cite only where the rows are the
   jar's answer (`crowd`, `daylight`, `frost`), `derived` where they are the port's (`regen`,
   `judge`). Without this provenance cannot be green at all, so it is inside the gate.
3. **Refused:** inventing an offset range for the nine corpus tables whose rows span many members
   (`cauldron_redstone`, `world_hooks`, `world_items_vehicles`, `projectiles_redstone`,
   `mounts_breath_void`, `movement_wired`, `player_elytra_damage`, `climb`, `shapes`). Each names
   the member its largest kind pins and says so; **the gap is named, not papered:** a per-kind
   `member` column is a row change and belongs to the next lane.
4. **Refused:** repairing two off-by-one row citations (`Villager.allowedToRestock@0-40`,
   `ServerLevel.advanceWeatherCycle@0-558` in `weather.rs`, whose last byte is 557). Rows may not
   move, so the cite states the verified number and the discrepancy is named here.
5. **Refused:** `#[allow]`, tolerance, or a weakened test. One test constant moved:
   `row_walk.rs` pins the *line* `containers.tsv`'s first row stands on (19 → 20) because that table
   gained a second cite line; the assertion is the same assertion, and the row is on line 20.
6. **Refused:** touching `map/`, `scripts/yardstick*`, or the counter named below.

## The one thing the integrator must know

`count-protected` fell **67 → 64**, and no table lost protection in fact. `scripts/law-judged.pl`
counts a table's rows as *non-blank lines, headers included*, so the one-line coincidence it relies
on (`assert_eq!(rows)` or `rows-1` matching a test's assertion) breaks when a table gains a cite
line: exactly `attributes.tsv`, `mounts_breath_void.tsv` and `projectiles_redstone.tsv`, the three
that now carry a second cite. Their tests still assert their row totals. Either the counter learns
the yardstick's own rule (`#` is not a row — the rule the floor and `walk.rs` already use), which is
one line in `law-judged.pl` and probably turns 67 into a truer number, or I drop those three second
cites and the number returns to 67. I did not choose for the instrument lane.
