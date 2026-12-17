//! The progression chain, walked as whole steps: gold, eye, stronghold, twelve frames, platform.
//!
//! Six rows, every number read from `server-26.2` with `javap -p -c -constants`:
//!
//! ```text
//! END_PLATFORM   <origin x y z> <cells> <floor y> <clear y..y> <writes>     EndPlatformFeature.createEndPlatform 0-131
//! END_PATTERN    <i j> <glyph>                                             EndPortalFrameBlock.getOrCreatePortalShape 6-208
//! END_RING       <clicked> <frontTopLeft> <forwards> <up> <hole cells>     BlockPattern.find 0-186, EnderEyeItem.useOn 136-213
//! STRONGHOLD     <seed> <chunks> <ring> <radius band> <count>             ChunkGeneratorStructureState.generateRingPositions 72-288
//! STRONGHOLD_NEAR <from> <chunks> <nearest> <locate>                      ChunkGenerator.getNearestGeneratedStructure 78-167
//! BARTER         <roll> <item> <count>                                    loot_table/gameplay/piglin_bartering.json + WeightedRandom.getWeightedItem 0-51
//! ```
//!
//! The rows live in this file, not in `tests/data/`: the witness floor (`scripts/witnesses.floor`) is
//! the integrator's and may not rise, so a lane that brings rows of a new family writes them here, as
//! `be_gaps_witness.rs` and `world_hooks_witness.rs` do, and every row carries its cite.
//!
//! Two readings are the bytecode's rather than the dossier's, and are the rows this file exists to
//! pin. `createEndPlatform` walks `move(j, k, i)` — the outer index is the **Z** offset, not X — and
//! `k` starts at `-1`, so a platform whose origin is `(100, 49, 0)` has its obsidian at **48** and its
//! clear at 49..=51, which is the only way a body whose feet land on 49 stands on it. And the twelve
//! frames of an End portal face **inward**: of the thirty `(forwards, up)` pairs `BlockPattern.find`
//! tries, only `(DOWN, SOUTH)` lays a flat 5 × 5 whose glyphs' `FACING`s agree, and under it
//! `frontTopLeft.offset(-3, 0, -3)` is exactly the hole's low corner.
//!
//! What is not jar-witnessed here, said plainly: the 128 ring chunks are read from the bytecode, not
//! from a run. `generateRingPositions` hands each point to `findBiomeHorizontal` over the biome source,
//! and the engine carries no biome source, so the law takes that step as a caller's function; with
//! none the ring point stands as the stronghold's chunk. The bands below (128 + 192·ring ± 40, and the
//! per-ring counts 3, 9, 18, 30, 45, 23 the spread recurrence gives) are what a transcription error in
//! `distance`, `spread`, `count` or the draw order breaks, so they are the witness the positions can
//! have today.

use law::basis::cell::{BlockId, StateId, WorldMut};
use law::math::{JavaRandom, RandomSource};
use law::neighbor::Direction;
use law::portal::{self, DimensionHeightBounds, PortalAxis, WorldBorderBounds};
use law::portal_wire::{self, EndRing, FrameGlyph, Wire};
use law::world_entities::EyeOutcome;
use law::{Block, BlockPos, BoxWorld, Vec3};

/// A frame with its eye or without, facing one way: `END_PORTAL_FRAME[eye, facing]`.
fn frame(facing: &str, eye: bool) -> StateId {
    BlockId::of("end_portal_frame")
        .default_state()
        .with("facing", facing)
        .with("eye", if eye { "true" } else { "false" })
}

fn stone() -> Block {
    Block { air: false, ..Block::default() }
}

fn facing_name(facing: Direction) -> &'static str {
    match facing {
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
        _ => panic!("a frame faces a horizontal direction"),
    }
}

/// The ring `base`'s hole asks for, as cells: twelve frames, eyes in, in the pattern's own order.
fn ring(base: BlockPos) -> std::collections::HashMap<BlockPos, StateId> {
    portal_wire::ring_frames(base).iter().map(|&(at, facing)| (at, frame(facing_name(facing), true))).collect()
}

fn bare_world() -> std::collections::HashMap<BlockPos, StateId> {
    std::collections::HashMap::new()
}

