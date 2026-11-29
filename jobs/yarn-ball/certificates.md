# certificates: the rest schedule, and the effect period as a schedule

Branch `w6/certificates`, from session HEAD `9a56d9f4`. Owned: `engine/law/src/items.rs`,
`engine/law/src/effects.rs`. Two lines outside them, both stated below.

`jobs/yarn-ball/dedup-data.md` **does not exist** — not in the tree, and no commit on any branch
ever created that path. Per your instruction I worked from the item text in your message, which I
verified against the code before changing anything: `items.rs:426-472` holds exactly the four
polls, `effects.rs:48-50` is `duration % interval`, `:168` is the countdown. Row placement: the
new lane-owned table `tests/data/items_rest.tsv` plus `tests/certificates.rs`; the shared
`world_items_vehicles.tsv` and `tests/jar.rs` are untouched.

## Item 13 — the at-rest item: four polls → one schedule

**Polls deleted** (`tick`, was 426-472; `ItemBody` lost `tick_count`, `pickup_delay`, `age`):

| poll | was | now |
|---|---|---|
| count up | `body.tick_count += 1` | gone; `now` is passed in |
| pickup | `if pickup_delay > 0 && != INFINITE { pickup_delay -= 1 }` | `rest.is_pickup(now)`, one comparison |
| gait | `(body.tick_count + body.id) % REST_MOVE_MODULUS == 0` | `rest.is_gait(now)` |
| merge | `body.tick_count % interval == 0` | `rest.is_merge(now)` |
| age | `if age != INFINITE { age += 1 }` | `rest.is_despawn(now)`; `age(now)` is read |

`Rest` carries the four crossings as **absolute ticks**, computed once at rest entry:

```rust
fn on_or_after(base: i32, period: i32, now: i32) -> i32 { now + (base - now).rem_euclid(period) }

pub struct Rest {
    entered_at: i32, pickup_at: Option<i32>, gait_at: i32,
    merge_at: i32, merge_every: i32, despawn_at: Option<i32>, age_at_rest: i32,
}
Rest::at_rest(now, id, pickup_delay, age) -> Rest   // the schedule
Rest::is_gait / is_merge / is_pickup / is_despawn(now) -> bool
Rest::pickup_delay(now) / age(now) -> i32           // read, never counted
```

Every kind that cannot cross is `None`, and that emptiness is the certificate. **Invalidated by**:
a move (a `crossed_block_boundary` re-times `merge_every` to 2 and re-derives `merge_at`), a
pickup, a merge, and a block edit under it — each re-runs `Rest::at_rest`.

**Rows** — `tests/data/items_rest.tsv`, section `rest`, 12 rows, one per crossing kind, each
listing the *absolute tick numbers* it fires on: gait ×3 (phases 0, 7 and a shifted origin),
merge ×2, pickup ×4 (finite, 1, 0, infinite), despawn ×3 (near, exact, unlimited). The two rows
that did not exist before — the gait and the pickup gate — are the ones your item named first.
**The same 12 rows pass on both sides**: row-by-row they are asserted against the per-tick law and
against the schedule in the same test, so neither can drift alone.

Two facts the rows found, both fixed rather than papered over:

- **`despawn` was a level, not an edge.** `age >= LIFETIME` re-reported on every later tick,
  because a dead item was still being ticked. An event happens once; the row pins the tick, and
  the certificate makes it once.
- **A row claiming merge interval 2 was wrong and was deleted.** At rest the cadence is the
  resting one, 40; 2 is the moving cadence and is unreachable at rest. The interval column is now
  an assertion — the observed spacing must equal it.

**Lines**: `items.rs` **495 → 555** (+60). This is growth. The four polls were five expressions
and three fields; what replaced them is a seven-field schedule with a derivation and five readers,
and a witness hook. The polls are gone, the line count is not smaller, and I am not going to
present one as the other.

## Item 1 — the effect period: `duration % interval` → `Period`

**Poll deleted**: `period_fires`'s `interval <= 0 || duration % interval == 0` body. It is now

```rust
pub struct Period { first_in: i32, every: i32, ends_in: i32 }
Period::of(duration, amplifier, base) -> Option<Period>   // None: infinite reads the tick count
Period::next_in(now) -> Option<i32>                       // the skip a scheduler takes
Period::offsets() -> impl Iterator<Item = i32>            // every fire to the end

period_fires(duration, amplifier, base) = Period::of(..).map_or(fallback, |p| p.first_in == 0)
```

`first_in == 0` is exactly the old modulo: the modulo was the crossing discovered late, the
certificate is the same crossing computed forward. `base >> (amplifier & 31)` survives inside
`Period::of`, which is where a schedule is derived.

**Rows** — `items_rest.tsv` sections `period` (7 rows: `first_in`, `every`, `ends_in`) and `fires`
(3 rows: the full expansion over the countdown). Each row is asserted twice: against the per-tick
`period_fires` observation and against `Period::offsets()`. `player.rs`'s
`wither_should_apply_effect_tick` still routes through `period_fires`, and a third test pins the
two entry points together so they cannot drift.

**Lines**: `effects.rs` **206 → 248** (+42).

**What is NOT done here, and I am not claiming it.** The brief asks the schedule to be
*re-derived when a stronger effect lands*. I did not carry a `Period` on `MobEffectInstance`, so
`update` does not re-derive one and `should_apply_effect_tick_this_tick` still asks per tick — now
via the schedule, but still per tick. The skip that `next_in` exists for is taken by no caller:
`tick_effects` and `tick_server` have **no production caller at all** (only their own in-file
tests), so wiring the walk means changing `core.rs`, which is outside this lane. Deriving the
certificate and then storing it on an instance nothing drives would have been the bandaid.

## Rows run

- `cargo test -p law --lib` — **101 passed**.
- `cargo test -p law --test certificates` — **3 passed** (22 rows: 12 rest, 7 period, 3 fires).
- `cargo test -p law --test jar` — **21 passed**.
- `cargo test -p law --test replay` — **31 passed**, 5 ignored.
- `stone_motion_replays_jar` and `water_float_replays_jar` pin exact f64 velocity bits per tick and
  both still pass, so the certificate did not move the motion trace.

Law total **17,347 → 17,445** (+98): +60 items, +42 effects, −4 from the two poll bodies.

## The two lines outside my files

- `pub mod effects;` in `lib.rs` (was private): the module's items were already `pub` and the
  period rows must reach `period_fires` from the integration test.
- Nothing else. `world_items_vehicles.tsv`, `tests/jar.rs`, `core.rs` and `player.rs` are untouched.

## For another lane

1. **`tick_effects` has no production caller.** The effect certificate cannot be walked until
   `core.rs` drives it from a schedule; that is where `Period::next_in` gets spent.
2. **`ItemEntity.tick` has no production caller either.** The rest schedule is the shape a
   `sim`-side item pass needs; today only the witness runs it.
3. **`Rest` is re-derived by the caller, not by an edit hook.** A block edit under a resting item
   must call `Rest::at_rest` again; no such hook exists in this lane's files.
