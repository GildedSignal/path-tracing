# The push path: one candidate scan, one cramming gate

Owned file: `engine/law/src/entity_contact.rs`. Code lines `618 -> 556` (`PER_FILE=1 perl
scripts/law-lines.pl`), `log10(618/556) = 0.046` decades. No other file touched, no commit.

## The generator

**The candidate list of a mover is one filter over a total order key, fed by three routes.** State
in: the section index of every entity and the CSR grid (`counts`, `offsets`, `entries`,
`entity_buckets`, `entity_bucket_lens`, `large_entities`). State out: for one mover, the indices `j`
that are pushable by it, sorted by `(sx, zy, j)` — `sx` ascending signed, then the masked
`mojang_section_zy_key(sy, sz)`, then insertion order. One recurrence, three ways to feed it:

```
scan(ids):                                  # the one filter
    for j in ids:
        if j == mover: continue
        (sx, sy, sz, zy) = sections[j]
        if (sx, sy, sz) outside the widened section box: continue     # (-2,-4,-2, +2, 0, +2)
        if q.intersects(aabb[j]) and pushable_by(mover, j): hit += (sx, zy, j)

blen = bucket_lens[mover]
if blen > 0:   for k in 0..blen: scan(entries[offsets[bucket[mover][k]] .. +1])   # dense route
else:          for (cx, cz) in mover's own 2x2 cell span:                        # probe route
                   if let Some(b) = lookup_bucket(cx, cz): scan(entries[b])
scan(large_entities)                                                             # oversized route
sort(hit); dedup by j; emit
```

The parameters that differ between the three routes are only *where the ids come from*; the filter,
the box and the key are shared. Two routes are load-bearing, not tidying:

- a mover spanning more than one 2x2 cell stores no bucket of its own (`blen == 0`), so **only** the
  `lookup_bucket` probe reaches its neighbours;
- an oversized entity is in no bucket at all, so **only** `large_entities` reaches it. Buckets are
  assigned by AABB, so a candidate that intersects the mover always shares a cell with it — the
  probe is complete because of that, which is why dropping either route returns a *silently short*
  list and never a wrong velocity.

**Cramming is one gate, read lazily.** `crammed(max, len, roll, standing)` fires when
`max > 0 && len >= max && roll() == 0 && standing() >= max`. `roll` and `standing` are thunks
because vanilla draws the 1-in-4 roll only after `list.size() >= max`: an eager `roll` burns a draw
for every mover and moves every later draw. `len` stays a parameter for exactly that reason — the
`standing >= max` test alone implies it, but `len` decides *when* the roll is drawn.

`is_solid_collider(kind)` was a second copy of `can_be_collided_with(entity)` keyed on the kind
instead of on the entity, so it could not see `alive`; only its own test called it. Deleted, and the
test now pins `can_be_collided_with` on one constructed entity per kind.

## What each fold cost, measured

| Fold | Code lines | Rows that judge it |
|---|---|---|
| `query_pushable`'s three candidate scans → one closure (plus the dead `is_empty` / `len > 1` tail branches and the four spaced-out cell bounds) | 120 → 75 | `crowd_witness::spatial_crowd_index_is_bit_identical_to_mojang_section_order` (400 entities, literal O(N²) reference), the 720-row differential below |
| the two cramming gates → `crammed` | `push_entities` 30 → 14, gate in `step_crowd_push` 12 → 8, helper +9 | `crowd_witness::cramming_needs_size_standing_count_and_roll`, every `sim` crowd row |
| `is_solid_collider` deleted | 7 → 0 | `crowd_witness::solid_colliders_and_teams_match_26_2` |

`crammed` takes four parameters, not the three in the brief (`max, rand4, standing`): with the roll
eager, `step_crowd_push` draws once per mover instead of once per mover over the cap. The `len`
gate is what keeps the draw count identical, so it is a parameter.

## How "bit-identical" was measured

1. `cargo test --offline -p law --lib` in the worktree: **100 passed, 0 failed** (99 before, +1 new
   witness). `--test jar`: **21 passed**. `--test replay`: **31 passed, 5 ignored**.