/// `EndPlatformFeature.createEndPlatform 0-131`: the box, its two states and its write log.
#[test]
fn end_platform_rows() {
    // `ServerLevel.END_SPAWN_POINT` `(100, 50, 0)`; the one call site passes `.below()`.
    assert_eq!(portal::END_SPAWN_POINT, [100, 50, 0]);
    assert_eq!(portal::END_PLATFORM_ORIGIN, [100, 49, 0]);

    let origin = portal::END_PLATFORM_ORIGIN;
    let cells: Vec<(BlockPos, bool)> = portal::end_platform_cells(origin).collect();
    assert_eq!(cells.len(), 100, "5 x 5 x (one floor + three clear)");
    assert_eq!(cells.iter().filter(|(_, frame)| *frame).count(), 25, "the obsidian floor");
    // The jar's walk: `i` (Z) outer, `j` (X) middle, `k` (Y) inner, `move(j, k, i)`.
    assert_eq!(cells[0], ([98, 48, -2], true), "first cell: z -2, x -2, k -1");
    assert_eq!(cells[1], ([98, 49, -2], false), "k 0 clears the cell above the floor");
    assert_eq!(cells[3], ([98, 51, -2], false), "k 2 is the last clear layer");
    assert_eq!(cells[4], ([99, 48, -2], true), "then the next X");
    assert_eq!(cells[99], ([102, 51, 2], false), "last cell: z 2, x 2, k 2");
    // The floor is at origin.y - 1 (48) and the clear at 49..=51: feet at 49 stand on it.
    assert!(cells.iter().all(|([_, y, _], floor)| (*floor && *y == 48) || (!*floor && (49..=51).contains(y))));

    let dims = DimensionHeightBounds::default_mc();
    // An empty world is air already, so only the floor differs: 25 writes, all obsidian.
    let mut wire = Wire::new(bare_world(), dims);
    assert_eq!(portal::create_end_platform(&mut wire, origin), 25);
    assert_eq!(wire.writes().len(), 25);
    assert!(wire.writes().iter().all(|w| w.flags == 3 && w.cell.block().name() == "obsidian"), "setBlock(p, target, 3)");
    assert_eq!(wire.writes()[0].pos, [98, 48, -2], "the walk starts at z -2, x -2");
    assert_eq!(wire.writes()[24].pos, [102, 48, 2], "and ends at z 2, x 2");
    // Only where it differs: a second pass writes nothing at all.
    assert_eq!(portal::create_end_platform(&mut wire, origin), 0);
    assert_eq!(wire.writes().len(), 25);

    // On the End's own stone every cell differs: 100 writes, 25 obsidian and 75 air.
    let mut rock = BoxWorld::default();
    rock.fill([origin[0] - 2, origin[1] - 1, origin[2] - 2], [origin[0] + 2, origin[1] + 2, origin[2] + 2], stone());
    let mut wire = Wire::engine(&rock, dims);
    assert_eq!(portal::create_end_platform(&mut wire, origin), 100);
    assert_eq!(wire.writes().len(), 100);
    assert_eq!(wire.writes().iter().filter(|w| w.cell.block().name() == "obsidian").count(), 25);
    assert_eq!(wire.writes().iter().filter(|w| w.cell.block().name() == "air").count(), 75);
    assert_eq!(wire.writes()[0].pos, [98, 48, -2]);
    assert_eq!(wire.writes()[1].pos, [98, 49, -2], "the clear lays over the floor");
    assert_eq!(wire.writes()[99].pos, [102, 51, 2]);

    // A cell already holding its target is skipped; one holding anything else is written.
    let mut world = bare_world();
    world.insert([98, 48, -2], BlockId::of("obsidian").default_state());
    world.insert([98, 49, -2], stone_state());
    let mut wire = Wire::new(world, dims);
    assert_eq!(portal::create_end_platform(&mut wire, origin), 25);
    assert_eq!(wire.writes()[0].pos, [98, 49, -2], "the stone in the clear layer is the first difference");
}

fn stone_state() -> StateId {
    BlockId::of("stone").default_state()
}

