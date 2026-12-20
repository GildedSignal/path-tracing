//! The contact surface's witness: the rows `entity_contact` adds beside the cell's own body
//! answers (`climb::Surface` from `models.tsv`, `core::fall_on`, `world::ContactDamage`).
//!
//! **Provenance.** Every expectation is a row of the 26.2 server jar. A bytecode row names the
//! class, the member and the offsets the law's own comments use (`SnowyBlock.updateShape 0-26`);
//! a data row names the file inside the jar (`data/minecraft/tags/block/snow.json`). The surface
//! rows the blocks dossier lists are asserted through the law's existing readers, by block name,
//! so a cell whose generated row moves fails here instead of drifting: `models.tsv` is the jar's
//! own `Block` row, and `BlockId::of` refuses a name the registry does not have.
//!
//! There is no `tests/data` table: the rows this file judges are the cell table's, read by name,
//! and a new file there would move the witness floor without adding a row.

use std::collections::HashMap;

use law::basis::cell::{BlockId, StateId, WorldMut};
use law::climb::Surface;
use law::entity_contact::{
    breadth_first_traversal, farmland_can_survive, farmland_fall_on, farmland_is_near_water,
    farmland_random_tick, farmland_tick, farmland_update_shape, holds_water, is_snowy_setting,
    should_maintain_farmland, snowy_placement, snowy_update_shape, sponge_absorb,
    wet_sponge_dries, wet_sponge_on_place, wet_sponge_pitch, DimensionSurface, TraversalStatus,
    SPONGE_MAX_COUNT, SPONGE_MAX_DEPTH, SPONGE_TRAVERSAL_MAX_COUNT,
};
use law::neighbor::{update_flags, Direction};
use law::player::death::{respawn_anchor_use, BedRule, RespawnAnchorUse};
use law::world_hooks::CellEvent;
use law::{BlockPos, ContactDamage, GroundedContact, Inside};

fn widened(x: f32) -> f64 { x as f64 }

fn block(name: &str) -> StateId {
    BlockId::of(name).default_state()
}

fn state(name: &str, properties: &[(&str, &str)]) -> StateId {
    StateId::of(BlockId::of(name), properties)
}

fn farmland(moisture: i32) -> StateId {
    let value = moisture.to_string();
    state("farmland", &[("moisture", value.as_str())])
}

fn world(cells: &[(BlockPos, StateId)]) -> HashMap<BlockPos, StateId> {
    cells.iter().copied().collect()
}

/// Play the cells a rule returns, the way a caller plays `CellEvent`s.
fn play(world: &mut HashMap<BlockPos, StateId>, events: &[CellEvent]) {
    for event in events {
        match *event {
            CellEvent::SetBlock { pos, state, .. } => {
                world.insert(pos, state);
            }
            CellEvent::DestroyBlock { pos, .. } => {
                world.insert(pos, StateId::AIR);
            }
            other => panic!("a surface row writes a cell, not {other:?}"),
        }
    }
}

// `BlockTags.SNOW` is `data/minecraft/tags/block/snow.json`; the two cells that take a snowy
// property are read through `SnowyBlock.isSnowySetting` (`0-7`), `updateShape` (`0-45`) and
// `getStateForPlacement` (`0-35`).
#[test]
fn snowy_is_the_snow_tag() {
    for name in ["snow", "snow_block", "powder_snow"] {
        assert!(is_snowy_setting(block(name)), "{name} is in #minecraft:snow");
    }
    for name in ["air", "dirt", "grass_block", "stone", "water", "ice", "packed_ice"] {
        assert!(!is_snowy_setting(block(name)), "{name} is not in #minecraft:snow");
    }

    // Only the UP face re-reads the setting; every other face is the parent's answer.
    assert_eq!(snowy_update_shape(Direction::Up, block("snow")), Some(true));
    assert_eq!(snowy_update_shape(Direction::Up, block("powder_snow")), Some(true));
    assert_eq!(snowy_update_shape(Direction::Up, block("air")), Some(false));
    for face in [Direction::Down, Direction::North, Direction::South, Direction::West, Direction::East] {
        assert_eq!(snowy_update_shape(face, block("snow")), None, "{face:?}");
    }

    let dry = state("grass_block", &[("snowy", "false")]);
    let snowy = state("grass_block", &[("snowy", "true")]);
    assert_eq!(snowy_placement(dry, block("snow_block")), snowy);
    assert_eq!(snowy_placement(snowy, block("air")), dry);
}

