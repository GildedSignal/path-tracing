//! The piston rows: `data/piston.tsv`, one row per question the law answers.
//!
//! Six families, each the same shape — state in, state out, no function named:
//!
//! - `RESOLVE` an edit pushes or pulls a **candidate set** one step along a direction: the world
//!   cells, the piston, the mode → the verdict and the two ordered sets. The order is the
//!   behaviour: one run per sticky pull, each nearest-first along the push direction, a later run
//!   spliced in at the seam it closes on.
//! - `CELL` one cell's pushability under the level's bounds (`PistonBaseBlock.isPushable`).
//! - `STICK` two block kinds stick to each other.
//! - `TRIGGER` `PistonBaseBlock.triggerEvent` → its action list, which is the two-phase write's
//!   decision: move the set, set the body's block flags, then the moving block's final tick.
//! - `PROGRESS` the moving block's clock: progress per tick, and the tick it retires on.
//! - `PUSH` the pushes a stroke hands back for one entity, and the box arithmetic around them.
//!
//! Regenerate with `cargo test -p law --test piston_witness -- --ignored --nocapture`.

use law::piston::{
    BlockKind, Refusal, MAX_DESTROY_DEPTH, MAX_PUSH_DEPTH, MovingPiston, PistonBlock, PistonEntity,
    PistonWorld, PROGRESS_STEP, PUSH_OFFSET, PushReaction, Resolver, STUCK_BOX_HEIGHT,
    TICKS_TO_EXTEND, TICK_MOVEMENT,
    TriggerAction, TriggerView, box_at, can_stick_to_each_other, extended_progress,
    fix_entity_within_piston_base, get_movement, is_pushable, move_collided_entities, movement_area,
    set_block_flags, stuck_entity, trigger, trigger_event, Write,
};
use law::piston::Direction;
use law::{Aabb, BlockPos, Vec3};

const TABLE: &str = include_str!("data/piston.tsv");

// ============================================================================
// The block kinds a row may name, and the bounds a row may give the level
// ============================================================================

fn block(name: &str) -> PistonBlock {
    let plain = PistonBlock::pushable();
    let sticky = |kind| PistonBlock { kind, ..plain };
    match name {
        "air" => PistonBlock::air(),
        "stone" => plain,
        "slime" => sticky(BlockKind::SlimeBlock),
        "honey" => sticky(BlockKind::HoneyBlock),
        "obsidian" => sticky(BlockKind::Obsidian),
        "crying" => sticky(BlockKind::CryingObsidian),
        "anchor" => sticky(BlockKind::RespawnAnchor),
        "deepslate" => sticky(BlockKind::ReinforcedDeepslate),
        "piston" => sticky(BlockKind::Piston { extended: false }),
        "piston_ext" => sticky(BlockKind::Piston { extended: true }),
        "sticky" => sticky(BlockKind::StickyPiston { extended: false }),
        "sticky_ext" => sticky(BlockKind::StickyPiston { extended: true }),
        "head" => sticky(BlockKind::PistonHead),
        "moving" => sticky(BlockKind::MovingPiston),
        "torch" => PistonBlock { push_reaction: PushReaction::Destroy, ..plain },
        "chest" => PistonBlock { has_block_entity: true, ..plain },
        "bedrock" => PistonBlock { destroy_speed: -1.0, ..plain },
        "pushonly" => PistonBlock { push_reaction: PushReaction::PushOnly, ..plain },
        "ignore" => PistonBlock { push_reaction: PushReaction::Ignore, ..plain },
        "block" => PistonBlock { push_reaction: PushReaction::Block, ..plain },
        other => panic!("no block named {other}"),
    }
}