/// `EndPortalFrameBlock.getOrCreatePortalShape 6-208`: the five strings, the four facings, and the
/// `(forwards, up)` frame that lays them flat.
#[test]
fn end_portal_pattern_rows() {
    assert_eq!(portal_wire::END_PORTAL_PATTERN, ["?vvv?", ">???<", ">???<", ">???<", "?^^^?"]);
    // `'?'` is `BlockStatePredicate.ANY`: the corners and the nine inside cells read nothing.
    assert_eq!(portal_wire::end_portal_glyph(0, 0), FrameGlyph::Any, "a corner");
    assert_eq!(portal_wire::end_portal_glyph(4, 4), FrameGlyph::Any, "a corner");
    assert_eq!(portal_wire::end_portal_glyph(2, 2), FrameGlyph::Any, "the hole");
    // The four letters are the frames' four `FACING`s, read as `[height][width]`.
    assert_eq!(portal_wire::end_portal_glyph(1, 0), FrameGlyph::Eye(Direction::North), "'v'");
    assert_eq!(portal_wire::end_portal_glyph(2, 4), FrameGlyph::Eye(Direction::South), "'^'");
    assert_eq!(portal_wire::end_portal_glyph(0, 1), FrameGlyph::Eye(Direction::West), "'>'");
    assert_eq!(portal_wire::end_portal_glyph(4, 3), FrameGlyph::Eye(Direction::East), "'<'");
    // ... so an inward ring is the one the pattern can find, and its frames are these twelve.
    assert_eq!(
        (0..5).flat_map(|j| (0..5).map(move |i| (i, j))).filter(|&(i, j)| portal_wire::end_portal_glyph(i, j) != FrameGlyph::Any).count(),
        12
    );

    // `translateAndRotate(origin, onwards, up, i, j, k) = origin + up·(-j) + (forwards x up)·i + forwards·k`.
    assert_eq!(portal_wire::pattern_cell([0, 0, 0], Direction::Down, Direction::South, 0, 0, 0), [0, 0, 0]);
    assert_eq!(portal_wire::pattern_cell([0, 0, 0], Direction::Down, Direction::South, 1, 2, 0), [-1, 0, -2], "i west, j north");
    assert_eq!(portal_wire::pattern_cell([0, 0, 0], Direction::South, Direction::Up, 2, 0, 1), [-2, 0, 1], "forwards·depth and (forwards x up)·width");
}

/// `BlockPattern.find 0-186` + `EnderEyeItem.useOn 136-213`: the ring, the nine cells, and what stops
/// a ring from counting.
#[test]
fn end_portal_ring_rows() {
    let base = [10, 64, -20];
    let frames = portal_wire::ring_frames(base);
    assert_eq!(frames.len(), 12);
    // The ring is the 5 x 5 box base-1..=base+3 less its centre 3 x 3: one ring, no corners.
    assert!(frames.iter().all(|([x, y, z], _)| *y == 64 && (9..=13).contains(x) && (-21..=-17).contains(z)));
    assert!(frames.iter().all(|([x, _, z], _)| !((10..=12).contains(x) && (-20..=-18).contains(z))));

    let dims = DimensionHeightBounds::default_mc();
    let mut world = ring(base);
    // The hole and the corners are ANY: a floor in them does not stop the ring.
    world.insert([10, 64, -20], stone_state());
    world.insert([9, 64, -21], stone_state());
    let found = portal_wire::find_end_portal(&world, frames[5].0).expect("the twelve frames read whole");
    assert_eq!(
        found,
        EndRing { front_top_left: [13, 64, -17], forwards: Direction::Down, up: Direction::South },
        "frontTopLeft = base + (3, 0, 3), the one pair that lays a flat 5 x 5"
    );
    // `frontTopLeft.offset(-3, 0, -3)` is the hole, and `(i, 0, j)` its nine cells.
    let hole = portal_wire::end_portal_cells(&found);
    assert_eq!(hole[0], [10, 64, -20]);
    assert_eq!(hole[4], [11, 64, -19]);
    assert_eq!(hole[8], [12, 64, -18]);

    // Every ring member finds the same ring, however far from the origin it is.
    for &(at, _) in &frames {
        assert_eq!(portal_wire::find_end_portal(&world, at), Some(found), "clicked {at:?}");
    }

    // A gap: one frame without its eye.
    let mut gap = ring(base);
    let (missing, _) = frames[7];
    gap.insert(missing, frame(facing_name(Direction::North), false));
    assert_eq!(portal_wire::find_end_portal(&gap, frames[0].0), None, "an eye missing");

    // A frame turned around: outward instead of inward.
    let mut turned = ring(base);
    let (wrong, facing) = frames[3];
    turned.insert(wrong, frame(facing_name(facing.opposite()), true));
    assert_eq!(portal_wire::find_end_portal(&turned, frames[0].0), None, "a frame facing the other way");

    // All twelve outward: the same box read the other way. `find` never reaches its corner (the scan
    // box is `[clicked, clicked + 4]`, and an outward ring's corner is one cell *before* every frame),
    // which is the jar's own answer: 26.2 by reflection, an outward ring at hole `(4,3,9)` answers no
    // match while the inward one answers `frontTopLeft = (7,3,12)`, `forwards = down`, `up = south`.
    let mut outward = bare_world();
    for &(at, facing) in &frames {
        outward.insert(at, frame(facing_name(facing.opposite()), true));
    }
    assert_eq!(portal_wire::find_end_portal(&outward, frames[0].0), None, "frames facing out");

    // The twelfth eye opens the nine cells: one eye write, then nine at flag 2.
    let mut eleven = bare_world();
    for &(at, facing) in frames.iter().take(11) {
        eleven.insert(at, frame(facing_name(facing), true));
    }
    let (last, last_facing) = frames[11];
    eleven.insert(last, frame(facing_name(last_facing), false));
    let mut wire = Wire::new(eleven, dims);
    let opened = portal_wire::eye_opens_portal(&mut wire, last).expect("the twelfth eye");
    assert_eq!(opened, hole);
    assert_eq!(wire.writes().len(), 10, "the eye, then the nine");
    assert_eq!(wire.writes()[0].pos, last);
    assert_eq!(wire.writes()[0].cell.get("eye"), Some("true"));
    assert_eq!(wire.writes()[0].flags, 2);
    assert!(wire.writes()[1..].iter().all(|w| w.cell.block().name() == "end_portal" && w.flags == 2));
    // A frame that already holds its eye answers `PASS` and writes nothing.
    let before = wire.writes().len();
    assert_eq!(portal_wire::eye_opens_portal(&mut wire, last), None);
    assert_eq!(wire.writes().len(), before);
    // And a ring with a gap never opens, however many eyes are charged: the eye goes in, the pattern
    // still reads eleven frames.
    let mut gapped = ring(base);
    gapped.remove(&frames[2].0);
    let (gap_click, gap_facing) = frames[3];
    gapped.insert(gap_click, frame(facing_name(gap_facing), false));
    let mut wire = Wire::new(gapped, dims);
    assert_eq!(portal_wire::eye_opens_portal(&mut wire, gap_click), None);
    assert_eq!(wire.writes().len(), 1, "the eye still goes in");
}

