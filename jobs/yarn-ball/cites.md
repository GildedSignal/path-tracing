# cites: the plural form, and the members a row names

Tag `w13/cites`, branch `w13/cites`, worktree `D:/path-tracing-wt/cites`, based on `c04d9703`.
The work is one commit on that branch; the sha is in `last.md` of the integrator's launch, never here.

## The brief, checked before it was obeyed

Two of its figures reproduce exactly; one does not, and the correction changes the job.

| the brief said | what a command prints at `c04d9703` |
|---|---|
| 37 heads are `jar`, 36 with bytecode offsets, `cooking.tsv` the one resource path | **37 / 36 / 1** — reproduced |
| 2 `recording`, 60 `derived from` | **2 / 60** — reproduced (98 `.tsv`; the 99th table is `track_gate.txt`) |
| zero headers name a member and no range | **zero** — reproduced |
| 17 tables carry per-row cites with no `@range` | **17** — reproduced (22 tables carry per-row cites; 304 tokens carry a range, 136 are resource paths, 357 are bare) |
| the nine corpus tables "name a member and no bytecode offsets" | **does not reproduce.** All nine carry a `jar` head *with* offsets (`cauldron_redstone.tsv`: `BigDripleafBlock.entityInside 0-49`; `shapes.tsv`: `Shapes.collide 0-56`; …), and none carries a `derived from` head. What is wrong with them is elsewhere: the head names **one** member while the rows are drawn from many — `cauldron_redstone.tsv`'s rows name 20 kinds whose members are `LayeredCauldronBlock`, `WitherRoseBlock`, `RepeaterBlock`, `ObserverBlock`, … — and none of those members is cited anywhere. |

So the nine are not a special case that needs offsets; they are one instance of the general gap the
17-table figure does state: **a row names a member and no cite in the table names it**. The fix is
the same instrument for all of them — the plural form — and it is what I did.

## The reader, because this machine has no JDK

`lab/numbers/classdump.rs` (new, in the tree: the numbers below are otherwise unreproducible). Built
with `rustc -O lab/numbers/classdump.rs -o classdump.exe`, it reads a `.class` file by JVMS 4.1 —
constant pool, fields, methods, each method's `Code` attribute — and prints a member's body as the
inclusive range the law's own comments use: `ItemEntity.tick 0-558` means 559 bytes, 0 through 558.
It resolves a member through the class **and its superclasses**, prints a **field** as a field (a
field has no bytecode; where it carries a `ConstantValue` it prints the value), and refuses to invent
a range for either.

Three controls are witnesses the fleet had already committed, so the reader is checked against
numbers it did not produce:

| control | the law's own comment | this reader |
|---|---|---|
| `ItemEntity.tick` | `items.rs`: `0-558` | `0-558` |
| `AbstractBoat.floatBoat` | `boat.rs`: `0-362` | `0-362` |
| `AnvilMenu.calculateIncreasedRepairCost` | `anvil.rs`: `0-15` | `0-15` |
| `PrimedTnt.DEFAULT_FUSE_TIME` | `tnt` rows: 80 | `field S = 80` |
| `ItemFrame.DEPTH` | `decoration` rows: 0.0625 | `field F = 0.0625f` |

Two more, and its own audit:

- **Every `Code` attribute holds its own code.** `--audit` parses every class of an extracted jar and
  fails if one attribute is shorter than the code it claims: 26.2 server **7,434 classes, 69,156
  methods**; 26.3 server **7,762 classes, 72,269 methods**. A walk that slipped a byte anywhere would
  show here.
- **The client and the server agree**: over the 224 members the rows name, the 26.2 client jar and
  the 26.2 server jar resolve to the same ranges, 0 differences — so a `jar 26.2` cite is not
  ambiguous about which artefact it means.
- The jar is a bundler; the classes live at `META-INF/versions/<v>/server-<v>.jar` inside it.

**The 26.3 cite is right:** `EnderpearlItem.use` is `0-102` in both versions, so
`pearl_momentum.tsv`'s two cite lines were both true and only the rows were unsaid.