/// A level of named cells with a bounds row: `d` default, `f64` a floor at y = 64, `c64` a
/// ceiling at y = 64, `nb` outside the world border.
struct Named {
    cells: Vec<(BlockPos, &'static str)>,
    bounds: &'static str,
}

impl PistonWorld for Named {
    fn block(&self, position: BlockPos) -> PistonBlock {
        self.cells
            .iter()
            .find(|(p, _)| *p == position)
            .map_or_else(PistonBlock::air, |(_, name)| block(name))
    }
    fn min_y(&self) -> i32 {
        if self.bounds == "f64" { 64 } else { -64 }
    }
    fn max_y(&self) -> i32 {
        if self.bounds == "c64" { 64 } else { 319 }
    }
    fn within_world_border(&self, _position: BlockPos) -> bool {
        self.bounds != "nb"
    }
}

// ============================================================================
// Rendering: everything a row holds is text a human can diff
// ============================================================================

fn pos_text([x, y, z]: BlockPos) -> String {
    format!("{x},{y},{z}")
}

/// Cells sorted by `(x, z, y)` so a row does not depend on how it was built.
fn cells_text(cells: &[(BlockPos, &'static str)]) -> String {
    if cells.is_empty() {
        return "-".to_string();
    }
    let mut cells = cells.to_vec();
    cells.sort_by_key(|&([x, y, z], _)| (x, z, y));
    cells
        .iter()
        .map(|(p, name)| format!("{}:{name}", pos_text(*p)))
        .collect::<Vec<_>>()
        .join(";")
}

fn set_text(cells: &[BlockPos]) -> String {
    if cells.is_empty() {
        return "-".to_string();
    }
    cells.iter().map(|p| pos_text(*p)).collect::<Vec<_>>().join(";")
}

fn dir_text(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

fn dir_of(text: &str) -> Direction {
    match text {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        other => panic!("no direction {other}"),
    }
}

fn aabb_text(b: Aabb) -> String {
    format!(
        "{:016x},{:016x},{:016x},{:016x},{:016x},{:016x}",
        b.min.x.to_bits(),
        b.min.y.to_bits(),
        b.min.z.to_bits(),
        b.max.x.to_bits(),
        b.max.y.to_bits(),
        b.max.z.to_bits()
    )
}

fn action_text(action: &TriggerAction) -> String {
    match action {
        TriggerAction::MoveBlocks { extending } => format!("Move:{}", u8::from(*extending)),
        TriggerAction::SetBlock { flags } => format!("Set:{flags}"),
        TriggerAction::StickyPull => "Pull".to_string(),
        TriggerAction::RemoveHead => "RemoveHead".to_string(),
        TriggerAction::FinalTick { position } => format!("Final:{}", pos_text(*position)),
    }
}

fn actions_text(actions: Option<law::piston::TriggerActions>) -> String {
    match actions {
        None => "-".to_string(),
        Some(actions) => actions
            .as_slice()
            .iter()
            .map(action_text)
            .collect::<Vec<_>>()
            .join(";"),
    }
}

// ============================================================================
// The rows
// ============================================================================

struct Case {
    case: String,
    cells: Vec<(BlockPos, &'static str)>,
    bounds: &'static str,
    piston: BlockPos,
    facing: Direction,
    extending: bool,
}

fn resolve_row(cases: &mut Vec<Case>, case: &str, world: &Named, piston: BlockPos, facing: Direction, extending: bool) {
    cases.push(Case {
        case: case.to_string(),
        cells: world.cells.clone(),
        bounds: world.bounds,
        piston,
        facing,
        extending,
    });
}

/// What one case's resolve answers: the verdict, the two ordered sets, the runs and the reason.
struct Answer {
    verdict: bool,
    push: Vec<BlockPos>,
    destroy: Vec<BlockPos>,
    runs: Vec<Vec<BlockPos>>,
    refusal: Option<Refusal>,
    splices: u8,
    writes: Vec<Write>,
}

fn answer(case: &Case) -> Answer {
    let world = Named { cells: case.cells.clone(), bounds: case.bounds };
    let mut resolver = Resolver::new(case.piston, case.facing, case.extending);
    let verdict = resolver.resolve(&world);
    Answer {
        verdict,
        push: resolver.to_push().to_vec(),
        destroy: resolver.to_destroy().to_vec(),
        runs: resolver.runs().map(|run| run.to_vec()).collect(),
        refusal: resolver.refusal(),
        splices: resolver.splices(),
        writes: resolver.writes().collect(),
    }
}

/// A resolve answers three ways: the verdict with its two ordered sets, the runs the order is
/// made of, and the reason when it refuses.
fn resolve_rows(cases: &[Case]) -> Vec<String> {
    let answers: Vec<Answer> = cases.iter().map(answer).collect();
    let mut rows = Vec::new();
    for (case, answer) in cases.iter().zip(&answers) {
        rows.push(format!(
            "RESOLVE {} {} {} {} {} {} {} {} {}",
            case.case,
            pos_text(case.piston),
            dir_text(case.facing),
            if case.extending { "extend" } else { "retract" },
            case.bounds,
            cells_text(&case.cells),
            u8::from(answer.verdict),
            set_text(&answer.push),
            set_text(&answer.destroy),
        ));
    }
    for (case, answer) in cases.iter().zip(&answers) {
        let runs = answer.runs.iter().map(|run| set_text(run)).collect::<Vec<_>>().join("|");
        rows.push(format!("RUNS {} {}", case.case, if runs.is_empty() { "-".to_string() } else { runs }));
    }
    for (case, answer) in cases.iter().zip(&answers) {
        rows.push(format!(
            "REFUSE {} {}",
            case.case,
            match answer.refusal {
                None => "-",
                Some(Refusal::TooDeep) => "too_deep",
                Some(Refusal::Blocked) => "blocked",
                Some(Refusal::OwnBody) => "own_body",
            }
        ));
    }
    rows
}

fn cell_row(name: &'static str, at: BlockPos, move_dir: Direction, destroy: bool, piston_dir: Direction, bounds: &'static str) -> String {
    let world = Named { cells: vec![(at, name)], bounds };
    format!(
        "CELL {name} {} {} {} {} {bounds} {}",
        pos_text(at),
        dir_text(move_dir),
        u8::from(destroy),
        dir_text(piston_dir),
        u8::from(is_pushable(&world, at, move_dir, destroy, piston_dir)),
    )
}

fn trigger_row(case: &str, sticky: bool, facing: Direction, event: i32, view: TriggerView) -> String {
    format!(
        "TRIGGER {case} {} {} {event} {} {} {} {} {}",
        dir_text(facing),
        u8::from(sticky),
        u8::from(view.neighbor_signal),
        u8::from(view.front_moving_piston),
        u8::from(view.front2_moving_piston_extending_same_direction),
        block_name(view.front2_block),
        actions_text(trigger_event(sticky, facing, [0, 64, 0], event, view)),
    )
}

fn block_name(b: PistonBlock) -> &'static str {
    const NAMES: [(&str, PistonBlock); 20] = [
        ("air", PistonBlock::air()),
        ("stone", PistonBlock::pushable()),
        ("slime", PistonBlock { kind: BlockKind::SlimeBlock, ..PistonBlock::pushable() }),
        ("honey", PistonBlock { kind: BlockKind::HoneyBlock, ..PistonBlock::pushable() }),
        ("obsidian", PistonBlock { kind: BlockKind::Obsidian, ..PistonBlock::pushable() }),
        ("crying", PistonBlock { kind: BlockKind::CryingObsidian, ..PistonBlock::pushable() }),
        ("anchor", PistonBlock { kind: BlockKind::RespawnAnchor, ..PistonBlock::pushable() }),
        ("deepslate", PistonBlock { kind: BlockKind::ReinforcedDeepslate, ..PistonBlock::pushable() }),
        ("piston", PistonBlock { kind: BlockKind::Piston { extended: false }, ..PistonBlock::pushable() }),
        ("piston_ext", PistonBlock { kind: BlockKind::Piston { extended: true }, ..PistonBlock::pushable() }),
        ("sticky", PistonBlock { kind: BlockKind::StickyPiston { extended: false }, ..PistonBlock::pushable() }),
        ("sticky_ext", PistonBlock { kind: BlockKind::StickyPiston { extended: true }, ..PistonBlock::pushable() }),
        ("head", PistonBlock { kind: BlockKind::PistonHead, ..PistonBlock::pushable() }),
        ("moving", PistonBlock { kind: BlockKind::MovingPiston, ..PistonBlock::pushable() }),
        ("torch", PistonBlock { push_reaction: PushReaction::Destroy, ..PistonBlock::pushable() }),
        ("chest", PistonBlock { has_block_entity: true, ..PistonBlock::pushable() }),
        ("bedrock", PistonBlock { destroy_speed: -1.0, ..PistonBlock::pushable() }),
        ("pushonly", PistonBlock { push_reaction: PushReaction::PushOnly, ..PistonBlock::pushable() }),
        ("ignore", PistonBlock { push_reaction: PushReaction::Ignore, ..PistonBlock::pushable() }),
        ("block", PistonBlock { push_reaction: PushReaction::Block, ..PistonBlock::pushable() }),
    ];
    NAMES.iter().find(|&(_, named)| named == &b).map_or("?", |(name, _)| name)
}

fn progress_row(client_side: bool, extending: bool) -> String {
    let mut moving = MovingPiston::new(Direction::East, extending, true);
    let mut trace = Vec::new();
    let mut retired = None;
    for step in 0..12 {
        if moving.advance(client_side) {
            retired = Some(step);
            break;
        }
        trace.push(format!(
            "{:08x}/{:08x}/{}",
            moving.progress.to_bits(),
            moving.progress_o.to_bits(),
            moving.death_ticks
        ));
    }
    format!(
        "PROGRESS {} {} {} {}",
        u8::from(client_side),
        if extending { "extend" } else { "retract" },
        trace.join(","),
        retired.map_or("-".to_string(), |s| s.to_string()),
    )
}

fn entity(box_: Aabb, delta: Vec3, server_player: bool, reaction: PushReaction) -> PistonEntity {
    PistonEntity {
        aabb: box_,
        position: Vec3::new(
            (box_.min.x + box_.max.x) / 2.0,
            box_.min.y,
            (box_.min.z + box_.max.z) / 2.0,
        ),
        delta_movement: delta,
        push_reaction: reaction,
        on_ground: true,
        server_player,
        supported_by_block: true,
    }
}

fn push_row(
    case: &str,
    position: BlockPos,
    boxes: &[Aabb],
    mut entities: Vec<PistonEntity>,
    extending: bool,
    direction: Direction,
    source: bool,
    old_progress: f32,
    new_progress: f32,
    slime: bool,
) -> String {
    let pushes = move_collided_entities(
        position, boxes, &mut entities, extending, direction, source, old_progress, new_progress, slime,
    );
    let pushes_text = if pushes.is_empty() {
        "-".to_string()
    } else {
        pushes
            .iter()
            .map(|push| {
                format!(
                    "{}:{}:{:016x}:{}",
                    push.entity,
                    dir_text(push.direction),
                    push.distance.to_bits(),
                    push.velocity_snap.map_or_else(
                        || "-".to_string(),
                        |v| format!("{:016x},{:016x},{:016x}", v.x.to_bits(), v.y.to_bits(), v.z.to_bits())
                    )
                )
            })
            .collect::<Vec<_>>()
            .join(";")
    };
    let boxes_text = if boxes.is_empty() {
        "-".to_string()
    } else {
        boxes.iter().map(|b| aabb_text(*b)).collect::<Vec<_>>().join(",")
    };
    let moved = entities.first().map_or("-".to_string(), |e| {
        format!(
            "{}:{:016x},{:016x},{:016x}",
            aabb_text(e.aabb),
            e.delta_movement.x.to_bits(),
            e.delta_movement.y.to_bits(),
            e.delta_movement.z.to_bits()
        )
    });
    [
        "PUSH".to_string(),
        case.to_string(),
        pos_text(position),
        boxes_text,
        u8::from(extending).to_string(),
        dir_text(direction).to_string(),
        u8::from(source).to_string(),
        u8::from(slime).to_string(),
        entities.len().to_string(),
        moved,
        format!("{:08x}", old_progress.to_bits()),
        format!("{:08x}", new_progress.to_bits()),
        pushes_text,
    ]
    .join(" ")
}

fn geometry_rows() -> Vec<String> {
    let unit = Aabb::UNIT;
    let entity_box = Aabb::new(1.2, 0.0, 0.0, 1.7, 1.0, 1.0);
    let mut rows = Vec::new();
    for (name, extending, progress) in [
        ("extend0", true, 0.0f32),
        ("extend5", true, 0.5),
        ("retract0", false, 0.0),
        ("retract1", false, 1.0),
    ] {
        rows.push(format!(
            "BOX {name} 5,64,5 east {:08x} {} {:08x}",
            progress.to_bits(),
            aabb_text(box_at([5, 64, 5], unit, extending, Direction::East, progress)),
            extended_progress(extending, progress).to_bits(),
        ));
    }
    for direction in [Direction::East, Direction::West, Direction::Up] {
        let area = movement_area(unit, direction, 0.5);
        rows.push(format!(
            "AREA {} {} {} {:016x}",
            dir_text(direction),
            aabb_text(unit),
            0.5f64.to_bits(),
            get_movement(area, direction, entity_box).to_bits(),
        ));
    }
    let tight = Aabb::new(5.0, 64.0, 5.0, 6.0, 65.0, 6.0);
    let edge = Aabb::new(6.0, 64.0, 5.0, 7.0, 65.0, 6.0);
    for (name, box_) in [("tight", tight), ("edge", edge)] {
        rows.push(format!(
            "FIX {name} {} west {} {}",
            aabb_text(box_),
            0.5f64.to_bits(),
            fix_entity_within_piston_base([5, 64, 5], &box_, Direction::West, 0.5)
                .map_or_else(|| "-".to_string(), |d| format!("{:016x}", d.to_bits())),
        ));
    }
    let stuck_box = Aabb::new(5.0, 65.0, 5.0, 6.0, 66.500001, 6.0);
    let on_it = entity(Aabb::new(5.2, 66.5, 5.2, 5.8, 68.3, 5.8), Vec3::default(), false, PushReaction::Normal);
    let mut aside = entity(Aabb::new(7.2, 66.5, 5.2, 7.8, 68.3, 5.8), Vec3::default(), false, PushReaction::Normal);
    aside.supported_by_block = false;
    for (name, honey, horizontal, e) in [
        ("on_it", true, true, on_it),
        ("aside", true, true, aside),
        ("not_honey", false, true, on_it),
        ("not_horizontal", true, false, on_it),
    ] {
        rows.push(format!(
            "STUCK {name} {} {} {} {}",
            u8::from(honey),
            u8::from(horizontal),
            aabb_text(stuck_box),
            u8::from(stuck_entity(honey, horizontal, stuck_box, &e)),
        ));
    }
    rows
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();

    // ---- RESOLVE: the anchored facts, then concrete worlds that reach every refusal ----
    let piston = [0, 64, 0];
    let mut line = |n: i32, name: &'static str| -> Named {
        let mut cells = vec![(piston, "piston")];
        for i in 1..=n {
            cells.push((Direction::East.relative_by(piston, i), name));
        }
        Named { cells, bounds: "d" }
    };
    let depth12 = line(12, "stone");
    resolve_row(&mut cases, "depth12", &depth12, piston, Direction::East, true);
    let depth13 = line(13, "stone");
    resolve_row(&mut cases, "depth13", &depth13, piston, Direction::East, true);

    let mut torch_frontier = Named { cells: vec![(piston, "piston"), ([1, 64, 0], "stone"), ([2, 64, 0], "torch"), ([3, 64, 0], "stone")], bounds: "d" };
    resolve_row(&mut cases, "destroy_frontier", &torch_frontier, piston, Direction::East, true);
    // a destroy cell the piston faces with nothing before it: the front itself is destroyed
    let mut torch_start = Named { cells: vec![(piston, "piston"), ([1, 64, 0], "torch")], bounds: "d" };
    resolve_row(&mut cases, "destroy_start", &torch_start, piston, Direction::East, true);
    resolve_row(&mut cases, "destroy_start_retract", &torch_start, piston, Direction::East, false);
    torch_frontier.cells.push(([4, 64, 0], "stone"));
    resolve_row(&mut cases, "destroy_mid", &torch_frontier, piston, Direction::East, true);
    torch_start.bounds = "f64";
    resolve_row(&mut cases, "destroy_start_floor", &torch_start, piston, Direction::East, true);

    let sticky_chain = Named {
        cells: vec![
            (piston, "piston"),
            ([1, 64, 0], "slime"),
            ([1, 64, -1], "slime"),
            ([0, 64, -1], "stone"),
        ],
        bounds: "d",
    };
    resolve_row(&mut cases, "sticky_chain", &sticky_chain, piston, Direction::East, true);

    let branches = Named {
        cells: vec![(piston, "piston"), ([1, 64, 0], "slime"), ([1, 65, 0], "stone")],
        bounds: "d",
    };
    resolve_row(&mut cases, "sticky_branch_up", &branches, piston, Direction::East, true);

    let honey_slime = Named {
        cells: vec![(piston, "piston"), ([1, 64, 0], "slime"), ([2, 64, 0], "honey")],
        bounds: "d",
    };
    resolve_row(&mut cases, "slime_honey_line", &honey_slime, piston, Direction::East, true);
    let honey_side = Named {
        cells: vec![(piston, "piston"), ([1, 64, 0], "slime"), ([1, 64, 1], "honey")],
        bounds: "d",
    };
    resolve_row(&mut cases, "slime_honey_side", &honey_side, piston, Direction::East, true);

    // ---- RESOLVE: a deterministic sweep of small concrete worlds ----
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: u64| -> u64 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    const KINDS: [&str; 9] = ["stone", "slime", "honey", "torch", "piston_ext", "chest", "obsidian", "pushonly", "bedrock"];
    for case in 0..70 {
        let mut cells = vec![(piston, "piston")];
        for x in -1..=3i32 {
            for y in -1..=1i32 {
                for z in -1..=1i32 {
                    let p = [x, 64 + y, z];
                    if p == piston {
                        continue;
                    }
                    let roll = next(KINDS.len() as u64 + 2);
                    if roll < 3 {
                        continue;
                    }
                    cells.push((p, KINDS[roll as usize - 2]));
                }
            }
        }
        let world = Named { cells, bounds: "d" };
        for facing in [Direction::East, Direction::North, Direction::Up] {
            resolve_row(&mut cases, &format!("sweep{case}"), &world, piston, facing, true);
        }
        resolve_row(&mut cases, &format!("sweep{case}r"), &world, piston, Direction::East, false);
    }

    // ---- RESOLVE: worlds whose run closes on a cell already collected, so the later run is
    // spliced in before the seam. Found by search and shrunk to the cells the seam needs. ----
    let held: [(&str, &[(i32, i32, i32, &str)], &str, bool); 12] = [
        (
            "seam0",
            &[
                (0, 64, 0, "piston"), (1, 63, 1, "slime"), (1, 64, 0, "stone"), (1, 64, 1, "slime"),
                (2, 63, 0, "slime"), (2, 63, 1, "stone"), (2, 64, 0, "slime"), (2, 64, 1, "slime"),
            ],
            "east", true,
        ),
        (
            "seam1",
            &[
                (0, 64, 0, "piston"), (0, 64, 1, "stone"), (0, 65, 0, "slime"), (0, 65, 1, "stone"),
                (1, 64, 1, "slime"), (1, 65, 0, "slime"), (1, 65, 1, "slime"),
            ],
            "up", true,
        ),
        (
            "seam2",
            &[
                (0, 64, 0, "piston"), (0, 64, -1, "slime"), (0, 65, -1, "slime"),
                (0, 65, 0, "slime"), (1, 64, -1, "stone"), (1, 64, 0, "slime"), (1, 65, 0, "slime"),
            ],
            "east", true,
        ),
        (
            "seam3",
            &[
                (0, 64, 0, "piston"), (0, 64, -1, "slime"), (0, 65, -1, "slime"),
                (0, 65, 0, "slime"), (1, 64, -1, "stone"), (1, 64, 0, "slime"), (1, 65, 0, "slime"),
            ],
            "north", true,
        ),
        (
            "seam4",
            &[
                (0, 64, 0, "piston"), (0, 64, -1, "slime"), (0, 65, -1, "slime"),
                (0, 65, 0, "slime"), (1, 63, -1, "stone"), (1, 63, 0, "slime"),
                (1, 64, -1, "stone"), (1, 64, 0, "slime"), (1, 65, 0, "slime"),
            ],
            "up", true,
        ),
        (
            "seam5",
            &[
                (0, 64, 0, "piston"), (0, 65, 0, "slime"), (1, 63, 1, "stone"),
                (1, 64, 1, "stone"), (1, 65, 0, "slime"), (1, 65, 1, "slime"),
                (2, 63, 1, "slime"), (2, 64, 1, "slime"), (2, 65, 1, "slime"),
            ],
            "up", true,
        ),
        (
            "seam6",
            &[
                (0, 64, 0, "piston"), (0, 65, 0, "slime"), (1, 63, 0, "slime"),
                (1, 64, 0, "stone"), (1, 65, 0, "slime"), (2, 63, 0, "slime"),
                (2, 64, 0, "slime"), (2, 65, 0, "slime"),
            ],
            "up", true,
        ),
        (
            "seam7",
            &[
                (0, 64, 0, "piston"), (1, 65, -1, "slime"), (1, 65, 0, "slime"),
                (2, 64, -1, "honey"), (2, 64, 0, "honey"), (2, 65, -1, "honey"),
                (2, 65, 0, "stone"),
            ],
            "east", false,
        ),
        // two splices in one resolve: the second run closes on boundaries the first splice moved
        (
            "nest0",
            &
                [
                    (0, 64, 0, "piston"), (1, 63, -1, "slime"), (1, 63, 0, "slime"),
                    (2, 63, -1, "slime"), (2, 63, 0, "stone"), (2, 64, -1, "honey"),
                    (2, 64, 0, "honey"), (3, 63, -1, "slime"), (3, 64, -1, "slime"),
                    (3, 64, 0, "slime"),
                ],
            "east", false,
        ),
        (
            "nest1",
            &
                [
                    (0, 64, 0, "piston"), (0, 65, 0, "slime"), (1, 63, 1, "slime"),
                    (1, 64, 0, "honey"), (1, 64, 1, "honey"), (1, 65, 0, "slime"),
                    (1, 65, 1, "slime"), (2, 63, 1, "slime"), (2, 64, 1, "slime"),
                    (2, 65, 1, "slime"),
                ],
            "up", true,
        ),
        (
            "nest2",
            &
                [
                    (0, 64, 0, "piston"), (0, 64, 1, "slime"), (1, 63, -1, "slime"),
                    (1, 63, 0, "slime"), (1, 63, 1, "slime"), (1, 64, -1, "stone"),
                    (1, 64, 0, "honey"), (1, 64, 1, "slime"), (1, 65, 0, "honey"),
                    (1, 65, 1, "slime"),
                ],
            "south", true,
        ),
        (
            "nest3",
            &
                [
                    (0, 64, 0, "piston"), (-1, 64, 1, "slime"), (-1, 65, 1, "stone"),
                    (0, 63, 1, "honey"), (0, 64, 1, "slime"), (0, 65, 0, "honey"),
                    (0, 65, 1, "honey"), (1, 63, 1, "honey"), (1, 64, 1, "honey"),
                    (1, 65, 1, "honey"),
                ],
            "up", true,
        ),
    ];
    for (case, cells, facing, extending) in held {
        let world = Named {
            cells: cells.iter().map(|&(x, y, z, name)| ([x, y, z], name)).collect(),
            bounds: "d",
        };
        resolve_row(&mut cases, case, &world, piston, dir_of(facing), extending);
    }

    cases
}

fn rows() -> Vec<String> {
    let mut rows = resolve_rows(&cases());

    // ---- CELL: one cell's pushability, under each bounds row ----
    const ALL_KINDS: [&str; 20] = [
        "air", "stone", "slime", "honey", "obsidian", "crying", "anchor", "deepslate", "piston",
        "piston_ext", "sticky", "sticky_ext", "head", "moving", "torch", "chest", "bedrock",
        "pushonly", "ignore", "block",
    ];
    for name in ALL_KINDS {
        for (move_dir, destroy) in [(Direction::East, false), (Direction::East, true)] {
            rows.push(cell_row(name, [1, 64, 0], move_dir, destroy, Direction::East, "d"));
        }
    }
    for name in ["stone", "air", "torch"] {
        for (move_dir, bounds) in [
            (Direction::Down, "f64"),
            (Direction::Up, "c64"),
            (Direction::East, "nb"),
        ] {
            rows.push(cell_row(name, [1, 64, 0], move_dir, false, Direction::East, bounds));
        }
    }
    // PushOnly pushes along the piston's own direction only
    for (move_dir, piston_dir) in [
        (Direction::East, Direction::East),
        (Direction::East, Direction::West),
    ] {
        rows.push(cell_row("pushonly", [1, 64, 0], move_dir, false, piston_dir, "d"));
    }

    // ---- STICK: the kind pairs ----
    for a in ["slime", "honey", "stone", "slime"] {
        for b in ["slime", "honey", "stone", "moving"] {
            rows.push(format!(
                "STICK {a} {b} {}",
                u8::from(can_stick_to_each_other(block(a).kind, block(b).kind))
            ));
        }
    }

    // ---- TRIGGER: the action list ----
    let base = TriggerView {
        neighbor_signal: false,
        front_moving_piston: false,
        front2_moving_piston_extending_same_direction: false,
        front2_block: PistonBlock::air(),
    };
    for (name, view) in [
        ("empty", base),
        ("front_moving", TriggerView { front_moving_piston: true, ..base }),
        ("front2_moving", TriggerView { front2_moving_piston_extending_same_direction: true, ..base }),
        ("signal", TriggerView { neighbor_signal: true, ..base }),
        ("front2_stone", TriggerView { front2_block: block("stone"), ..base }),
        ("front2_torch", TriggerView { front2_block: block("torch"), ..base }),
        ("front2_piston", TriggerView { front2_block: block("piston"), ..base }),
        ("front2_chest", TriggerView { front2_block: block("chest"), ..base }),
        ("front2_obsidian", TriggerView { front2_block: block("obsidian"), ..base }),
    ] {
        for sticky in [true, false] {
            for event in [trigger::EXTEND, trigger::CONTRACT, trigger::DROP, 7] {
                rows.push(trigger_row(name, sticky, Direction::East, event, view));
            }
        }
    }
    rows.push(trigger_row("up", true, Direction::Up, trigger::CONTRACT, base));
    rows.push(trigger_row("west", true, Direction::West, trigger::EXTEND, base));

    // ---- PROGRESS: the moving block's clock ----
    for client_side in [true, false] {
        for extending in [true, false] {
            rows.push(progress_row(client_side, extending));
        }
    }

    // ---- PUSH: the entity a stroke hands back ----
    let full = Aabb::UNIT;
    let standing = Aabb::new(5.2, 65.0, 5.2, 5.8, 66.8, 5.8);
    rows.push(push_row(
        "up_slime", [5, 65, 5], &[full],
        vec![entity(standing, Vec3::new(0.3, -0.08, 0.2), false, PushReaction::Normal)],
        true, Direction::Up, false, 0.0, 0.5, true,
    ));
    rows.push(push_row(
        "up_slime_player", [5, 65, 5], &[full],
        vec![entity(standing, Vec3::default(), true, PushReaction::Normal)],
        true, Direction::Up, false, 0.0, 0.5, true,
    ));
    rows.push(push_row(
        "up_plain_player", [5, 65, 5], &[full],
        vec![entity(standing, Vec3::default(), true, PushReaction::Normal)],
        true, Direction::Up, false, 0.0, 0.5, false,
    ));
    rows.push(push_row(
        "up_ignore", [5, 65, 5], &[full],
        vec![entity(standing, Vec3::default(), false, PushReaction::Ignore)],
        true, Direction::Up, false, 0.0, 0.5, true,
    ));
    // retracting under a squeezed entity hands back the push and its fix-up, in that order
    let squeezed = Aabb::new(5.0, 64.0, 5.0, 6.0, 65.0, 6.0);
    rows.push(push_row(
        "retract_squeeze", [5, 64, 5], &[full],
        vec![entity(squeezed, Vec3::default(), false, PushReaction::Normal)],
        false, Direction::East, true, 0.5, 1.0, false,
    ));
    rows.push(push_row(
        "retract_squeeze_side", [5, 64, 5], &[full],
        vec![entity(squeezed, Vec3::default(), false, PushReaction::Normal)],
        false, Direction::East, false, 0.5, 1.0, false,
    ));
    rows.push(push_row(
        "no_boxes", [5, 65, 5], &[],
        vec![entity(standing, Vec3::default(), false, PushReaction::Normal)],
        true, Direction::Up, false, 0.0, 0.5, true,
    ));

    // ---- the box arithmetic a stroke stands on ----
    rows.extend(geometry_rows());

    // ---- constants: what the write flags say ----
    for (name, flags) in [
        ("EXTEND_BODY", set_block_flags::EXTEND_BODY),
        ("RETRACT_BODY_TO_MOVING", set_block_flags::RETRACT_BODY_TO_MOVING),
        ("RETRACT_HEAD_TO_AIR", set_block_flags::RETRACT_HEAD_TO_AIR),
        ("DESTROYED_TO_AIR", set_block_flags::DESTROYED_TO_AIR),
        ("PUSHED_TO_MOVING", set_block_flags::PUSHED_TO_MOVING),
        ("LEFTOVER_TO_AIR", set_block_flags::LEFTOVER_TO_AIR),
        ("FINAL_RESTORE", set_block_flags::FINAL_RESTORE),
        ("FINAL_RESTORE_ORPHAN", set_block_flags::FINAL_RESTORE_ORPHAN),
        ("EVENT_CANCEL", set_block_flags::EVENT_CANCEL),
    ] {
        rows.push(format!("FLAGS {name} {flags}"));
    }
    // ---- the numbers the code is fixed by, as bits so a digit cannot drift ----
    for (name, bits) in [
        ("MAX_PUSH_DEPTH", MAX_PUSH_DEPTH as u64),
        ("MAX_DESTROY_DEPTH", MAX_DESTROY_DEPTH as u64),
        ("TICKS_TO_EXTEND", TICKS_TO_EXTEND as u64),
        ("PROGRESS_STEP", PROGRESS_STEP.to_bits() as u64),
        ("PUSH_OFFSET", PUSH_OFFSET.to_bits()),
        ("TICK_MOVEMENT", TICK_MOVEMENT.to_bits()),
        ("STUCK_BOX_HEIGHT", STUCK_BOX_HEIGHT.to_bits()),
    ] {
        rows.push(format!("CONST {name} {:016x}", bits));
    }
    rows
}

fn table_rows() -> Vec<(usize, String)> {
    TABLE
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|(n, line)| (n + 1, line.trim_end().to_string()))
        .collect()
}

fn family(row: &str) -> &str {
    row.split_once(' ').map_or(row, |(head, _)| head)
}

/// The one comparison the table stands on: every emitted row against its expected row, in order,
/// with the row named when they differ.
fn compare(produced: &[String], table: &[(usize, String)]) -> Result<(), String> {
    if produced.len() != table.len() {
        return Err(format!(
            "the table holds {} rows, the law emits {}",
            table.len(),
            produced.len()
        ));
    }
    for (index, (made, (line, held))) in produced.iter().zip(table).enumerate() {
        if made != held {
            return Err(format!(
                "row {index} (table line {line}) moved:\n  expected {held}\n  emitted  {made}"
            ));
        }
    }
    Ok(())
}

/// Every family's row count, fixed here. A runner that only checks that emitted rows match the
/// table passes a table with a whole family deleted as easily as a full one — audit found 62 of 70
/// tables in this crate in exactly that state — so the counts are what close that door.
const FAMILY_COUNTS: [(&str, usize); 14] = [
    ("RESOLVE", 303),
    ("RUNS", 303),
    ("REFUSE", 303),
    ("CELL", 51),
    ("STICK", 16),
    ("TRIGGER", 74),
    ("PROGRESS", 4),
    ("PUSH", 7),
    ("BOX", 4),
    ("AREA", 3),
    ("FIX", 2),
    ("STUCK", 4),
    ("FLAGS", 9),
    ("CONST", 7),
];

#[test]
fn piston_rows_hold() {
    let produced = rows();
    let table = table_rows();
    for (name, held) in FAMILY_COUNTS {
        let in_table = table.iter().filter(|(_, row)| family(row) == name).count();
        assert_eq!(in_table, held, "{name}: the table holds {in_table} rows, not {held}");
        let emitted = produced.iter().filter(|row| family(row) == name).count();
        assert_eq!(emitted, held, "{name}: the law emits {emitted} rows, not {held}");
    }
    let known: usize = FAMILY_COUNTS.iter().map(|(_, n)| n).sum();
    assert_eq!(known, table.len(), "the table has a row of no known family");
    compare(&produced, &table).unwrap_or_else(|moved| panic!("{moved}"));
}

/// The auditor's own check, run every time: one row of each family, moved by one step, must be
/// rejected — and rejected *at that row*. A comparison that cannot name the row it rejected is not
/// an audit; a runner that cannot fail is not a test.
#[test]
fn one_step_mutations_are_caught() {
    let produced = rows();
    let table = table_rows();
    assert!(compare(&produced, &table).is_ok(), "the table must be clean before it is perturbed");

    // one step per family: a run boundary moved by one cell, a refusal reason moved by one, a
    // constant moved by one ULP.
    let mutations: [(&str, fn(&str) -> String); 3] = [
        ("RUNS", |row| {
            let (head, rest) = row.split_once(' ').unwrap();
            let (first_run, tail) = match rest.split_once('|') {
                Some((run, tail)) => (run, Some(tail)),
                None => (rest, None),
            };
            let split = first_run.replacen(';', "|", 1);
            match tail {
                Some(tail) => format!("{head} {split}|{tail}"),
                None => format!("{head} {split}"),
            }
        }),
        ("REFUSE", |row| {
            let (head, rest) = row.split_once(' ').unwrap();
            let (case, reason) = rest.split_once(' ').unwrap();
            let one_step = if reason == "-" { "blocked" } else { "-" };
            format!("{head} {case} {one_step}")
        }),
        ("CONST", |row| {
            let mut text = row.to_string();
            let last = text.pop().unwrap();
            let bumped = char::from_digit((last.to_digit(16).unwrap() + 1) % 16, 16).unwrap();
            text.push(bumped);
            text
        }),
    ];

    for (name, mutate) in mutations {
        // a row the mutation actually changes: a run of two cells, an accepted verdict, a number
        let index = table
            .iter()
            .position(|(_, row)| family(row) == name && (name != "RUNS" || row.contains(';')))
            .unwrap_or_else(|| panic!("{name}: no row to perturb"));
        let original = table[index].1.clone();
        let perturbed = mutate(&original);
        assert_ne!(perturbed, original, "{name}: the one-step mutation changed nothing");

        // the expected row moves, as a hand edit of the table would move it
        let mut edited = table.clone();
        edited[index].1 = perturbed.clone();
        let err = compare(&produced, &edited)
            .expect_err(&format!("{name}: a one-step change to the expected row passed the check"));
        assert!(err.contains(&format!("row {index} ")), "{name}: rejected, but not at row {index}: {err}");

        // the emitted row moves, as a change in the law would move it
        let mut drifted = produced.clone();
        drifted[index] = perturbed;
        let err = compare(&drifted, &table)
            .expect_err(&format!("{name}: a one-step change in the law passed the check"));
        assert!(err.contains(&format!("row {index} ")), "{name}: rejected, but not at row {index}: {err}");
    }
}

/// The four `nest` cases splice twice in one resolve, and no other case splices at all. The rows
/// cover a second splice because a search found such worlds, shrank them, and the pre-port
/// resolver answers them identically; a change that makes them splice once would quietly cost the
/// table its only nesting coverage, so the count is asserted.
#[test]
fn nesting_is_witnessed() {
    let mut nests = Vec::new();
    for case in &cases() {
        let splices = answer(case).splices;
        if case.case.starts_with("nest") {
            assert_eq!(splices, 2, "{} must splice twice, it splices {splices}", case.case);
            nests.push(case.case.clone());
        } else {
            assert!(splices <= 1, "{} splices {splices} times, so the nest rows are no longer the nest", case.case);
        }
    }
    assert_eq!(nests, vec!["nest0", "nest1", "nest2", "nest3"]);
}

/// The order is not a sort on position: this sorts each case's set by distance along the push
/// direction (stable, so ties keep the commit order) and names the cases where that is not the
/// order. Measured, not assumed: 20 of the 299 resolvable cases differ (an earlier note claimed
/// only `seam0` did; that was wrong by 19). The list is asserted, so a later lane inherits the
/// measurement instead of the claim.
#[test]
fn position_sort_is_not_the_order() {
    let mut differs = Vec::new();
    for case in &cases() {
        let answer = answer(case);
        if answer.push.is_empty() {
            continue;
        }
        let push_direction = if case.extending { case.facing } else { case.facing.opposite() };
        let step = push_direction.relative_by([0, 0, 0], 1);
        let distance = |p: BlockPos| {
            (p[0] - case.piston[0]) * step[0]
                + (p[1] - case.piston[1]) * step[1]
                + (p[2] - case.piston[2]) * step[2]
        };
        let mut sorted = answer.push.clone();
        sorted.sort_by_key(|p| distance(*p));
        if sorted != answer.push {
            differs.push(case.case.clone());
        }
    }
    assert_eq!(
        differs,
        vec![
            "sticky_chain", "sweep1r", "sweep21r", "sweep31", "sweep40", "sweep44", "sweep55",
            "sweep66", "seam0", "seam1", "seam2", "seam3", "seam4", "seam5", "seam6", "seam7",
            "nest0", "nest1", "nest2", "nest3",
        ],
        "the cases where a position sort is not the commit order"
    );
    assert!(!differs.is_empty(), "a sort on position would then be the order, and `Set` would be a sort");
}

/// One step of `from` along the case's push direction: the cell a `Move` write targets.
fn step_case(case: &Case, from: BlockPos) -> BlockPos {
    let push_direction = if case.extending { case.facing } else { case.facing.opposite() };
    push_direction.relative_by(from, 1)
}

/// The two write passes are the table's order walked backwards, and they are what the rows pin:
/// every resolvable case's `RUNS` give the move order, and the destroy list is its own order. A
/// `Write` sequence that is not exactly (destroy reversed, push reversed) means the code that
/// commits has a third order the table does not hold.
#[test]
fn writes_are_the_two_passes_backwards() {
    let mut cases_with_writes = 0;
    for case in &cases() {
        let answer = answer(case);
        if !answer.verdict {
            continue;
        }
        let mut expected: Vec<Write> = answer
            .destroy
            .iter()
            .rev()
            .map(|&p| Write::Destroy(p))
            .collect();
        for &from in answer.push.iter().rev() {
            expected.push(Write::Move {
                from,
                to: step_case(case, from),
            });
        }
        assert_eq!(answer.writes, expected, "{}: the write order", case.case);
        if !expected.is_empty() {
            cases_with_writes += 1;
        }
    }
    assert_eq!(cases_with_writes, 86, "the cases that commit at least one write");
}

#[test]
#[ignore = "regenerates data/piston.tsv"]
fn emit_rows() {
    for row in rows() {
        println!("{row}");
    }
}