// `FarmlandBlock.randomTick` (`0-113`): wet sets 7, dry takes one off, and a dry cell at zero
// becomes dirt unless `shouldMaintainFarmland` (`0-16`) holds it. The two moisture writes are
// `setBlock(pos, state, 2)`, the dirt is `turnToDirt`'s `setBlockAndUpdate` (flags 3).
#[test]
fn farmland_moisture_is_the_jar_tick() {
    let pos: BlockPos = [0, 64, 0];
    for moisture in 0..7 {
        assert_eq!(
            farmland_random_tick(pos, farmland(moisture), true, false),
            Some(CellEvent::SetBlock { pos, state: farmland(7), flags: update_flags::CLIENTS }),
            "a wet cell below 7 is set to 7: moisture {moisture}"
        );
    }
    assert_eq!(farmland_random_tick(pos, farmland(7), true, false), None, "7 is already full");
    for moisture in 1..=7 {
        assert_eq!(
            farmland_random_tick(pos, farmland(moisture), false, false),
            Some(CellEvent::SetBlock { pos, state: farmland(moisture - 1), flags: update_flags::CLIENTS }),
            "a dry cell above 0 loses one: moisture {moisture}"
        );
    }
    assert_eq!(farmland_random_tick(pos, farmland(0), false, true), None, "held by #maintains_farmland");
    assert_eq!(
        farmland_random_tick(pos, farmland(0), false, false),
        Some(CellEvent::SetBlock { pos, state: block("dirt"), flags: update_flags::ALL })
    );
}

// `FarmlandBlock.isNearWater` (`0-66`): the closed box `(-4,0,-4)..(4,1,4)` and
// `FluidState.is(FluidTags.WATER)`. A waterlogged cell's fluid state is a water source, so it
// counts; lava does not.
#[test]
fn farmland_near_water_is_the_nine_by_three_by_nine_box() {
    let pos: BlockPos = [0, 64, 0];
    let dry = world(&[(pos, farmland(0))]);
    assert!(!farmland_is_near_water(&dry, pos));

    for (dx, dy, dz) in [(4, 0, 4), (-4, 0, -4), (0, 1, 0), (4, 1, -4)] {
        let mut cells = dry.clone();
        cells.insert([dx, 64 + dy, dz], block("water"));
        assert!(farmland_is_near_water(&cells, pos), "water at {dx} {dy} {dz}");
    }
    for (dx, dy, dz) in [(5, 0, 0), (0, 0, -5), (0, 2, 0), (0, -1, 0)] {
        let mut cells = dry.clone();
        cells.insert([dx, 64 + dy, dz], block("water"));
        assert!(!farmland_is_near_water(&cells, pos), "water at {dx} {dy} {dz} is outside");
    }
    let mut lava = dry.clone();
    lava.insert([1, 64, 0], block("lava"));
    assert!(!farmland_is_near_water(&lava, pos), "lava is not #minecraft:water");

    let mut logged = dry.clone();
    logged.insert([-4, 64, 4], state("oak_slab", &[("waterlogged", "true")]));
    assert!(farmland_is_near_water(&logged, pos), "a waterlogged cell holds water");
    assert!(holds_water(state("oak_slab", &[("waterlogged", "true")])));
    assert!(!holds_water(state("oak_slab", &[("waterlogged", "false")])));
}