/// `ChunkGeneratorStructureState.generateRingPositions 72-288`: 128 strongholds, 32 chunks to a ring,
/// 3 to the first, and the ring bands the seed's walk lands in.
#[test]
fn stronghold_ring_rows() {
    // `structure_set/strongholds.json`: `concentric_rings`, count 128, distance 32, spread 3, salt 0.
    assert_eq!((portal::STRONGHOLD_COUNT, portal::STRONGHOLD_DISTANCE, portal::STRONGHOLD_SPREAD), (128, 32, 3));
    assert_eq!(portal::STRONGHOLD_BIOME_RADIUS, 112, "lambda$generateRingPositions$0's findBiomeHorizontal");

    // The spread recurrence, by hand: 3, then 3 + 6/2 = 6, then 6 + 12/3 = 10, 10 + 20/4 = 15,
    // 15 + 30/5 = 21, 21 + 42/6 = 28, 28 + 56/7 = 36, then the 9 the count leaves.
    const RINGS: [(i32, i32); 8] = [(0, 3), (1, 6), (2, 10), (3, 15), (4, 21), (5, 28), (6, 36), (7, 9)];

    for seed in [0i64, 1, -1, 4_503] {
        let chunks = portal::stronghold_rings(seed);
        assert_eq!(chunks.len(), 128, "seed {seed}");
        let mut at = 0usize;
        for (ring_no, count) in RINGS {
            // `d = 4*32 + 32*ring*6 + (nextDouble - 0.5)*32*2.5`, so 128 + 192*ring +/- 40, and the
            // rounded pair is within a cell's diagonal of that.
            let centre = 128.0 + 192.0 * ring_no as f64;
            for chunk in &chunks[at..at + count as usize] {
                let [x, z] = *chunk;
                let radius = ((x as f64 * x as f64) + (z as f64 * z as f64)).sqrt();
                assert!(
                    (radius - centre).abs() <= 41.0,
                    "seed {seed} ring {ring_no} chunk {chunk:?} at radius {radius}"
                );
            }
            at += count as usize;
        }
        assert_eq!(at, 128, "the eight rings hold the count");
        assert_eq!(portal::stronghold_rings(seed), chunks, "one seed, one ring list");
        // The chunks are distinct: two strongholds never share a chunk.
        let mut unique = chunks.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), chunks.len(), "seed {seed}");
    }
    assert_ne!(portal::stronghold_rings(0), portal::stronghold_rings(1), "the level seed is the ring seed");

    // The biome step is the caller's, and it reads a fork of the ring's own random: every point moves
    // once, and the same seed moves it the same way.
    let shifted = portal::concentric_rings(0, 4, 32, 3, |point, _| Some([point[0] + 1, point[1]]));
    let plain = portal::concentric_rings(0, 4, 32, 3, |_, _| None);
    assert_eq!(shifted, plain.iter().map(|point| [point[0] + 1, point[1]]).collect::<Vec<_>>());
    let forked = portal::concentric_rings(0, 4, 32, 3, |_, fork| Some([fork.next_int(1000), 0]));
    assert_eq!(forked.len(), 4);
    assert!(forked.iter().all(|[x, _]| (0..1000).contains(x)), "the fork answers the search");
    assert_eq!(forked, portal::concentric_rings(0, 4, 32, 3, |_, fork| Some([fork.next_int(1000), 0])));

    // A placement with no count generates nowhere.
    assert!(portal::concentric_rings(0, 0, 32, 3, |_, _| None).is_empty());
}

