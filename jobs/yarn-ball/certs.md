# Certificates: five countdowns become causes

**Lane** `w7/certs`, worktree `D:/path-tracing-wt/w7-certs`, branch `w7/certs`, from session HEAD
`9a56d9f4`. Files owned and changed: `engine/law/src/{portal,projectiles,piston,boat,elytra}.rs`.
`jobs/yarn-ball/dedup-data.md` (the census this lane is item 14 of) does not exist at HEAD, in any
branch or in the reflog; the six sites are taken from the brief's line numbers and matched to the
code by content, and two of them have moved since those numbers were taken (piston's `Set`/`Refusal`
shape and boat's body-plus-buoyancy are in HEAD, so the numbers are the census's, not HEAD's).

## The generator

A countdown is a **cause at a computed tick**: an event arms it, a comparison against the owner's own
clock reads it, and the reset event — which every one of these sites already had — is the only thing
that clears it. What goes is the stored remainder: the count is `clock - armed_at` (derived) or a
constant, and the threshold is spelled once, in one predicate, for every reader that shares the
cause.

| site | the countdown before | the cause now | the invalidation | lines |
|---|---|---|---|---|
| `boat.rs:563,607` | `out_of_control_ticks: f32`, `+= 1.0f32` per submerged tick, `= 0.0f32` afloat; `60.0f32` tested at the eject **and again** in `can_mount` | `tick` (`Entity.tickCount`) + `sunk_at: Option<i32>`; count is `tick - sunk_at + 1`; `OUT_OF_CONTROL_TICKS` once; `BoatBody::out_of_control()` is the crossing and *both* readers use it | the boat surfaces → `sunk_at = None` | 616 → 628 |
| `piston.rs:744` | `death_ticks`, a second counter ticking 0..5 after `progress` saturates | `age: i32`, one clock advanced in `advance`; the crossing is `age >= DEATH_AGE` (2 progress + 5 client + 1) | none: one-shot, armed at `new` | 679 → 677 |
| `projectiles.rs:276` | `COOLDOWN.cool(&mut arrow.shake_time)` every tick | **deleted, not scheduled**: nothing reads it after `arrow_hit_block` sets it, so the field is the length `ARROW_SHAKE_TIME` and the cause is written on it (`hit + ARROW_SHAKE_TIME`) | the next `arrow_hit_block` re-arms | 315 → 310 |
| `elytra.rs:503` | `AttachedFirework { life, lifetime }`, `life > lifetime` | `{ life, fires_at }`, `fires_at = lifetime + 1` computed once at birth; `life >= fires_at` | none: one-shot | 417 → 417 |
| `portal.rs:298` | `portal_cooldown`, `COOLDOWN.cool` | **not done — blocked on one harness line, below** | `set_inside_portal` re-arms | 484 → 484 |

**Folded, as the brief asked.** `boat.rs:563` and `boat.rs:607` were the *same countdown* read twice
with the threshold spelled in both places: the eject in `tick_body` and the `canAddPassenger` gate in
`can_mount`. They are one crossing now, and `can_mount` takes the answer (`out_of_control: bool`)
instead of a count. The count itself is `BoatBody::out_of_control_ticks()`, derived, because the
evidence rows quote it (`evidence.txt:65` = 1, `:82` = 60).

Two smaller consequences of the same shape: the boat's counter was an `f32` that could only ever hold
integers, and its `59.9999` probe row is now unrepresentable — the comparison is exact integer
arithmetic, so that row's evidence is subsumed by `tick - sunk_at + 1` (marked in the in-file test).

## The one site I did not take

`PortalProcessState.portal_cooldown` is pinned **as a remaining count** by the harness:
`engine/law/tests/jar.rs:1630` asserts `state.portal_cooldown == p_delay` immediately after the
teleport. A deadline (`locked_until = tick + p_delay`) cannot answer that assert, and the only way to
keep it green from inside `portal.rs` is to keep a second, unread copy of the same fact — which is a
bandaid, not a certificate. It needs one line of someone else's file, and then `portal.rs` carries
`tick` + `locked_until` exactly as the boat now does:

```rust
// tests/jar.rs:1630 — the arm is already pinned by `fired_at` (line 1629), so this can go, or be
- assert_eq!(state.portal_cooldown, p_delay);
// portal.rs: `portal_cooldown: i32` -> `tick: i32` + `locked_until: Option<i32>`; the gate becomes
// `locked_until.is_some_and(|at| self.tick < at)` and the `COOLDOWN.cool` call goes.
```

**Also measured, so nobody re-derives it:** `BoatHurtState.hurt_time` is driven by the
`BOAT_HURT_TICK` rows, which assert the *remaining* value after `tick_decay` — a deadline moves those
rows. `PortalProcessState.portal_time` is likewise pinned by `PORTAL_PROC` (`pt_trig`, `pt_decay`) as
a leaky accumulator. Both stay.

## Lines (`PER_FILE=1 perl scripts/law-lines.pl`)

| file | before (`9a56d9f4`) | after |
|---|---:|---:|
| `engine/law/src/boat.rs` | 616 | 628 |
| `engine/law/src/piston.rs` | 679 | 677 |
| `engine/law/src/projectiles.rs` | 315 | 310 |
| `engine/law/src/elytra.rs` | 417 | 417 |
| `engine/law/src/portal.rs` | 484 | 484 |
| **five files** | **2,511** | **2,516** |

**+5 lines, and that is the honest direction of this fold**: a certificate costs one clock field where
a counter cost none, and the boat pays for the only clock this lane had to add (+12) because its
countdown is the only live one whose reset is an event. It is offset by the piston's deleted second
counter (−2), the arrow's dead step (−1) and the arrow's dead `in_ground_time` (−4, written twice per
tick and read nowhere; no row pins it, and all 21 jar tests stay green without it).

**Caveat on the crate total.** This worktree carries another lane's `engine/law/src/entity_contact.rs`
work: 73 code lines of uncommitted edits when this lane started, committed as `5438ef8d` while this
lane ran, and 17 further uncommitted code lines of it in the worktree now. This commit does not touch
that file. The yardstick it quotes (17,418) is what `scripts/yardstick.sh --check` measures on the
worktree — the contract the commit hook enforces — while this commit's own tree measures **17,401**.
The five files this lane changed are `2,511 -> 2,516`.

## Rows

| suite | result |
|---|---|
| `cargo test --offline -p law --lib` | 103 passed, 0 failed, 1 ignored |
| `--test jar` | 21 passed, 0 failed |
| `--test replay` | 31 passed, 5 ignored |

No witness row moved. The rows that judge each site:

- **boat**: `world_sim`'s boat rows through `sim::step_tick`, and the in-file witnesses
  `evidence.txt:65` / `:82` (count 1 after one submerged tick, 60 after sixty, then
  `!b.has_passenger`) and the `for t in 2..=60 { assert_eq!(ejected, t == 60) }` loop, which pins the
  ejection *tick* rather than the count.
- **piston**: `world_sim`'s `C_PISTON` (11 rows) drive install/advance through the sim; the in-file
  `progress_steps_half_half` now asserts the age (3..7) at the death window instead of the deleted
  `death_ticks`.
- **arrow**: `projectiles_redstone`'s `ARROW_TRAJ` (40), `ARROW_TRANSITION`, `ARROW_STICK` — the
  stick row still pins `shake_time == ARROW_SHAKE_TIME` at the hit, which is exactly what the field
  now means.
- **elytra**: the in-file 21-boost loop (`lifetime 20 -> 21 boost ticks`) and `jar_player_elytra_damage`.
- **portal**: untouched, so `vehicles_wormholes`'s `PORTAL_PROC` rows are the control: they still pass
  with the countdown exactly as it was.

## The riskiest thing

The boat's new clock. `BoatBody.tick` is advanced inside `tick_body`, so a caller that steps a boat
twice in a tick, or reads `out_of_control()` without stepping, moves the eject tick by one; the old
`f32` counter was insensitive to that because it was stepped in the same place. Pinned by
`jar_world_sim` and by the 2..=60 loop, which fails on any off-by-one.

## What another lane should own

- `tests/jar.rs:1630` (one line) → the portal's certificate, as above.
- `pearl::{is_on_cooldown, add_cooldown_end_tick}` are this lane's new pair under another name
  (`Option<i32>` due + comparison, `end > now`); one `basis::clock::Due` would hold both, but
  `basis/clock.rs` and `pearl.rs` are not this lane's files.
- The sibling lane's `entity_contact.rs` work in this worktree: uncommitted, verified untouched by
  this lane (`git diff` of it is byte-identical to what was found).