// `FarmlandBlock.canSurvive` (`0-33`), `updateShape` (`0-45`) and `tick` (`0-16`): a cell whose
// support is solid but unheld schedules its own tick one later, and a cell that cannot survive
// becomes dirt.
#[test]
fn farmland_keeps_its_support_or_becomes_dirt() {
    let pos: BlockPos = [0, 64, 0];
    let farm = BlockId::of("farmland");
    assert!(farmland_can_survive(false, false), "no solid above: it stands");
    assert!(!farmland_can_survive(true, false), "a solid above with nothing to hold it");
    assert!(farmland_can_survive(true, true), "a solid above holding it");

    assert_eq!(
        farmland_update_shape(pos, Direction::Up, false, farm),
        Some(CellEvent::ScheduleTick { pos, block_id: farm, delay: 1 })
    );
    assert_eq!(farmland_update_shape(pos, Direction::Up, true, farm), None);
    assert_eq!(farmland_update_shape(pos, Direction::Down, false, farm), None);

    assert_eq!(farmland_tick(pos, true), None);
    assert_eq!(farmland_tick(pos, false), Some(CellEvent::SetBlock { pos, state: block("dirt"), flags: update_flags::ALL }));
}

// `FarmlandBlock.fallOn` (`0-111`): the draw is `level.getRandom().nextFloat()`, widened to a
// double in the comparison; then a living body; then a player or `MOB_GRIEFING`; then
// `width² · height > 0.512f`. A 0.6 x 1.8 player is 0.648; a 0.5 x 2.0 mob is 0.5.
#[test]
fn farmland_tramples_behind_one_draw() {
    let pos: BlockPos = [0, 64, 0];
    let dirt = CellEvent::SetBlock { pos, state: block("dirt"), flags: update_flags::ALL };
    let trample = |roll: f32, distance: f64, living: bool, player: bool, griefing: bool, width: f32, height: f32| {
        farmland_fall_on(pos, || roll, distance, living, player, griefing, width, height)
    };

    assert_eq!(trample(0.0, 1.0, true, true, false, 0.6, 1.8), Some(dirt));
    assert_eq!(trample(0.5, 1.0, true, true, false, 0.6, 1.8), None, "0.5 is not < 1.0 - 0.5");
    assert_eq!(trample(0.4999999, 1.0, true, true, false, 0.6, 1.8), Some(dirt));
    assert_eq!(trample(0.0, 0.5, true, true, false, 0.6, 1.8), None, "half a block is no fall");
    assert_eq!(trample(0.0, 1.0, false, true, true, 0.6, 1.8), None, "not a living body");
    assert_eq!(trample(0.0, 1.0, true, false, false, 0.6, 1.8), None, "a mob with griefing off");
    assert_eq!(trample(0.0, 1.0, true, false, true, 0.6, 1.8), Some(dirt), "a griefing mob");
    assert_eq!(trample(0.0, 1.0, true, true, false, 0.5, 2.0), None, "0.5 x 2.0 is 0.5 <= 0.512");
    assert_eq!(trample(0.0, 1.0, true, true, false, 0.7, 1.9), Some(dirt), "0.931 > 0.512");

    // The draw is read before the body is asked about: the jar's condition evaluates `nextFloat()`
    // first, so even a landing that will not trample takes the draw.
    let mut draws = 0;
    let _ = farmland_fall_on(pos, || { draws += 1; 0.0 }, 1.0, false, false, false, 0.6, 1.8);
    assert_eq!(draws, 1);
}

// `FarmlandBlock.shouldMaintainFarmland` (`0-16`) and `BlockTags.MAINTAINS_FARMLAND`
// (`data/minecraft/tags/block/maintains_farmland.json`, whose last entry is
// `#minecraft:fence_gates`).
#[test]
fn the_maintains_farmland_tag_is_the_jar_list() {
    for name in ["wheat", "carrots", "potatoes", "beetroots", "melon_stem", "pumpkin_stem", "torchflower_crop", "pitcher_crop"] {
        assert!(should_maintain_farmland(state(name, &[("age", "0")])), "{name}");
    }
    for name in ["oak_fence_gate", "bamboo_fence_gate", "crimson_fence_gate"] {
        assert!(should_maintain_farmland(state(name, &[("open", "false")])), "{name}");
    }
    for name in ["air", "stone", "grass_block", "oak_planks", "oak_fence"] {
        assert!(!should_maintain_farmland(block(name)), "{name} does not hold farmland");
    }
}