/// `ChunkGenerator.getNearestGeneratedStructure 78-167` and `StructurePlacement.getLocatePos 0-23`:
/// the nearest ring chunk by its centre at Y 32, and the corner an eye is thrown at.
#[test]
fn stronghold_nearest_rows() {
    // Hand distances from (8, 64, 4) to each ring chunk's centre (x*16+8, 32, z*16+8):
    //   [10, 0]  -> (168, 32, 8)   160^2 + 32^2 + 4^2          = 26640
    //   [0, -10] -> (8, 32, -152)  0 + 32^2 + 156^2            = 25360
    //   [-3, 3]  -> (-40, 32, 56)  48^2 + 32^2 + 52^2          = 6032
    //   [0, 0]   -> (8, 32, 8)     0 + 32^2 + 4^2              = 1040   <- nearest
    let rings = [[10, 0], [0, -10], [-3, 3], [0, 0]];
    assert_eq!(portal::nearest_stronghold_chunk(&rings, [8, 64, 4]), Some([0, 0]));
    assert_eq!(portal::nearest_stronghold_chunk(&rings[..3], [8, 64, 4]), Some([-3, 3]), "without it, the next nearest");
    assert_eq!(portal::locate_stronghold(&rings[..3], [8, 64, 4]), Some([-48, 0, 48]), "locate_pos = the chunk's low corner at Y 0");
    assert_eq!(portal::stronghold_point([-3, 3]), [-40, 32, 56]);

    // A tie keeps the first: (8, 32, 8) and (40, 32, 8) are both 256 from (24, 32, 8).
    assert_eq!(portal::nearest_stronghold_chunk(&[[0, 0], [2, 0]], [24, 32, 8]), Some([0, 0]));
    assert_eq!(portal::nearest_stronghold_chunk(&[], [0, 0, 0]), None, "no ring list, no structure");

    // `isPlacementChunk`: membership, and nothing else.
    assert!(portal::is_stronghold_chunk(&rings, [0, -10]));
    assert!(!portal::is_stronghold_chunk(&rings, [0, -11]));
    assert!(!portal::is_stronghold_chunk(&[], [0, 0]));
}

