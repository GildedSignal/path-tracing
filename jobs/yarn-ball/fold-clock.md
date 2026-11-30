# fold-clock: the landing clock does not have

Branch `w15/foldspec-clock`, worktree `D:/path-tracing-wt/foldspec-clock`, base `907d471a`.
This lane has **no build slot and needed none**: nothing under `engine/` was touched, no test was run,
and every number below is a grep, a line count, a jar read, or a print from a throwaway binary at
`D:/path-tracing-target/w15-foldspec-clock-probe` (`Measured`, below). The deliverable is a deletion
to be made, not a feature to be added — and, measured, **17 code lines**, so read the last section
before reading this one as a plan.

The six silos: `item`, `tnt`, `scheduled-tick`, `weather`, `random-tick`, and the effect periods
(`poison`, `effect:wither`). Files read: `basis/clock.rs` (251), `items.rs` (1140), `effects.rs` (647),
`block_hooks.rs` (1046), `weather.rs` (449), `growth.rs` (410), `tnt.rs` (213).

## clock today, in one sentence

`step` is `n <- n * mul + add` pinned to the width; everything temporal is that recurrence read as a
value (`Step`), a cool (`Cooldown`), a crossing (`Crossing<T>`), a rate (`Rate`), a phase
(`next_wake`, and `in_phase` = the same asked at `n`), or a halved interval (`reduced`). It is the
right vocabulary and it is nearly complete. What it does not have is a **noun for a thing that is
owed**: `next_wake` is a phase with origin 0 and no end, and there is no form at all for a landing
that happens once.

## What clock must say