// `BlockPos.breadthFirstTraversal` (`0-175`): the count is raised per accepted node, the walk
// returns when it reaches `max_count`, and a node at `max_depth` is accepted but not expanded.
#[test]
fn the_traversal_counts_accepts_and_stops_at_its_bounds() {
    let origin: BlockPos = [0, 0, 0];
    let all = |_: BlockPos| TraversalStatus::Accept;
    assert_eq!(breadth_first_traversal(origin, 0, 10, all), 1, "depth 0 keeps no children");
    assert_eq!(breadth_first_traversal(origin, 1, 10, all), 7, "the origin and its six neighbours");
    assert_eq!(breadth_first_traversal(origin, 6, 3, all), 3, "the count stops the walk");
    assert_eq!(breadth_first_traversal(origin, 6, 0, |_| TraversalStatus::Skip), 0, "skips are not counted");
    assert_eq!(
        breadth_first_traversal(origin, 6, 10, |at| if at == [0, -1, 0] { TraversalStatus::Stop } else { TraversalStatus::Accept }),
        1,
        "a STOP on the first child ends the walk before it is accepted"
    );
}

// `SpongeBlock.removeWaterBreadthFirstSearch` (`0-29`) and `MAX_DEPTH`/`MAX_COUNT`: six cells,
// only the water; the sixty-fifth accepted node ends the walk, so at most 64 cells are taken.
#[test]
fn a_sponge_takes_six_deep_and_sixty_four_cells() {
    let pos: BlockPos = [0, 64, 0];

    // Six cells east are taken; the seventh is behind a node at the depth bound and is not reached.
    let mut line = world(&[(pos, block("sponge"))]);
    for dx in 1..=7 {
        line.insert([dx, 64, 0], block("water"));
    }
    let edits = sponge_absorb(&line, pos).expect("six cells of water");
    let mut taken = Vec::new();
    for event in &edits {
        if let CellEvent::SetBlock { pos, state, .. } = *event {
            if state == StateId::AIR {
                taken.push(pos);
            }
        }
    }
    assert_eq!(taken, (1..=6).map(|dx| [dx, 64, 0]).collect::<Vec<_>>());

    // A 5 x 5 x 5 pool has 124 cells: the walk accepts the origin and 64 more, then stops.
    let mut pool = world(&[(pos, block("sponge"))]);
    for dx in -2..=2 {
        for dy in -2..=2 {
            for dz in -2..=2 {
                if (dx, dy, dz) != (0, 0, 0) {
                    pool.insert([dx, 64 + dy, dz], block("water"));
                }
            }
        }
    }
    let edits = sponge_absorb(&pool, pos).expect("a pool");
    let taken = edits.iter().filter(|e| matches!(e, CellEvent::SetBlock { state, .. } if *state == StateId::AIR)).count();
    assert_eq!(taken, SPONGE_MAX_COUNT as usize);
    assert_eq!(SPONGE_MAX_DEPTH, 6);
    assert_eq!(SPONGE_TRAVERSAL_MAX_COUNT, SPONGE_MAX_COUNT + 1);
}

