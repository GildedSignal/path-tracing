# Lane g2-item-use — findings

Scope: make the n1 item-use scenarios PASS — bone meal growth, fishing, wind charge, mace,
chiseled bookshelf. Worktree `D:/path-tracing-wt/g2-item-use` (branch `g2-item-use`).
Verdicts from `bash oracles/nature/judge.sh` after the lane's commit: judged PASS 555 FAIL 57,
rose 8, fell 0 (baseline was PASS 547 FAIL 65).

## What rose (8)

| scenario | mechanic | what was wired |
|---|---|---|
| chiseled_bookshelf_book.txt | bookshelf | `ChiseledBookShelfBlock.useItemOn` → `bookshelf_by_hand` in `SimWorld::use_item_on`: hit slot from the clicked face's centre (`shelf_slot`/`shelf_hit_uv` in `block_hooks.rs`), `slot_N_occupied` written at flag 3, one book spent. The hit location is `Vec3::atCenterOf(pos).relative(face, 0.5)` — Nature.java:753 hands `useItemOn` a `BlockHitResult` at the face's centre. |
| growth_wheat_bonemeal.txt | growth rows | `BoneMealItem.useOn` → `growCrop` → `CropBlock.performBonemeal`: `bone_meal_by_hand` in `use_item_on`. `getBonemealAgeIncrease` is `Mth.nextInt(random, 2, 5)` — **inclusive** (`min + nextInt(max − min + 1)`, Mth@7-20), so `2 + nextInt(4)`, not `nextInt(3)`. Flag 2, one meal spent. |
| growth_bamboo_bonemeal.txt | growth rows | `BambooStalkBlock.performBonemeal`: `bamboo_meal_by_hand`. `1 + nextInt(2)` stalks climb via `growth::bamboo_grow`. **Port fix**: `bamboo_grow`'s leaves gave `none` when the cell below is not bamboo; the bytecode `@44` jumps to the `SMALL` store at `@61` when `below.is(BAMBOO)` is false, so the port now reads `if height < 1 { none } else if !stalk(below) \|\| below.leaves == none { small } else { large }`. Also fixed the loop's `abovePos` — `pos.above(heightAbove)`, not `heightAbove + 1`. |
| growth_berry_bonemeal.txt | growth rows | `SweetBerryBushBlock.performBonemeal`: `min(3, age + 1)` at flag 2, no draw. |
| growth_cocoa_bonemeal.txt | growth rows | `CocoaBlock.performBonemeal`: `age + 1` at flag 2, no draw. |
| chiseled_bookshelf_book-min.txt, growth_berry_bonemeal-min.txt, growth_cocoa_bonemeal-min.txt | | the corpus generator's shrunk twins of the above |

## What is left, and the exact first parting of each

| scenario | first parting | why it is not wired |
|---|---|---|
| fishing_cast_reel.txt | L parts t2: law took 1 LCG step fewer (the rod's throw-sound pitch draw); `fishing_bobber#t2` nature-only | `FishingRodItem.use` needs a `FishingHook` body that ticks as an entity. The lane's constraint forbids touching `walk_entities`/`tick_entity` (an Opus lane is folding the body accessors into one body), and no existing `EntityKind` dispatches to a hook tick. The ports exist (`fishing.rs`: `use_fishing_rod`, `tick`, `reel_wear`; `projectiles.rs`: `fishing_cast`, `fishing_pull_impulse`) but nothing calls them. |
| fishing_hook_cow.txt | L parts t2 (same sound draw); `fishing_bobber#t2` nature-only; cow z at t50 (reel pull) | Same blocker — the hook body and its `retrieve`/`pullEntity` need an entity tick. |
| wind_charge_throw.txt | L parts t2 (the throw-sound pitch draw); `wind_charge#t2` nature-only; player Inventory[0].count nature 7 law 8 | `WindChargeItem.use` needs a `WindCharge` projectile entity that ticks and explodes. Same entity-walk blocker. Ports exist (`explosion.rs`: `wind_charge_spawn_pos`, `wind_charge_free_tick`, `ExplosionProfile::wind_charge`). |
| mace_attack_cow.txt | cow random parts t26: law took 30 LCG steps fewer | The attack itself is wired and matches at t25 (damage 3.586, knockback, mace wear): `attack()` now reads the held mace (`+5.0` damage, `−3.4` speed from `MaceItem.createAttributes`), applies `mace_attack_bonus`, resets the charge on item swap (`Player.tick@266-288`: the ticker climbs first, then a different item type resets it — without this the ticker reads 24 instead of 23 and the damage is 3.793 not 3.586), and applies the hurt's own `dealDefaultKnockback` (0.4 along `sourcePosition − target`) that `apply_living_hurt` was missing. The remaining parting is the cow's **post-hurt AI**: 30 LCG steps at t26 (hurt sound pitch, hurt particles, panic goal) that `apply_living_hurt`'s two cosmetic draws do not cover. This is mob-AI territory, not item-use. |

## Harness and jar facts learned

- **`Mth.nextInt(random, min, max)` is INCLUSIVE**: `min + nextInt(max − min + 1)` (Mth@7-20).
  `RandomSource.nextInt(origin, bound)` is exclusive: `origin + nextInt(bound − origin)`. The crop's
  `getBonemealAgeIncrease` uses the former; the law's `next_int_between` is the latter.
  `next_int_between_inclusive` matches `Mth.nextInt`.
- **`BoneMealItem.growCrop@0-93`**: `isValidBonemealTarget` false → return false, spend nothing.
  Server level + valid target → `isBonemealSuccess` (the sapling's `nextFloat < 0.45` is the only
  row that draws here), then `performBonemeal` if it holds; `stack.shrink(1)` either way (@85-87).
  `useOn`'s `levelEvent(1505, …)` spends no server draw.
- **`Player.tick@228-288`**: `attackStrengthTicker++` FIRST, then the main-hand item type is compared
  against `lastItemInMainHand`; a different type calls `resetAttackStrengthTicker` (@278). The sim
  now tracks `last_main_hand_item` on `SimPlayer` and resets in `tick_player` after the increment.
- **`LivingEntity.dealDefaultKnockback@0-103`**: every landed hurt knocks the target at `0.4` along
  `sourcePosition − target` (non-projectile branch @55-88) or the negated projectile direction
  (@36-50). `apply_living_hurt` did not apply this; `attack()` now does, and updates
  `input.target_velocity` so `causeExtraKnockback` composes on top instead of overwriting.
- **`ChiseledBookShelfBlock.useItemOn@0-126`**: block entity → `#bookshelf_books` → hit slot →
  occupied check → `addBook`. `addBook` plays the insert sound at fixed pitch `1.0F` (no draw);
  `ChiseledBookShelfBlockEntity.updateState@102-118` rewrites every `slot_N_occupied` bit at flag 3.
  `#bookshelf_books` = book, written_book, enchanted_book, writable_book, knowledge_book.
- **`BambooStalkBlock.performBonemeal@0-136`**: `abovePos = pos.above(heightAbove)` (the cell the new
  stalk's base sits on); `growBamboo` writes the stalk at `abovePos.above()` (@225-227). The loop
  increments `heightAbove`, `height`, and the stalk counter together (@125-131).