The jar carries a deadline in **two faces and one conversion**: in memory a scheduled tick is an
absolute time — `ScheduledTick.triggerTick` is a `J` (`jar 26.2 ScheduledTick.triggerTick 0-4`,
`ScheduledTick.<init> 0-36`) and `LevelTicks.tick 0-75` drains against it; on disk the same tick is a
remaining amount — `SavedTick.delay` is an `I` (`jar 26.2 SavedTick.delay 0-4`), written by
`ScheduledTick.toSavedTick 0-26`. A body's own counter is the remaining face: `PrimedTnt.TAG_FUSE`
(`"fuse"`) against `DEFAULT_FUSE_TIME` (`S`, `80`) and `NO_FUSE` (`I`, `-1`); `ItemEntity.age` and
`ItemEntity.pickupDelay` (`I`) against `LIFETIME` (`I`, `6000`), `INFINITE_LIFETIME` (`-32768`) and
`INFINITE_PICKUP_DELAY` (`32767`); `MobEffectInstance.INFINITE_DURATION` (`I`, `-1`) against its
`duration`. The law keeps the remaining face in three modules (`items`, `tnt`, `effects`) and the
absolute face in four (`items`' `Rest`, `certificate::Crossing`, `sim::CellTurn.at`, `mob::next_turn`),
and converts between them by hand in four places — that is the whole of the yarn here.

So clock must say **one noun: a landing.** An absolute tick a row owes, in two shapes and with the
`Option` that says "none", plus the one clamp that turns a delay into it. It must not say the wheel
entry (that is `certificate::Crossing { at: u64 }`, which already exists) and it must not say a draw
(a draw is memoryless; `next_wake` cannot answer "did the world choose this cell").

Per carrier, what is missing and what is not:

**A fuse.** Nothing is missing. `PrimedTnt.tick 0-147`'s `fuse - 1` then `<= 0` is
`Crossing { step: -1, at: 0, land: 0 }`'s fire, and `NO_FUSE = -1` is a fuse **already past the
bound**, which is exactly what a `Crossing` does and exactly what a `Cooldown` does *not* (a cool
holds a value past its pin and fires nothing). The row is TNT's, not clock's: clock owns the reading,
`tnt.rs` owns `80` and `-1`.

**A pickup delay.** Missing: clock's vocabulary has no one-shot. Every `Period` recurs; a pickup
delay is `Some(now + delay)` and never again, with `32767` (`INFINITE_PICKUP_DELAY`, `setNeverPickUp
0-7`) spelled as `None`. That reading is currently `items::Rest::pickup_at`, i.e. `Option<i32>` — the
`Option` **is** the reading and must survive the fold.

**A despawn.** Same shape with a floor: `now + (LIFETIME - age).max(0)`, so an item already past
`6000` despawns now rather than never. The clamp is load-bearing and it is a **band**, not
saturating arithmetic: the probe below shows `6000i32.saturating_sub(age)` disagrees with
`(6000 - age).max(0)` on 34,000 of 80,000 ages, because one clamps at zero and the other at
`i32::MIN`. Clock must say the band or say nothing — a `saturating` spelling here is a bandaid that
reads right and is wrong.

**A rain phase.** Missing: nothing but ownership. `ServerLevel.advanceWeatherCycle 0-557` is three
countdowns (draw `12000..180000` or `12000..24000`, land on 0, toggle), one cool, and two `0.01f`
ramps that rest on the bound their switch names. The countdown-with-a-redrawn-spacing is
`Period::retime` — which already exists, in `items.rs`, written for the merge cadence and judged by
the clock's own witness. So the rain phase is a `Period` whose `every` is drawn at each landing, and
the only thing wrong is that `Period` lives in the item module.

**A cell owed deadline.** Missing: the conversion. `block_hooks::scheduled::Turn.next` is
`Option<(u32, TickPriority)>` (`block_hooks.rs:941`) — a delay; `sim::CellTurn.at` is `u64`
(`sim.rs:381`) — an absolute; and the world converts by hand at `ticks.max(0) as u32`
(`block_hooks.rs:957`, `sim.rs:1470`, `sim.rs:2771`, and again as `dispense_after.max(0) as u32` at
`sim.rs:2786`). Four spellings of one clamp, where the jar has one conversion in one place.

**The effect period.** Missing: nothing. `MobEffect.shouldApplyEffectTickThisTick 0-1` is a 2-byte
base, and the three periodic kinds each carry their own 23-byte body — `PoisonMobEffect`,
`WitherMobEffect`, `RegenerationMobEffect` all read `shouldApplyEffectTickThisTick 0-22` from the jar,
i.e. Mojang writes the rule three times and the law writes it once. The law is already ahead; the
only question is whose one copy it is.

## The deletions, module by module

Line counts are `wc` on the named ranges; "code" excludes comment and blank lines.

| fold | what goes | where | deleted | added | net |
|---|---|---|---|---|---|
| **1** `period_seat` is `rest_seat` | the whole constructor + its stale excuse | `effects.rs:377-388` | 10 code / 12 lines | 0 | **−10** |
| **2** `period_fires` is `in_phase` | the hand-written `rem_euclid` phase test | `effects.rs:77-83` | 3 code / 7 lines | 0 | **−3** |
| **3** `on_or_after` is `next_wake` | the origin-carrying phase arithmetic | `items.rs:387-393` | 3 code / 7 lines | 0 | **−3** |
| **4** the fuse is a `Crossing` | `body.fuse -= 1` and the `<= 0` | `tnt.rs:207-212` | 1 code | 0 | **−1** |
| **5** `Period` belongs to clock | a move, not a fold | `items.rs:395-434` | 21 code (moved) | 21 (in clock) | 0 |

What each silo gets out of it, and what it keeps:

- **`item`** keeps everything it is *for* — `LIFETIME`, the three `INFINITE_*`, the four `Rest::is_*`
  readings that `items::tick` calls, and the four wheel entries. It deletes its copy of the phase
  arithmetic (fold 3) and hands `Period` to the module that is already named in `Period`'s own doc
  comment ("`clock::next_wake` is the arithmetic under `Period::at`") — the comment is the yarn.
- **`tnt`** keeps the mouth, the six causes and `PRIMED`. It deletes one statement and gains
  `pub const FUSE: Crossing<i32>` — a *row*, in `tnt.rs`, of clock's reading: the fuse is TNT's
  number and clock's face.
- **`effects`** deletes 13 code lines (19 with their comments) and keeps `MobEffectInstance`,
  `apply_effect_tick`, the three bases (25 / 40 / 50, which are the *row*) and `Period::of` (which is
  the effect's frame). It stops re-exporting `Period` from `items` and stops carrying a second `Seat`
  constructor.
- **`weather`** deletes nothing. See the refusal below — this is measured, not reluctant.
- **`growth`** deletes nothing. `age_cycle` is `Property.cycle`, not a cadence. See the refusal.
- **`block_hooks`** deletes nothing. `Turn.next` is `certificate`'s deadline, not clock's.

## The order, by deleted lines

**Fold 1 first: `effects::period_seat` → `items::rest_seat`.**

The two functions are the same eight fields, and the second is the first with its two literals
promoted to parameters:

```rust
fn period_seat(row: u16) -> Seat {          fn rest_seat(class: Class, id: i64, row: u16) -> Seat {
    Seat {                                      Seat {
        class: Class::Gait,                         class,
        priority: TickPriority::Normal,             priority: TickPriority::Normal,
        id: 0,                                      id,
        owner: Generator::Gait,                     owner: Generator::Gait,
        evidence: Evidence { table: Table::ItemsRest, row },
        local: Local::ROOT,                         local: Local::ROOT,
    }                                           }
}                                           }
```

`period_seat(row) ≡ rest_seat(Class::Gait, 0, row)` — identically, field for field, with no reader in
between. Its doc justifies itself on a fact that has expired: "the wheel's `Generator` registry names
three owners and none is an effect" (`effects.rs:377-378`), while `certificate.rs:209-224` names six
(`Daylight`, `RedstoneClock`, `Gait`, `Sensor`, `Cell`, `Mob`) and `Mob`'s own doc cites
`items::rest_seat` borrowing `Gait` as the precedent. Two call sites change in place
(`effects.rs:396`, `399`); `rest_seat` becomes `pub(crate)`.

*The witness that keeps it honest:* `tests/certificates.rs:280-304`. It places 10 effect entries on
the wheel and asserts each one's class is `Class::Gait | Class::Sensor`; it also asserts
`support_of.len() == 12` and `placed == 48` for the item side. All three numbers are unchanged by
this fold because not one field of the seat moves. `tests/data/items_rest.tsv` (22 rows: 12 `rest`,
7 `period`, 3 `fires`) is untouched, and `tests/clock_wheel_witness.rs`'s effect site — seated
`Table::Unwitnessed`, because a phase has no row of its own — is untouched.

**Fold 2 second: `effects::period_fires` → `clock::in_phase`.**

`period_fires(counter, amplifier, base)` is `every <= 0 || counter.rem_euclid(every) == 0`. That is
`in_phase` with `every = base >> (amplifier & 31)`, character for character, including the
`every <= 0` case where both say "fires". The probe below checks it on **67,715,712** points —
`base` 0..=128, `amplifier` 0..=63, `counter` −4096..=4096, plus the `i32` corners — and fails
nowhere. The three arms at `effects.rs:139-141` keep one line each:
`clock::in_phase(duration, interval(25, self.amplifier))`.

*The witness:* `tests/data/items_rest.tsv`'s three `fires` rows (15 offsets over durations 100, 100
and 37 at amplifiers 0, 1 and 2) and the unit test `periods_match_the_jar_tables`
(`effects.rs:413`, 18 rows of `(kind, amplifier, first)`), which is the jar's own
`shouldApplyEffectTickThisTick` read back as "the smallest duration that fires". Both must give the
same verdicts before and after; the point of the fold is that they cannot tell.

**Fold 3 third: `items::on_or_after` → `clock::next_wake`.**

`on_or_after(origin, every, now)` is `now + (origin - now).rem_euclid(every)`, and
`next_wake(n, period)` is the same with its origin at 0. Shifted: `on_or_after(origin, every, now) ≡
next_wake(now - origin, every) + origin`. Checked on **51,353,664** points
(`every` 1..=64, `origin` −200..=200, `now` −1000..=1000), no failure. That single line is worth more
than its three code lines: it is what lets clock own the origin and the end (fold 5) without owning a
second phase, so it is the fold that makes folds 2 and 5 *folds* instead of special cases.

*The witness:* the merge cadence, and nothing else exercises `retime`. `tests/clock_wheel_witness.rs`'s
row `items.rs:470` pins 40 at rest and 2 while a boundary is crossed, and `items_rest.tsv`'s two
`rest merge` rows pin the ticks (`40,80`). A shift that is wrong by one shows up there as `39,79`.

**Fold 4 last: the fuse.** One statement, and it carries a caveat that must be written down with it:
the *fire* agrees for all 241 fuses in [−40, 200]; the *landing* does not, for 41 of them, because a
`Crossing` lands on 0 while a hand countdown keeps going negative. The fold is sound **only because
`Tick::Spent` discards the body**, so `body.fuse` is never read afterwards. If a later lane reads the
fuse after the burst — for a stats counter, a replay — this fold stops being sound and the probe line
above is the reason. *The witness:* `tests/tnt_witness.rs` with `tests/data/tnt.tsv` (34 rows),
including `NO_FUSE` at `tnt_witness.rs:151`.

**Fold 5 is not a fold.** Moving `Period` and `NEVER` into `clock` deletes nothing; it relocates 21
code lines. It is listed because it is the untangling the other folds rest on and because
`effects.rs:51`'s `pub use crate::items::Period;` is the yarn in the open — an *effect's* period type
re-exported out of the *item* module.

## Refused, with the number that refused it

**`weather` — 0 lines.** `Sky::advance` is 42 lines (`weather.rs:116-157`) carrying seven clock
rules: three countdowns, two toggles, two ramps. Measured form by form:

- a countdown is `if t > 0 { t -= 1; if t == 0 { toggle } }`. `Crossing::tick` returns the fire, but
  the `t > 0` guard cannot go: the jar resamples on the tick *after* the toggle, so `tick` on `t = 0`
  would fire again and land on 0 forever. `Cooldown::cool` returns `()`, so the guard cannot even ask
  it. Same seven lines either way.
- a ramp is `Crossing<f32> { step: ±0.01, at: bound, land: bound }.next(v)` plus the sign, which is
  more characters than `(v + step).clamp(0.0, 1.0)`.
- the only real duplication is inside the module — thunder's seven lines against rain's seven, one
  apart by a constant pair — worth perhaps 7-10 lines, and it is blocked: it needs `Sky`'s three
  timers to become one array, and `tests/weather_witness.rs:130-132` asserts `clear_weather_time`,
  `thunder_time` and `rain_time` **by name** while `weather.tsv`'s 7 `SKY` rows carry them in columns
  3-5 and 16-18. A fold may not move a row.

`weather.rs:1-8` already says this in its own words ("written as Mojang writes them, because the
basis' row costs a line more than the arithmetic it replaces"). I measured the claim rather than
inheriting it, and it holds. **Refused; the fold's deletion is zero.**

**`random-tick` — 0 lines, and the map's evidence pointer is wrong.** The law has no cadence at all:
`growth.rs:10` says "the random-tick cadence is the world model's, not the cell's", and a grep of
`engine/` finds the cadence nowhere. The jar's is `ServerLevel.tickChunk 0-274` (and the cell's own
turn is `ServerLevel.tickBlock 0-24`). The map points at `growth::age_cycle`, which is
`(age + 1) % values` (`growth.rs:242-247`, 6 code lines) — `Property.cycle`, a **property** cycle, not
a cadence and not a phase: `clock::in_phase(age + 1, values)` fires only at 0, while the property
cycles at every step. Folding it into clock would be wrong, not small. What the map's `folds-when:`
("the section's three choices a tick") names is a draw, and a draw is memoryless — the right home is
`growth`'s own `Wait`/`Draw` (33 lines, 20 code), which already exists. **Refused; the silo's real
defect is that its evidence names a cycle, and that is a map edit for the integrator, not a lane.**

**`scheduled-tick` — 0 lines in `block_hooks`.** The deadline exists twice by the jar's own design
(`ScheduledTick.triggerTick` `J` vs `SavedTick.delay` `I`), so a second copy is not the defect. The
defect is that the *conversion* is written four times (`block_hooks.rs:957`, `sim.rs:1470`,
`sim.rs:2771`, `sim.rs:2786`) where the jar writes it once. Making `Turn.next` an absolute `at`
changes `Turn`'s shape and five device signatures, deletes nothing in `block_hooks`, and moves the
conversion into `sim`, which already has it three times. **Refused for clock.** The fold that would
delete belongs to `certificate::Crossing { at: u64 }` and lands −3 lines in `sim.rs`; it is named for
the integrator, not claimed here.

**The `now + delay` clamp as a clock noun.** I proposed `clock::due(now, delay)` and the probe killed
it: `LIFETIME.saturating_sub(age)` is not `(LIFETIME - age).max(0)` — **34,000 counterexamples of
80,000** ages in [−40000, 40000]. The noun is `certificate::Crossing { at: u64 }`, which exists;
clock's share is the arithmetic, which exists. **Refused.** Writing it as `saturating` would have
been the exact bandaid the contract forbids, and it took a probe to see it.

**Deleting `period_certificate` and `rest_entries` because nothing calls them.** True as measured:
`effects::period_certificate` has callers only at `effects.rs:396` and `399` (itself, as the derive
pointer) and `tests/certificates.rs:299`; `items::rest_entries` only at `tests/certificates.rs:275`
and `344`. Neither is read by any tick path. Deleting them would delete the only *statement* that an
at-rest item costs no per-tick work and that an effect's period is a form — the two claims this
silo exists for — while leaving the code that does the work. **Refused.** What I say instead, for the
integrator: 48 item entries and 10 effect entries are placed on the wheel and read by nobody but a
test, so `placed` proves a census, not a verdict. That is a fact about the wave, not about this fold.

## Measured

**The identity probe** (`D:/path-tracing-target/w15-foldspec-clock-probe/probe2.rs`, `rustc -O
--edition 2021`, one binary, printed once):

```text
fuse landing differs for f0 in Some(-40)..Some(0) (41 values)
check                            checks    fails
1 phase=in_phase               67641408        0
1b phase edge                     74304        0
2 on_or_after=next_wake        51353664        0
3 fires=in_phase               13275648        0
4a fuse fire                        241        0
4b fuse landing                       1        1
5 despawn clamp                   80000    34000
TOTAL 132425266 checks, 34001 fails
```

Read it as: folds 2 and 3 are exact total functions on the domains the law can reach; fold 4's fire
is exact and its landing is not, which is why the body must stay discarded; and my own proposed
`saturating` clamp for the despawn is wrong 42.5 % of the time.

**The jar**, read with `lab/numbers/classdump.rs` (copied outside the tree, built with the same
`rustc`) against `D:/path-tracing-deps/minecraft-26.2-server.jar` (sha256 `cdacdfb2…3ec5`, which no
file in the tree records: `scripts/versions.json`'s 26.2 block carries `clientSha256` and no
`serverSha256`), whose
`META-INF/versions/26.2/server-26.2.jar` (sha256 `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`,
the hash `basis/clock.rs` cites) holds the classes cited throughout:
`PrimedTnt.DEFAULT_FUSE_TIME field S = 80`, `PrimedTnt.NO_FUSE field I = -1`,
`PrimedTnt.TAG_FUSE = "fuse"`, `PrimedTnt.tick 0-147`;
`ItemEntity.LIFETIME field I = 6000`, `INFINITE_PICKUP_DELAY = 32767`, `INFINITE_LIFETIME = -32768`,
`ItemEntity.age field I`, `ItemEntity.pickupDelay field I`, `ItemEntity.tick 0-558`;
`MobEffectInstance.INFINITE_DURATION field I = -1`, `MobEffectInstance.tickServer 0-100`,
`MobEffect.shouldApplyEffectTickThisTick 0-1`, `PoisonMobEffect` / `WitherMobEffect` /
`RegenerationMobEffect` `.shouldApplyEffectTickThisTick 0-22` each, `HungerMobEffect` `0-1`;
`ScheduledTick.triggerTick field J`, `ScheduledTick.<init> 0-36`, `ScheduledTick.toSavedTick 0-26`,
`SavedTick.delay field I`, `LevelTicks.schedule 0-50`, `LevelTicks.tick 0-75`,
`TickPriority.value field I`;
`ServerLevel.tickChunk 0-274`, `ServerLevel.tickBlock 0-24`, `ServerLevel.advanceWeatherCycle 0-557`.

That last one is 557, while `weather.rs:109`'s comment says `@0-558`. `jobs/yarn-ball/provenance.md`
already named that off-by-one and refused to repair it because rows may not move; this is an
independent second read agreeing with it, not new work. One more stale cite, same shape and inside one
file: `tnt.rs:8` cites `PrimedTnt.tick @0-63` while `tnt.rs:196`, the member's own doc, says `@0-147`
— and the jar prints `0-147`, so line 8 is the stale one.

**The tree, unmoved.** 12,215 rows in 98 tables, `scripts/witnesses.floor` 12,215 — this commit adds
one markdown file and touches nothing else (`git status` empty before it). The generator basis is
`body, cell, clock, ray, scale, sweep` plus `mod` (7 files, `engine/law/src/basis/`); clock carries no
census row and `scripts/port.map.tsv:271` files it as unplaced — "a generator the law is built from,
not a mechanism of nature: it carries rows, it is not one".

**The meter, on this base and before anything of mine** (`PORT_NO_TESTS=1 scripts/port.sh --check`,
clean tree): `FAIL 1`, the note being `scripts/port.map.tsv:18  engine/law/src/mob.rs declares no
'spawn'`, and the tally `43.0 % (245 of 486) — rows 39.9 %, silos 2.5 % (48 named), judged 49.6 %;
weighted 33.6 % … yarn 28 generators + 3 kernels, 48 silos named, 0 reduced`. The `FAIL` is
pre-existing and not this lane's; saying so here saves the integrator a bisect.

## The one thing the integrator must know

**The ladder cannot record any of these folds.** `scripts/port.sh:148-156` refuses a `reduced` row
whose `absorbed-by:` does not name a **census row** — `note($where, "'$raw' is reduced by '$a',
which is not a census row") unless $key_of{$a}`. `clock` is not in `scripts/port.census`: 490 lines,
and no line matches `clock`. So after the 17 code lines above are deleted into clock, the six silos
stay `silo` and `0 reduced` stays 0: **the meter would read exactly as it reads today.** Two of the
six could not name a substitute either — the census holds no `explosion`, so `tnt`'s own
`folds-when:` ("the blast becomes a row of explosion") cannot be written as an `absorbed-by:` today
either.

So the choice is the integrator's and it is one of three: `reduced` learns to name a `basis/`
generator (one clause in `port.sh`); or a folded silo is written `row` with the generator as its
evidence and `reduced` is reserved for a silo absorbed by another *mechanism*; or the census gains
generator names, which its own header forbids without a jar version bump. Until one is picked, a lane
that folds a rule into a generator cannot report a fold, and `0 reduced` keeps meaning "no fold has
happened" whether or not one has — which is the one place in this wave where the instrument and the
goal disagree.

Second, for the diff: folds 1, 2 and 3 are independent of each other and each is provable on its own
(the probe above proves 2 and 3; fold 1 is field identity). Fold 4 is the only one whose soundness
depends on a fact outside itself — that the bursted body is never read again — so if the integrator
takes one, take 1, 2 and 3 and leave 4 to a lane that can run `tests/tnt_witness.rs`.