// The status rows: `BucketPickup.pickupBlock` (`LiquidBlock @0-40`: a source gives a bucket, air
// flags 11) and the flowing branch (`lambda$removeWaterBreadthFirstSearch$1 @92-104`: air flags
// 3), the waterlogged dry (`SimpleWaterloggedBlock.pickupBlock`, the same pickup path), and the
// sponge's own write after them (`tryAbsorbWater @9-33`: flags 2).
#[test]
fn a_sponge_takes_a_source_as_a_bucket_and_a_waterlogged_cell_as_a_dry_one() {
    let pos: BlockPos = [0, 64, 0];
    let sponge = block("sponge");
    let dry = world(&[(pos, sponge)]);
    assert_eq!(sponge_absorb(&dry, pos), None, "nothing to take: no write, no sound");

    let mut source = dry.clone();
    source.insert([0, 63, 0], block("water"));
    assert_eq!(
        sponge_absorb(&source, pos),
        Some(vec![
            CellEvent::SetBlock { pos: [0, 63, 0], state: StateId::AIR, flags: update_flags::ALL_IMMEDIATE },
            CellEvent::SetBlock { pos, state: block("wet_sponge"), flags: update_flags::CLIENTS },
        ])
    );

    let mut flowing = dry.clone();
    flowing.insert([0, 63, 0], state("water", &[("level", "1")]));
    assert_eq!(
        sponge_absorb(&flowing, pos),
        Some(vec![
            CellEvent::SetBlock { pos: [0, 63, 0], state: StateId::AIR, flags: update_flags::ALL },
            CellEvent::SetBlock { pos, state: block("wet_sponge"), flags: update_flags::CLIENTS },
        ])
    );

    let mut logged = dry.clone();
    logged.insert([1, 64, 0], state("oak_slab", &[("waterlogged", "true")]));
    assert_eq!(
        sponge_absorb(&logged, pos),
        Some(vec![
            CellEvent::SetBlock { pos: [1, 64, 0], state: state("oak_slab", &[("waterlogged", "false")]), flags: update_flags::ALL },
            CellEvent::SetBlock { pos, state: block("wet_sponge"), flags: update_flags::CLIENTS },
        ])
    );

    // The edits are the cells the caller plays: after them the pool is air and the sponge wet.
    let mut played = pool_world(&pos, 1);
    let edits = sponge_absorb(&played, pos).expect("a source below");
    play(&mut played, &edits);
    assert_eq!(played.cell([0, 63, 0]), StateId::AIR);
    assert_eq!(played.cell(pos), block("wet_sponge"));
}

fn pool_world(pos: &BlockPos, radius: i32) -> HashMap<BlockPos, StateId> {
    let mut cells = world(&[(*pos, block("sponge"))]);
    for dx in -radius..=radius {
        for dy in -radius..=radius {
            for dz in -radius..=radius {
                if (dx, dy, dz) != (0, 0, 0) {
                    cells.insert([pos[0] + dx, pos[1] + dy, pos[2] + dz], block("water"));
                }
            }
        }
    }
    cells
}

// `WetSpongeBlock.onPlace` (`0-72`): `gameplay/water_evaporates` holds, the sponge returns at
// flags 3, and the sound's pitch is `(1.0f + nextFloat() * 0.2f) * 0.7f`. `levelEvent(2009)` is
// the client's column and is not a cell write.
#[test]
fn a_wet_sponge_dries_where_water_evaporates() {
    let pos: BlockPos = [0, 64, 0];
    assert!(!wet_sponge_dries(false));
    assert!(wet_sponge_dries(true));
    assert_eq!(wet_sponge_on_place(pos, false, || panic!("the draw is behind the gate")), None);

    let (event, pitch) = wet_sponge_on_place(pos, true, || 1.0).expect("the nether dries it");
    assert_eq!(event, CellEvent::SetBlock { pos, state: block("sponge"), flags: update_flags::ALL });
    assert_eq!(pitch.to_bits(), 0x3f57_0a3e, "`(1.0f + 1.0f * 0.2f) * 0.7f`");
    assert_eq!(wet_sponge_pitch(0.0).to_bits(), 0x3f33_3333, "0.7f");
    assert_eq!(wet_sponge_pitch(0.5).to_bits(), 0x3f45_1eb8, "0.77f");
}