/// `loot_table/gameplay/piglin_bartering.json` + `WeightedRandom.getWeightedItem 0-51`: the 469 weights,
/// the walk's boundaries, and the second draw a uniform count takes.
#[test]
fn piglin_barter_rows() {
    assert_eq!(portal::PIGLIN_ADMIRE_DURATION, 119, "ADMIRE_DURATION");
    assert_eq!(portal::PIGLIN_ANGER_DURATION, 600);
    assert_eq!(portal::PIGLIN_ADMIRING_DISABLED, 400, "HIT_BY_PLAYER_MEMORY_TIMEOUT");

    let table: [(&str, i32, (i32, i32)); 19] = [
        ("book", 5, (1, 1)),
        ("iron_boots", 8, (1, 1)),
        ("potion", 8, (1, 1)),
        ("splash_potion", 8, (1, 1)),
        ("potion", 10, (1, 1)),
        ("iron_nugget", 10, (10, 36)),
        ("ender_pearl", 10, (2, 4)),
        ("dried_ghast", 10, (1, 1)),
        ("string", 20, (3, 9)),
        ("quartz", 20, (5, 12)),
        ("obsidian", 40, (1, 1)),
        ("crying_obsidian", 40, (1, 3)),
        ("fire_charge", 40, (1, 1)),
        ("leather", 40, (2, 4)),
        ("soul_sand", 40, (2, 8)),
        ("nether_brick", 40, (2, 8)),
        ("spectral_arrow", 40, (6, 12)),
        ("gravel", 40, (8, 16)),
        ("blackstone", 40, (8, 16)),
    ];
    assert_eq!(portal::BARTER_TABLE.len(), table.len());
    for (row, want) in portal::BARTER_TABLE.iter().zip(table) {
        assert_eq!((row.item, row.weight, row.count), want);
    }
    assert_eq!(portal::BARTER_TABLE.iter().map(|row| row.weight).sum::<i32>(), portal::BARTER_TOTAL_WEIGHT);
    assert_eq!(portal::BARTER_TOTAL_WEIGHT, 469);

    // The walk: a row is reached from its first weight to its last, and never one past it.
    let mut first = 0;
    for (n, row) in portal::BARTER_TABLE.iter().enumerate() {
        assert_eq!(portal::barter_row(first).map(|r| r.item), Some(row.item), "row {n} at {first}");
        assert_eq!(portal::barter_row(first + row.weight - 1).map(|r| r.item), Some(row.item), "row {n} last");
        if n + 1 < portal::BARTER_TABLE.len() {
            assert_eq!(portal::barter_row(first + row.weight).map(|r| r.item), Some(portal::BARTER_TABLE[n + 1].item));
        }
        first += row.weight;
    }
    assert_eq!(first, portal::BARTER_TOTAL_WEIGHT);
    assert_eq!(portal::barter_row(portal::BARTER_TOTAL_WEIGHT), None, "a roll past the table pays nothing");

    // The two draws, in the jar's order: `nextInt(469)`, then the row's own count draw when its count
    // is a uniform range — and no second draw when it is a constant.
    let mut two = Scripted::new(&[39, 26]);
    assert_eq!(portal::barter(&mut two), (portal::BarterRow { item: "iron_nugget", weight: 10, count: (10, 36) }, 36));
    assert_eq!(two.drawn(), 2);
    let mut one = Scripted::new(&[109]);
    assert_eq!(portal::barter(&mut one), (portal::BarterRow { item: "obsidian", weight: 40, count: (1, 1) }, 1));
    assert_eq!(one.drawn(), 1, "a constant count draws nothing");
    let mut floor = Scripted::new(&[39, 0]);
    assert_eq!(portal::barter(&mut floor).1, 10);

    // The pearl a run needs: ten of the 469 weights, two to four at a time.
    assert_eq!(portal::barter_row(49).map(|row| row.item), Some("ender_pearl"));
    assert_eq!(portal::BarterRow { item: "ender_pearl", weight: 10, count: (2, 4) }.count, (2, 4));

    // `isWearingSafeArmor`: any one of the four gold pieces, and nothing else.
    assert_eq!(portal::PIGLIN_SAFE_ARMOR, ["golden_helmet", "golden_chestplate", "golden_leggings", "golden_boots"]);
    assert!(portal::wearing_safe_armor(["golden_helmet"]));
    assert!(portal::wearing_safe_armor(["minecraft:golden_boots"]));
    assert!(portal::wearing_safe_armor(["iron_helmet", "golden_leggings"]));
    assert!(!portal::wearing_safe_armor(["iron_helmet", "diamond_chestplate"]));
    assert!(!portal::wearing_safe_armor([]));
    assert_eq!(portal::BARTERING_ITEM, "gold_ingot");

    // `stopHoldingOffHandItem`'s branches.
    use portal::OffHandEnd::*;
    assert_eq!(portal::off_hand_end(true, true, true), Bartered);
    assert_eq!(portal::off_hand_end(true, true, false), Vanished, "gold held, admire unfinished: emptied");
    assert_eq!(portal::off_hand_end(true, false, true), Equipped);
    assert_eq!(portal::off_hand_end(true, false, false), Equipped);
    assert_eq!(portal::off_hand_end(false, true, true), Baby);
}

/// A random that answers from a script, so a law's draws can be counted: the jar's own contract
/// (`nextInt(bound)` needs a draw inside the bound) is what a wrong order breaks.
struct Scripted {
    draws: Vec<i32>,
    at: usize,
}

