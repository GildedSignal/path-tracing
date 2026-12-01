port-13: tasks closed 0 of claimed 2 (both returned: b2's mob draws are port-4's, b1's item collision port-2's); the queue's open work is builds other lanes hold, so this lane took frontier family 0 (`queue/family-0`) and judged the falling block's own state: family `fall` (4 scenarios), `Time`, `fall_distance`, the carried block and its properties, the hurt row and the drop flags now judged on every falling body; PASS 286 -> 290; ratchet ok (nothing fell); law +32 -11 lines; unjudged `fall_distance` 46,843 -> 4,283 and `Time` off the list; returned: 7b7e4935d663 (a zombie's ten draws a tick are the mob tick, b2, port-4), 797a9f844680 (the item body's lateral collision is b1, port-2).

## This session in the order it happened

1. **The gate on the merge** (`git merge port/judge`, fast-forward): `judge.sh` exits 0, 286 PASS,
   91 FAIL, 22 REFUSED, 1 INERT, nothing fell; `cargo test --release` green (the law's 390).
2. **The queue handed out builds other lanes hold.** `claim` gave `7b7e4935d663` (a zombie's ten
   draws a tick) - the mob tick, `b2`, port-4's - then `797a9f844680` (the item's lateral collision)
   - `b1`, port-2's - and claimed the first again after each release, because a released task grows
   by its `returned:` line and `claim` takes the largest file first. Both went back with their line.
   What is left open is stale: `ed3ea9dce447` (`up_under_sand`) and `45b2fef8a25f` (`item_on_ice`)
   pass in this lane's baseline, `afb57cf0a70e`'s header is a `returned:` line, and
   `108e8e4f5b0e`, `fccdfc37764b` and `4f509090bd83` name scenarios (`skeleton_in_daylight`,
   `tnt_primed-min`) the corpus no longer holds.
3. **Frontier family 0 claimed** (`queue/family-0`): judge what is called ported. The falling
   block's flight is judged down to its cells; its own state was not judged at all, though
   `FallingEntity` already carries every field the game serializes. Family `fall/`:
   `gravel_short_drop`, `anvil_long_drop`, `sand_through_water`, `two_bodies`.
4. **`state_of` reports it**, and the state named three law defects, each its own parting: every
   kind's `FallHurtMax` was 0 (the field's default is 40 for every falling block; `setHurtsEntities`
   names the same 40); a brushable's body had `DropItem 0` where the jar's `disableDrop` writes
   `CancelDrop 1` and leaves `DropItem` 1; and `gravel_column` parts on `fall_distance` at tick 36 -
   `Entity.move` resets a fall in flight *before* it moves, when the body carries a distance **and**
   moves at least a block (`lengthSqr >= 1`), looking `min(|v|, 8)` ahead for a water cell (or a
   `fall_damage_resetting` block that has a shape for the ray). That is why a gravel through a
   twenty-cell water column keeps its distance for twenty ticks and then starts again from 1.0138.
5. **A body the level removed has no state.** The judge printed the law's state for a discarded
   body for as long as it stayed in `falling_blocks`, so `Time` and `BlockState.Name` parted one
   tick past the game's last row. `state_of` now skips any held body whose `removed` is set.
6. **The gate**: 290 PASS (rose 4, fell 0), `--accept` records it; the law's tests green. On the
   final tree the corpus's unjudged `fall_distance` fell from 46,843 lines to 4,283 and `Time` left
   the list: what remains is the living body's and the item's, which their lanes own.

## What is still unjudged on this body, and why it stays

`Air`, `Fire`, `Invulnerable` and `PortalCooldown` are the four paths a falling block still prints
unjudged: a falling body never runs `Entity.baseTick` (its `Air` is 300 at every tick of every
scenario here, even through twenty cells of water), so reporting them would be four declared
constants nothing derives - against the principles, and unjudged is the honest count.

## Two probes this lane removed, and what they taught (the next lane's step)

Both were written to pin the reset at its non-water rows, both judged, both removed when the
mechanism could not be verified:

- **A web holds a falling body and ends its fall.** `cobweb_in_the_path` (a gravel dropped twenty
  cells past a cobweb) parts without the port: nature stops the body dead in the web (`vy 0`) and
  multiplies the move by 0.05, `applyEffectsFromBlocks` -> `makeStuckInBlock`'s
  `(0.25, 0.05, 0.25)` - the same `stuck_multiplier` row `climb::Surface::keep` holds for a player.
  The port is small (a `stuck` field on `FallingEntity`, cut the next move by it, spend it, and a
  `FallDistance` reset); what could not be pinned in the time here is the *tick* the hook fires on:
  the jar's `applyEffectsFromBlocks` runs after `move`, and the honest version needs the argument
  list its `checkInsideBlocks` takes (the box at the tick's start or at the end) read off the jar,
  not guessed. A law that hooks one tick early passes the motion and parts the distance, which is
  exactly what the probe showed.
- **Powder snow is in the same row and has no shape**, so it never stops the look ahead; the probe
  (`powder_snow_in_the_path`) then parts on an *item*: the gravel refuses the landing on the snow
  and the drop's `x` differs by 3e-3, which is the item body's own place in the world (`b1`), not
  this family's.

## The register the next lane inherits

- `state_of`'s skip on `removed` is a rule for every held kind, not just the falling block: it is
  the place the item body (`Age`, `PickupDelay`), the living body (`fall_distance`, `Health`,
  `Fire`) and the boat (`fall_distance`) report from when their lanes port them.
- `falling::resets_fall_ahead` is the reset's only writer; a body that gains a base tick (a portal,
  fire, a bubble column) makes `Air` and `Fire` derivable there.
- The queue's `claim` order makes a returned task bigger than its siblings; a lane that returns
  three tasks in a row is handed the same first one again. `release` does not exclude it.