// `data/minecraft/dimension_type/{overworld,the_nether,the_end}.json`'s `attributes`, and the
// registry defaults a dimension that omits one keeps (`EnvironmentAttributes.<clinit>`:
// `WATER_EVAPORATES @858-870`, `BED_RULE @873-891`, `RESPAWN_ANCHOR_WORKS @894-913`), with each
// file's own `ambient_light` (`0.0`, `0.1`, `0.25`), which `DimensionType.ambientLight()` answers.
#[test]
fn a_dimension_carries_the_four_attributes() {
    assert_eq!(
        DimensionSurface::OVERWORLD,
        DimensionSurface { bed_rule: BedRule::CAN_SLEEP_WHEN_DARK, respawn_anchor_works: false, water_evaporates: false, ambient_light: 0.0 }
    );
    assert_eq!(
        DimensionSurface::NETHER,
        DimensionSurface { bed_rule: BedRule::EXPLODES, respawn_anchor_works: true, water_evaporates: true, ambient_light: 0.1 }
    );
    assert_eq!(
        DimensionSurface::END,
        DimensionSurface { bed_rule: BedRule::EXPLODES, respawn_anchor_works: false, water_evaporates: false, ambient_light: 0.25 }
    );

    // The rules a row decides, as the jar's own enum: `BedRule$Rule.test @0-54` answers ALWAYS true,
    // WHEN_DARK the level's dark, NEVER false.
    assert!(BedRule::CAN_SLEEP_WHEN_DARK.can_set_spawn.test(false));
    assert!(!BedRule::CAN_SLEEP_WHEN_DARK.can_sleep.test(false));
    assert!(BedRule::CAN_SLEEP_WHEN_DARK.can_sleep.test(true));
    assert!(!BedRule::EXPLODES.can_sleep.test(true));
    assert!(BedRule::EXPLODES.explodes && !BedRule::CAN_SLEEP_WHEN_DARK.explodes);

    // The row's consumers: `RespawnAnchorBlock.canSetSpawn @1-17` is the anchor's licence
    // (`respawn_anchor_use` with a charge), and `BedBlock.useWithoutItem @154-174` reads
    // `explodes` before it asks the level to explode.
    let anchor = |dimension: DimensionSurface| respawn_anchor_use(1, dimension.respawn_anchor_works);
    assert_eq!(anchor(DimensionSurface::OVERWORLD), RespawnAnchorUse::Explode { radius: 5.0, fire: true });
    assert_eq!(anchor(DimensionSurface::END), RespawnAnchorUse::Explode { radius: 5.0, fire: true });
    assert_eq!(anchor(DimensionSurface::NETHER), RespawnAnchorUse::SetSpawn);
}