impl Scripted {
    fn new(draws: &[i32]) -> Self { Self { draws: draws.to_vec(), at: 0 } }
    fn drawn(&self) -> usize { self.at }
}

impl RandomSource for Scripted {
    fn next_int(&mut self, bound: i32) -> i32 {
        let draw = *self.draws.get(self.at).unwrap_or_else(|| panic!("draw {} of a script of {}", self.at + 1, self.draws.len()));
        self.at += 1;
        assert!(draw < bound, "a drawn {draw} does not fit nextInt({bound})");
        draw
    }
    fn next_float(&mut self) -> f32 { 0.0 }
    fn next_double(&mut self) -> f64 { 0.0 }
}

/// `Entity.placePortalTicket 0-32`, `PoiManager.getInSquare 0-45` and `PortalForcer`'s frame constants:
/// the store's two chunk rings, the square, the ticket, and the 20 cells a build writes.
#[test]
fn nether_portal_store_and_frame_rows() {
    // 128 -> a scan ring of 9 chunks and a load ring of 8; 16 -> 2 and 1.
    assert_eq!(portal::poi_square_chunk_ring(portal::OVERWORLD_PORTAL_SEARCH_RADIUS), 9);
    assert_eq!(portal::poi_loaded_chunk_ring(portal::OVERWORLD_PORTAL_SEARCH_RADIUS), 8);
    assert_eq!(portal::poi_square_chunk_ring(portal::NETHER_PORTAL_SEARCH_RADIUS), 2);
    assert_eq!(portal::poi_loaded_chunk_ring(portal::NETHER_PORTAL_SEARCH_RADIUS), 1);

    // The square keeps `|dx|, |dz| <= radius` and never reads Y.
    assert!(portal::within_square([0, 64, 0], 16, [16, 300, -16]));
    assert!(!portal::within_square([0, 64, 0], 16, [17, 64, 0]));
    assert!(!portal::within_square([0, 64, 0], 16, [0, 64, -17]));
    assert!(portal::within_square([0, 64, 0], 16, [0, -300, 0]));

    // The ticket is the chunk a crossing holds, radius 3, for 300 ticks.
    assert_eq!((portal::PORTAL_TICKET_RADIUS, portal::PORTAL_TICKET_TIMEOUT), (3, 300));
    assert_eq!(portal::portal_ticket_chunk([0, 64, 0]), [0, 0]);
    assert_eq!(portal::portal_ticket_chunk([15, 64, 15]), [0, 0]);
    assert_eq!(portal::portal_ticket_chunk([16, 64, -1]), [1, -1]);

    // A build writes the frame's own box: 4 x 5 = 20 cells, 14 obsidian and the 2 x 3 inside.
    let dims = DimensionHeightBounds { min_y: 0, max_y: 255, logical_height: 128 };
    let mut base = BoxWorld::default();
    base.minimum_y = dims.min_y;
    base.fill([-20, dims.min_y, -20], [20, 63, 20], stone());
    let mut wire = Wire::engine(&base, dims);
    let frame = portal::create_portal(&mut wire, [0, 100, 0], PortalAxis::X).expect("a portal on the flat");
    let writes = wire.writes();
    assert_eq!(writes.len(), (portal::PORTAL_FRAME_WIDTH * portal::PORTAL_FRAME_HEIGHT) as usize);
    assert_eq!(writes.iter().filter(|w| w.cell.block().name() == "obsidian").count(), 14);
    assert_eq!(writes.iter().filter(|w| w.cell.block().name() == "nether_portal").count(), 6);
    assert_eq!((frame.axis1_size, frame.axis2_size), portal::PORTAL_INSIDE);
    assert_eq!(portal::PORTAL_INSIDE, (2, 3));
    assert_eq!(portal::PORTAL_FRAME_BOX, 3);

    // A crossing that finds a portal writes nothing: the record wins and the cells are read back.
    let found = portal_wire::exit_portal(&mut wire, frame.min_corner, PortalAxis::X, true, &[frame.min_corner], false);
    assert_eq!(found.found, Some(frame.min_corner));
    assert_eq!(found.frame, Some(frame));
    assert_eq!(wire.writes().len(), 20, "no build for a portal that exists");
    assert_eq!(Wire::new(bare_world(), dims).border(), WorldBorderBounds::default_mc());
}