## The plural form

The map's item, and the only thing in the brief that was missing outright: a table that reads two
versions (or two members, or two recordings) **row by row** had no way to say which cite explains
which row. The grammar now has one:

```text
# source: jar 26.2 EnderpearlItem.use 0-102 rows 4903
# source: jar 26.3 EnderpearlItem.use 0-102 rows 5023
```

- `rows <v>[,<v>…]` closes a cite; a selector is one value with no space in it, and it is compared
  with the **first field of a data row**, read by the one walker (`tests/support/walk.rs`), so a
  selector and the row it names cannot disagree about what a row is.
- Once any cite of a table carries `rows`, **every data row is claimed by exactly one cite**: a
  selector that names no row fails, a row claimed twice fails, a row claimed by nobody fails, and a
  cite that claims the whole table beside one that divides it fails.
- **The version check reads it.** `a_dual_version_table_says_which_rows_each_version_is` takes each
  cite's version and each of its rows' DataVersions, reads `scripts/versions.json` once, and requires
  that 4903 is `26.2` and 5023 is `26.3` — the manifest is the only copy of that fact, and the table
  now cannot claim a version its rows are not.

Judged with planted failures, five shapes, each required to name the file **and** the line
(`a_planted_row_selector_fails_with_the_file_and_the_line`): a selector naming no row, a row claimed
twice, a half-divided table, a row left over, and a selector with a space in it. A sixth planted
table, divided correctly, must pass — a control, so the five fail for their own reason and not
because `rows` is refused. The census moved in the same commit: `sources.len()` is 278 (105 before
this lane's 173 member cites), and the two divided cites are asserted to be one table's.

## What the rows name, and what I could state

797 per-row tokens stand in data rows: 304 with `@lo-hi`, 136 resource paths, 357 bare members and
signatures. Deduplicated by member: **224**, and the reader resolves them as:

| what the jar says | count | what the table gets |
|---|---|---|
| one method, in the class or a superclass | **184** | a cite with the body range |
| already named by a cite in that table | 11 of those 184 | nothing new — one fact, one line |
| a field | **12** | nothing: a field has no bytecode. Eight carry a `ConstantValue`, stated here (below) |
| several members of that name (overloaded) | **8** | nothing: one name, no single range |
| a member the class chain does not have | **12** | nothing: the row's claim is wrong, named below |
| not a member at all (a table, a resource id, a signature) | **8** | nothing: it is not a cite shape |

**173 cite lines, in 14 tables**, each read from the jar by the reader above, each the member's
whole body, ordered by member:

| table | cites | table | cites |
|---|---|---|---|
| `mob.tsv` | 96 | `fire.tsv` | 6 |
| `weather.tsv` | 17 | `falling_kind.tsv` | 6 |
| `containers.tsv` | 9 | `light.tsv` | 6 |
| `fireball.tsv` | 7 | `tnt.tsv` | 6 |
| `experience.tsv` | 5 | `charge.tsv` | 4 |
| `anvil.tsv` | 3 | `decoration.tsv` | 3 |
| `trading.tsv` | 3 | `fishing.tsv` | 2 |

`light.tsv` is the one `derived from` head that gains jar cites: its rows carry `jar:` tokens
already, so its evidence was jar and its head said code — the plural form holds both, and the head
stays where it is because 21 of its rows are `derived:`.

## What the jar says the twelve fields are

A field is checkable, just not by offsets. Nine state a constant:

`AbstractHurtingProjectile.INITAL_ACCELERATION_POWER` = 0.1 · `DispenserBlockEntity.CONTAINER_SIZE`
= 9 · `FishingHook.MAX_OUT_OF_WATER_TIME` = 10 · `ItemFrame.DEPTH` = 0.0625 · `MeleeAttackGoal.
attackInterval` = 20 · `PrimedTnt.DEFAULT_FUSE_TIME` = 80 · `RandomPos.RANDOM_POS_ATTEMPTS` = 10 ·
`RandomStrollGoal.DEFAULT_INTERVAL` = 120 · `EntityTypes.ARMOR_STAND` / `FIREBALL` /
`SMALL_FIREBALL` and `FallingBlockEntity.hurtEntities` carry no constant (an initialised reference, a
flag), so only their existence is checked.

## The twenty tokens that name something the jar does not have

Named, not invented, because a cite for them would be fiction:

| token | where | what the jar has instead |
|---|---|---|
| `Mob.createAttributes` | `mob.tsv` | nothing on `Mob < LivingEntity < Entity` |
| `AbstractHorse.createAttributes` | `mob.tsv` | nothing on that chain either |
| `AbstractChestedHorse.createAttributes` | `mob.tsv` | nothing |
| `Monster.createAttributes` | `mob.tsv` | nothing |
| `SulfurCube.createAttributes` | `mob.tsv` | nothing |
| `Attributes.clinit` / `Mob.clinit` | `mob.tsv` | `<clinit>` (the row drops the brackets) |
| `NearestAttackableTargetGoal.init` | `mob.tsv` | `<init>`, two overloads, `0-11` and `0-12` |
| `data.minecraft.damage_type.mob_attack` | `mob.tsv` | a resource id, written with dots |
| `AnvilBlock.fall` | `falling_kind.tsv` | `AnvilBlock.falling 0-7` |
| `ArmorStand.static` | `decoration.tsv` | nothing; the word is not a member |
| `BitRandomSource.nextInt(int)` | `containers.tsv` | a signature in a token slot |
| `HopperBlockEntity.MOVE_ITEM_SPEED,HOPPER_CONTAINER_SIZE` | `containers.tsv` | two fields in one token |
| `cauldron_redstone.tsv`, `projectiles_redstone.tsv`, `world_items_vehicles.tsv` | `sensors.tsv` | **a table** where a member belongs |
| `models.tsv#0`, `#1`, `#2`, `#7` | `climb.tsv` | **a table and an index** |

The last two rows are the cite gate's own refused shape — a table citing a table — living in row
space where the gate does not look: 7 of `sensors.tsv`'s rows and 19 of `climb.tsv`'s rows hand their
evidence to another table instead of to the jar. That is the next real gap, not a formatting one.

## Rows that overrun their body, and stay where they are

Rows may not move, so a row claim that is wrong is named and not repaired. Nine distinct claims,
**28 rows**, every one of them written as if the range were exclusive while the row's own family
writes it inclusive:

| table | member | the row claims | the body is | rows |
|---|---|---|---|---|
| `trading.tsv` | `Villager.allowedToRestock` | `@0-40` | `0-39` | 13 |
| `weather.tsv` | `Level.getRainLevel` | `@0-13` | `0-12` | 5 |
| `weather.tsv` | `Level.getThunderLevel` | `@0-19` | `0-18` | 3 |
| `containers.tsv` | `HopperBlockEntity.isOnCustomCooldown` | `@0-15` | `0-14` | 2 |
| `containers.tsv` | `HopperBlockEntity.canMergeItems` | `@0-25` | `0-24` | 1 |
| `containers.tsv` | `HopperBlockEntity.getSlots` | `@0-68` | `0-67` | 1 |
| `weather.tsv` | `Level.isRaining` | `@0-26` | `0-25` | 1 |
| `weather.tsv` | `Biome.warmEnoughToRain` | `@0-18` | `0-17` | 1 |
| `weather.tsv` | `Biome.coldEnoughToSnow` | `@0-15` | `0-14` | 1 |

The brief named one of these — `trading.tsv`'s thirteen rows — and, beside it, a code comment
that is no row at all (`weather.rs`'s `advanceWeatherCycle@0-558`). The rows are nine, in three
tables, and the head cites state the verified range (`trading.tsv`: `Villager.allowedToRestock
0-39`), so a reader sees each row disagree with its own table. `weather.tsv`'s head also changes,
from `5-311` to `0-557`: its rows cite a range up to 369, which `5-311` did not cover, and the whole
body is the only range that contains everything the rows claim.

The same convention is in the law's code comments, which are not rows and are still not mine to
reword: `ServerLevel.advanceWeatherCycle@0-558` (body 0-557, the brief's second), plus
`CauldronBlock.shouldHandlePrecipitation@0-58` (0-57), `LayeredCauldronBlock.handlePrecipitation@
0-70` (0-69), `Level.isRaining@0-26` (0-25), `Level.isThundering@0-26` (0-25), and
`LightningBolt.spawnFire@0-77` (0-195, the one that is not off by one). Two more understate their
body and are honest subranges: `CactusBlock.randomTick@0-228` (0-232), `SugarCaneBlock.randomTick@
0-129` (0-130).

## The 60 `derived from` heads: kept, with the evidence

The brief asked, per table, whether a jar cite would be truer. It would not, for any of the 60, and
the reason is checkable: four commits, covering 45 of the 60 tables, say where their rows came
from — `witness: boat's 573 in-file test lines are 57 rows in 8 tables`, `place's 414 / 70 / 12`,
`piston's 296 / 47 / 10`, `law: mining's and core's in-file witnesses are rows` — so the numbers are
**our own in-file tests' answers**, which is exactly what `derived from <our file>:1` says. The other
15 say so in their own notes (`fluid_flow.tsv`: "Rules and bytecode ranges live in fluid_flow.rs; these
rows are transcribed from them"; `population.tsv`: "No jar row and no recording for natural spawning
exists here"). `judge.tsv` is a registry of folds, not evidence, and `regen.tsv` points at
`core.rs:956`, the function it transcribes.

So: **0 converted, 60 kept, 1 extended** (`light.tsv` gains jar cites under its derived head, above).
That is the honest answer the brief asked for, and it is the crate's own rule, written in
`provenance.rs`'s header before this lane: a row transcribed out of an in-file `#[cfg(test)]` module
is `derived`.

## The instrument: a row is a data line

`scripts/law-judged.pl` counted a table's rows with the law's own line rule, which skips `//` and not
`#`, so a table's *cite lines and column notes* counted as rows and its "count protection" was a
coincidence of `rows` or `rows-1` landing on an assertion. Adding cite lines to a table moved that
coincidence — the provenance lane measured it (67 → 64 for three second cites) and refused to choose.
This lane had to choose, because its 173 lines would have moved 14 tables' numbers.

**Decided:** a table's row count uses the yardstick's own rule (`#` is not a row), the same rule the
witness floor and `support/walk.rs` already use; `counted_lines` is untouched for `src/`, where
`#[derive]` is a line. Measured: `count-protected` **64 → 79** of 98 (15 tables gain, none lose:
`anvil`, `attributes`, `charge`, `containers`, `decoration`, `experience`, `falling_kind`, `fireball`,
`fishing`, `items_law`, `mounts_breath_void`, `projectiles_redstone`, `redstone_parts`, `sensors`,
`tnt`). It is a control and not evidence, so a truer number is the only thing it can be.

## Measured

```text
before (c04d9703): law 44609 lines with the tests (23081 code, 21528 test), 124 files; judged 3778 of 26990 (14.0%); witnesses 12200 rows in 98 tables, floor 12200, 64 count-protected
after  (w13/cites): law 44823 lines with the tests (23081 code, 21742 test), 124 files; judged 3778 of 26990 (14.0%); witnesses 12200 rows in 98 tables, floor 12200, 79 count-protected
```

- **Rows: not one moved.** 12,200 before and after; `scripts/witnesses.floor` unchanged; the only
  table edits are `# source:` lines (173 added, 0 other lines changed — `git diff --numstat` on the
  14 tables reads `n 0` for each).
- **Law lines +214, all in tests** (code 23,081 unchanged): the gate's plural form and its planted
  cases.
- **`cargo test --no-fail-fast -p law`: 46 binaries, exit 0.** Every binary, not `--lib`, because the
  data and the walk are named by many.
- **Two files moved outside `tests/data/`, and only their pointers:** `mob.tsv`'s four evidence
  lines are `u16`s in `mob.rs` (`16, 17, 28, 34` → `112, 113, 124, 130`, the same four rows after 96
  cite lines above them) and two literals in `mob_calendar.rs`; `row_walk.rs` pins
  `containers.tsv`'s first row (20 → 29). The assertions are the same assertions and the rows are the
  same rows.
- **The gate's own case, run for real:** `cargo test -p law --test provenance` → 7 tests, and the
  five planted tables fail with `file:line` in the message, as the test asserts.

## What I refused

1. **Moving a row.** The 28 overrunning row claims stay; the cite states the truth beside them.
2. **Inventing a range for a field, an overload, or a member the jar does not have.** A field has no
   bytecode; eight names have several bodies and the row does not say which; twenty tokens name
   something that is not a member. Each is named above.
3. **Converting a `derived from` head whose rows came out of our own code.** 60 of 60, with the
   evidence in the commit that made them.
4. **Rewriting the law's code comments** that cite the six wrong or two narrow ranges. They are not
   rows, they are not this lane's files, and the brief's rule for its two is "the discrepancy is
   named".
5. **Gating a row's stated range against the body.** It is the check that would catch the 28, and it
   would be red for ever because rows may not move; a gate that cannot be made green without a lie
   is a wrong gate, and an allowlist of 28 exceptions is the bandaid. The gate checks what the
   grammar owns — every row claimed once, every selector real, every version the manifest's — and the
   row claims are named here. **This is the one decision I would put to the integrator.**
6. **Adding a `member` or `@range` column to the rows.** A row is data and may only go up; the honest
   per-row fix is the next lane's, below.
7. **A special case for `mob.tsv`** (the one table where 96 cites is more than its 153 rows' own
   claims): no rule was bent for it; it got what every table got.

## What I would do next

1. **Key the seat by content, not by line.** `mob.rs` holds four `u16` line numbers into `mob.tsv`
   and `mob_calendar.rs` repeats two of them: a second copy of the table's layout, which any cite
   line moves. A row addressed by its tag (`goal cow 0 wander …`) cannot be moved by a comment.
2. **Give the row's own token a shape the gate reads.** Now `jar:` tokens take six shapes
   (`@lo-hi`, bare, `:lo-hi`, two-in-one, `jar:<version>:<path>`, a table name) and the gate reads
   none of them. One shape, checked, would make the 28 a red build; it needs the rows to move, so it
   needs the integrator's ruling on rule 1 first.
3. **Take `sensors.tsv`'s and `climb.tsv`'s 17 cross-table rows to the jar** they stand for
   (`world_hooks.tsv`'s plate rows and `models.tsv`'s model rows are themselves jar-cited).
4. **A jar gate in CI when the jar is present.** `scripts/versions.json` already names the artefact;
   a test that skips (loudly) without `D:/path-tracing-deps` and checks every cite against
   `lab/numbers/classdump.rs` would turn this lane's hand measurement into a command.
5. **The six wrong code-comment ranges**, in the lanes that own `weather.rs`, the cauldrons and
   `LightningBolt`.

## Files

- `engine/law/tests/provenance.rs` — the plural form, its checks, the version-read of the manifest,
  five planted failures and their control; the census moved to 278 cites and two divided ones.
- `engine/law/tests/data/*.tsv` — 14 tables gain 173 `# source:` lines; `pearl_momentum.tsv`'s two
  cites gain their rows. No other byte of any table changed.
- `engine/law/tests/row_walk.rs`, `engine/law/src/mob.rs`, `engine/law/tests/mob_calendar.rs` — the
  three pointers the inserted cite lines moved.
- `scripts/law-judged.pl` — a table's rows are data lines.
- `lab/numbers/classdump.rs` — the reader, so the next lane re-derives these numbers with a command
  instead of trusting this report.
- `map/now.md`, `README.md` — the instrument's line, and item 3 rewritten to what is true.