// The entity-interaction surface rows the blocks dossier names, asserted through the law's own
// readers, one block at a time: the cell table's `inside`/`grounded`/`fall_on_multiplier` columns
// (`models.tsv`, generated from the jar's `Block`), the held multipliers `climb::Surface.keep_of`,
// and the contact-damage rows (`data/minecraft/damage_type/*.json` via `world.rs`).
#[test]
fn the_entity_interaction_surface_rows_are_the_cell_table() {
    let row = |cell: StateId| cell.model_block();

    // `SweetBerryBushBlock.entityInside @30-178`: `makeStuckInBlock(0.8, 0.75, 0.8)`, and a hurt at
    // `AGE > 0` only, with the body's known movement past 0.003.
    let ripe = state("sweet_berry_bush", &[("age", "1")]);
    let empty = state("sweet_berry_bush", &[("age", "0")]);
    assert_eq!(row(ripe).inside, Inside::BerryBush { hurt: true });
    assert_eq!(row(empty).inside, Inside::BerryBush { hurt: false });
    assert_eq!(Surface::keep_of(row(ripe), false), Some(law::Vec3::new(widened(0.8), 0.75, widened(0.8))));
    assert_eq!(ContactDamage::SweetBerryBush.row().amount, 1.0);
    assert!(ContactDamage::SweetBerryBush.row().exhaustion > 0.0);
    assert!(!ContactDamage::SweetBerryBush.row().fire);

    // `WebBlock.entityInside @0-67`: 0.25, 0.05, 0.25, widened by WEAVING to 0.5, 0.25, 0.5.
    assert_eq!(row(block("cobweb")).inside, Inside::Cobweb);
    assert_eq!(Surface::keep_of(row(block("cobweb")), false), Some(law::Vec3::new(widened(0.25), widened(0.05), widened(0.25))));
    assert_eq!(Surface::keep_of(row(block("cobweb")), true), Some(law::Vec3::new(0.5, widened(0.25), 0.5)));

    // `PowderSnowBlock.entityInside @0-...`: 0.9, 1.5, 0.9, and a landing that costs nothing
    // (`fallOn @0-` passes 0.0f as the multiplier).
    assert_eq!(row(block("powder_snow")).inside, Inside::PowderSnow);
    assert_eq!(Surface::keep_of(row(block("powder_snow")), false), Some(law::Vec3::new(widened(0.9), 1.5, widened(0.9))));
    assert_eq!(law::core::fall_on(row(block("powder_snow")), 10.0), (10.0, 0.0));

    // `HoneyBlock.fallOn @0-73` (`causeFallDamage(fallDistance, 0.2f, fall())`) and
    // `HayBlock.fallOn @0-7`: the 0.2 column of the cell table.
    assert_eq!(row(block("honey_block")).fall_on_multiplier.to_bits(), 0.2f32.to_bits());
    assert_eq!(law::core::fall_on(row(block("honey_block")), 10.0), (10.0, 0.2));
    assert_eq!(law::core::fall_on(row(block("hay_block")), 10.0), (10.0, 0.2));

    // `SlimeBlock.fallOn @0-24` and `stepOn @0-68`: the bounce row, free on the way down.
    assert!(row(block("slime_block")).slime);
    assert_eq!(law::core::fall_on(row(block("slime_block")), 10.0), (10.0, 0.0));
    assert_eq!(row(block("slime_block")).bounce, 1.0);

    // `BedBlock.fallOn`: the distance halves (`BED_FALL_DISTANCE_MULTIPLIER`), and the bed's block
    // flag is the one column that says so.
    assert!(row(block("red_bed")).bed);
    assert_eq!(law::core::fall_on(row(block("red_bed")), 10.0), (5.0, 1.0));

    // `PointedDripstoneBlock.fallOn`: a tip pointing up doubles and adds 2.5.
    let tip = state("pointed_dripstone", &[("thickness", "tip"), ("vertical_direction", "up")]);
    assert_eq!(row(tip).fall_on_multiplier, 2.0);
    assert_eq!(law::core::fall_on(row(tip), 10.0), (12.5, 2.0));

    // `CactusBlock.entityInside @0-`: one, not fire; `CampfireBlock.entityInside @27-51`: one, two
    // for the soul fire.
    assert_eq!(row(block("cactus")).inside, Inside::Cactus);
    assert_eq!(ContactDamage::Cactus.row().amount, 1.0);
    assert_eq!(row(state("campfire", &[("lit", "true")])).inside, Inside::Campfire { soul: false });
    assert_eq!(row(state("campfire", &[("lit", "false")])).inside, Inside::None);
    assert_eq!(row(state("soul_campfire", &[("lit", "true")])).inside, Inside::Campfire { soul: true });
    assert_eq!(ContactDamage::Campfire { soul: false }.row().amount, 1.0);
    assert_eq!(ContactDamage::Campfire { soul: true }.row().amount, 2.0);

    // `MagmaBlock.stepOn @0-35`: `!isSteppingCarefully` asks the hot floor for one.
    assert_eq!(row(block("magma_block")).grounded_contact, GroundedContact::DamageUnlessCareful(ContactDamage::HotFloor));
    assert_eq!(ContactDamage::HotFloor.row().amount, 1.0);
    assert!(ContactDamage::HotFloor.row().fire);

    // `Blocks.<clinit>` `SOUL_SAND`'s `speedFactor(0.4f)`, and a bubble column's inside row.
    assert_eq!(row(block("soul_sand")).speed_factor.to_bits(), 0.4f32.to_bits());
    assert_eq!(row(state("bubble_column", &[("drag", "true")])).inside, Inside::BubbleColumn { drag: true });
    assert_eq!(row(state("bubble_column", &[("drag", "false")])).inside, Inside::BubbleColumn { drag: false });
}