2. No jar test matches `crowd`, `push` or `entity_contact` (0 of 21), so the push path has no tsv
   row; its witnesses are the in-file `crowd_witness` module and `sim`. I therefore built a
   differential harness (outside the repo) that prints, for every mover of seven adversarial scenes,
   the query list, the velocity bits after `push_entities` for two rolls, the cram events of
   `step_crowd_push` for three roll patterns, and the number of times the roll closure is drawn for
   `max = 0` and `max = 24`. Scenes: dense cluster straddling section borders with passengers,
   climbers, spectators, vehicles and all four team rules; a wide field mixing 8×2×8 and 6×2×6
   bodies with players; three wide movers packed with neighbours inside and outside; exact cell and
   section borders on the negative side (`-2.0, -1.999, -0.0, 0.0, 1.999, 2.0, -16.0, -18.0`);
   degenerate and NaN boxes; 23/24/25-neighbour cramming; every `ContactKind` as mover and as
   candidate. **720 rows, byte-identical between the original file and the folded file**, on a
   pristine copy of the crate at HEAD (so a neighbouring wave's in-flight edit could not colour it).
   The roll-draw counts match too (`max=0 -> 0` draws, `cram24 -> 25` draws).
3. Ablation, on the same 720 rows: drop the probe → **19 rows move** (`mix q 0` goes 27 → 0
   neighbours); drop `large_entities` → **108 rows move** (`wide q 40` goes `[41]` → `[]`). The
   harness bites, so its verdict means something.

## New witness (in the file, `#[cfg(test)]`)

The in-repo oracle test only used players, boats and shulkers, so both danger routes were
unwitnessed. I extracted the literal Mojang O(N²) reference into `against_mojang(base) -> crams`
(route-agnostic: it is the same oracle for all three routes) and added
`wide_mover_and_oversized_candidate_take_their_routes`: three movers 6–8 blocks wide with
neighbours inside and outside them, plus one 40×4×40 candidate every mover is inside. Ablating
either route from the folded code makes that test fail (both checked), and dropping a route now
fails a named test instead of silently shortening a list.

## Not measured, and the one risk

- **perf_core is noise today.** Interleaved A/B, 3 reps each, `--release --ignored`: old
  `dense_clusters8` 201–308 ns/entity, new 254–340; `parade` old 106–127, new 95–123. The ranges
  overlap, and the untouched `fluid`/`piston` rows moved by the same amount between runs, so this is
  machine load from the other waves compiling, not the fold. The one clean pair at the start of the
  session (86.0 / 250.8 ns/entity) cannot be compared with these. **Not measured.**
- **`query_pushable` still slices `span(bucket)` twice** for the same bucket shape; folding the two
  routes' *bucket* iteration would need a bucket-id list, i.e. an allocation on the wide-mover path.
  Left alone.
- **Riskiest thing touched:** the `hit` vector is now a parameter of the closure instead of
  `self.hit_scratch` being captured, because a closure holding `&mut self.hit_scratch` cannot also
  call `self.lookup_bucket` inside the probe loop. That split borrow is the one place where the fold
  decided the shape of the code rather than the other way round; the 720 rows say the vectors are
  identical.
- The `step_crowd_push` roll stays lazy, so its contract is unchanged: a future caller with a real
  RNG gets vanilla's draw count. Nothing in the repo passes a real RNG to it today (`perf_core`
  passes `|_| 1`, the in-file test `|i| (i % 4)`; `sim.rs` draws `next_int_4()` itself and calls
  `push_entities`), so this is a contract, not a row.

## For another wave

- **The 6-row contact table is still three `match kind` blocks** over the same six kinds, 39 code
  lines: `is_pushable` 9 (§`LivingEntity.isPushable`), `can_be_collided_with` 9
  (§`Entity.canBeCollidedWith`) and the `do_push` dispatch 21 (`Shulker` a bare return, `Boat`
  behind `boat_push_gate` 7, `Living`/`HappyGhast` behind `!sleeping`). One row per kind —
  `(pushable: predicate, solid: predicate, push: action)` — reproduces all three. That is inventory
  rank 9's "6-row contact table", not done here: it needs `boat_push_gate` and `do_push`'s split
  arms, which the brief did not give me.
- **`can_be_collided_with` has no caller outside its test**, and neither did `is_solid_collider`.
  Solidity is a fact the settle cascade and `clearance` may want; today it is law text with a
  witness and no user. Worth deciding before it is deleted in a "no caller" sweep.
- `crowd_witness`'s scene generator (`next_f` behind an LCG) is duplicated in shape with the
  `sim` crowd test; both are test-side.
