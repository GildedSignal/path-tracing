port-13: tasks closed 0 of claimed 2 (both returned: b2's mob draws are port-4's, b1's item collision port-2's); the queue's open work is builds other lanes hold, so this lane took frontier family 0 (`queue/family-0`) and judged the falling block's own state: family `fall` (4 scenarios), the body's `Time`, `fall_distance`, carried block, hurt row and drop flags judged; PASS 286 -> 290; ratchet ok (nothing fell); law +32 -11 lines; returned: 7b7e4935d663 (a zombie's ten draws a tick are the mob tick, b2, port-4), 797a9f844680 (the item body's lateral collision is b1, port-2).

## This session in the order it happened

1. **The gate on the merge** (`git merge port/judge`, fast-forward): `judge.sh` exits 0, 286 PASS,
   91 FAIL, 22 REFUSED, 1 INERT, nothing fell; `cargo test --release` green (the law's 390).
2. **The queue handed out builds other lanes hold.** `claim` gave `7b7e4935d663` (a zombie's ten
   draws a tick) - the mob tick, `b2`, port-4's - and then `797a9f844680` (the item's lateral
   collision) - `b1`, port-2's - and claimed the first again after each release, because a released
   task grows by its `returned:` line and `claim` takes the largest file first. Both went back with
   their line. What is left open is stale: `ed3ea9dce447` (`up_under_sand`) and `45b2fef8a25f`
   (`item_on_ice`) pass in this lane's baseline, `afb57cf0a70e`'s header is a `returned:` line, and
   `108e8e4f5b0e`, `fccdfc37764b` and `4f509090bd83` name scenarios (`skeleton_in_daylight`,
   `tnt_primed-min`) the corpus no longer holds.
3. **Frontier family 0 claimed** (`queue/family-0`): judge what is called ported. The falling
   block's flight is judged down to its cells; its own state was not judged at all, though
   `FallingEntity` already carries every field the game serializes (`Time`, `fall_distance`, the
   carried `cell`, `drop_item`, `cancel_drop`, `hurt_entities`, the hurt row). Family `fall/`:
   `gravel_short_drop`, `anvil_long_drop`, `sand_through_water`, `two_bodies`.
4. **`state_of` reports it**, and the state immediately named three law defects, each its own
   parting: every kind's `FallHurtMax` was 0 (the field's default is 40 for every falling block, and
   `setHurtsEntities` names the same 40); a brushable's body had `DropItem 0` where the jar's
   `disableDrop` writes `CancelDrop 1` and leaves `DropItem` 1; and `gravel_column` parts on
   `fall_distance` at tick 36 - `Entity.move` resets a fall in flight *before* it moves, when the
   body carries a distance **and** moves at least a block (`lengthSqr >= 1`), looking `min(|v|, 8)`
   ahead for a water cell or a `fall_damage_resetting` block. That is why a gravel through a
   twenty-block water column keeps its distance for twenty ticks and then starts again from 1.0138.
   It is also why the anvil into a lake is hurt by the whole fall: the namesake of the old comment.
5. **A body the level removed has no state.** The judge printed the law's state for a discarded body
   for as long as it stayed in `falling_blocks`, so `Time` and `BlockState.Name` parted one tick past
   the game's last row. `state_of` now skips any held body whose `removed` is set - the game lists a
   body only while it is there.
6. **The gate**: 290 PASS (rose 4, fell 0), `--accept` records it; the law's tests green.

## What is still unjudged on this body, and why it stays

`Air`, `Fire`, `Invulnerable` and `PortalCooldown` are the four paths a falling block still prints
unjudged: a falling body never runs `Entity.baseTick` (its `Air` is 300 at every tick of every
scenario here, even through twenty cells of water), so reporting them would be four declared
constants nothing derives - against the principles, and unjudged is the honest count. They become
real the day a port gives a falling body a base tick (a portal, fire, a bubble column).

## The register the next lane inherits

- `state_of`'s skip on `removed` is a rule for every held kind, not just the falling block: it is
  the place the item body (`Age`, `Time`, `PickupDelay`), the living body (`fall_distance`, `Health`,
  `Fire`) and the boat report from when their lanes port them.
- The queue's `claim` order makes a returned task bigger than its siblings; a lane that returns
  three tasks in a row will be handed the same first one again. `release` does not exclude the task
  from the next `claim`.