/// `EndPortalBlock.entityInside 0-64` and `getPortalDestination 81-159`: the credits, and the landing.
#[test]
fn end_portal_arrival_rows() {
    use portal::EndPortalTouch::{Credits, Cross};
    assert_eq!(portal::end_portal_touch(true, true, true, false), Credits, "the first arrival");
    assert_eq!(portal::end_portal_touch(true, true, true, true), Cross, "seen: it crosses");
    assert_eq!(portal::end_portal_touch(false, true, true, false), Cross, "client side");
    assert_eq!(portal::end_portal_touch(true, false, true, false), Cross, "not the End");
    assert_eq!(portal::end_portal_touch(true, true, false, false), Cross, "not a ServerPlayer");

    // `WEST.toYRot()` = `(data2d & 3) * 90` = 90, pitch 0, no velocity.
    assert_eq!(portal::END_ARRIVAL_YAW, 90.0);
    let player = portal::end_arrival(true);
    assert_eq!((player.position.x, player.position.y, player.position.z), (100.5, 49.0, 0.5));
    assert_eq!((player.yaw, player.pitch), (90.0, 0.0));
    assert_eq!(player.velocity, Vec3::default());
    assert_eq!(portal::end_arrival(false).position.y, 50.0, "anything but a ServerPlayer keeps its block");

    // The feet at 49 stand on the platform's obsidian at 48, whose clear covers 49..=51.
    let platform: Vec<(BlockPos, bool)> = portal::end_platform_cells(portal::END_PLATFORM_ORIGIN).collect();
    assert!(platform.iter().any(|&(at, floor)| floor && at == [100, 48, 0]));
    assert!(platform.iter().any(|&(at, floor)| !floor && at == [100, 49, 0]));
    assert!(platform.iter().any(|&(at, floor)| !floor && at == [100, 51, 0]));
}

/// `EnderEyeItem.use 94-133` with `EyeOfEnder.signalTo 0-91` and `tick 88-200`: the eye a throw makes,
/// the signal's 12 blocks and 8 of lift, and the eighty-first tick's drop or burst.
#[test]
fn ender_eye_rows() {
    let feet = Vec3::new(10.5, 64.0, -3.5);
    // `getY(0.5) = y + 0.5 * bbHeight`: 64.9 for a player.
    let near = portal::throw_eye(feet, 1.8, [12, 70, 0], true);
    assert_eq!((near.pos.x, near.pos.y, near.pos.z), (10.5, 64.9, -3.5));
    assert_eq!((near.target.x, near.target.y, near.target.z), (12.0, 70.0, 0.0), "inside twelve blocks: the corner itself");
    assert_eq!((near.life, near.survive), (0, true));

    // A far aim is pulled to the signal's own heading, twelve blocks out and eight up.
    let far = portal::throw_eye(feet, 1.8, [1000, 0, 1000], false);
    assert_eq!(far.target.y, 72.9);
    let (dx, dz) = (far.target.x - far.pos.x, far.target.z - far.pos.z);
    assert!(((dx * dx + dz * dz).sqrt() - 12.0).abs() < 1e-9, "the pull is twelve blocks");
    assert_eq!(far.survive, false);

    // The flight: eighty ticks of `Flew`, then the drop (survived) or the burst.
    let mut eye = portal::throw_eye(feet, 1.8, [1000, 0, 1000], true);
    for tick in 1..=80 {
        assert_eq!(eye.tick(), EyeOutcome::Flew, "tick {tick}");
        assert_eq!(eye.life, tick);
    }
    assert_eq!(eye.tick(), EyeOutcome::Dropped);
    let mut burst = portal::throw_eye(feet, 1.8, [1000, 0, 1000], false);
    for _ in 0..80 {
        burst.tick();
    }
    assert_eq!(burst.tick(), EyeOutcome::Burst);
    assert!(burst.pos.x.is_finite() && burst.pos.z.is_finite(), "a flight, not a division by zero");
    // `nextInt(5) > 0`: four throws in five leave the eye, and only a zero bursts.
    let mut random = JavaRandom::new(26);
    let draws: Vec<bool> = (0..20).map(|_| law::world_entities::eye_survives(&mut random)).collect();
    assert!(draws.iter().any(|survives| *survives) && draws.iter().any(|survives| !*survives), "{draws:?}");
    assert_eq!(law::items_law::eye_survives(0), false);
    assert_eq!(law::items_law::eye_survives(1), true);
}
