//! The placement witness: what a click writes, and what a neighbour then says about it.
//!
//! Every row comes from `tests/data/place_shapes.tsv` with its provenance — `jar:` (the method body
//! read out of `server-26.2.jar` with `javap`) or `derived:` (a rule already in this crate). The
//! code here only replays the observation; it asserts nothing the table does not state.

#[path = "support/walk.rs"]
mod walk;

use law::basis::cell::StateId;
use law::interact::{AttachFace, BedPart, BlockId, Direction};
use law::place::*;
use law::{Axis, BlockPos, Vec3};

fn dir(token: &str) -> Direction {
    match token {
        "N" => Direction::North,
        "S" => Direction::South,
        "E" => Direction::East,
        "W" => Direction::West,
        "UP" => Direction::Up,
        "DOWN" => Direction::Down,
        other => panic!("direction {other}"),
    }
}

fn dir_token(direction: Direction) -> &'static str {
    match direction {
        Direction::North => "N",
        Direction::South => "S",
        Direction::East => "E",
        Direction::West => "W",
        Direction::Up => "UP",
        Direction::Down => "DOWN",
    }
}

fn axis_token(axis: Axis) -> &'static str {
    match axis {
        Axis::X => "X",
        Axis::Y => "Y",
        Axis::Z => "Z",
    }
}

fn flag(token: &str) -> bool {
    token == "1"
}

/// A count the row states, or `-1` where the jar owes nothing.
fn absent(token: &str) -> i32 {
    if token == "-" { -1 } else { token.parse().unwrap() }
}

/// A cell as a row spells it: `9 1 9`.
fn pos(text: &str) -> BlockPos {
    let values: Vec<i32> = text.split(' ').map(|value| value.parse().expect("a coordinate")).collect();
    [values[0], values[1], values[2]]
}

fn pos_token(pos: BlockPos) -> String {
    format!("{} {} {}", pos[0], pos[1], pos[2])
}

fn support(token: &str) -> Support {
    match token.split_once(':') {
        Some(("SOLID_BEHIND", facing)) => Support::SolidBehind(dir(facing)),
        Some(("STURDY_ON", connected)) => Support::SturdyOn(dir(connected)),
        None => match token {
            "NOT_EMPTY_BELOW" => Support::NotEmptyBelow,
            "SOLID_BELOW" => Support::SolidBelow,
            "ALWAYS" => Support::Always,
            other => panic!("no support named {other}"),
        },
        Some((kind, _)) => panic!("no support named {kind}"),
    }
}

fn ask(token: &str) -> Ask {
    match token {
        "NOT_EMPTY" => Ask::NotEmpty,
        "SOLID" => Ask::Solid,
        "STURDY" => Ask::Sturdy,
        other => panic!("no ask named {other}"),
    }
}

fn ask_token(ask: Ask) -> &'static str {
    match ask {
        Ask::NotEmpty => "NOT_EMPTY",
        Ask::Solid => "SOLID",
        Ask::Sturdy => "STURDY",
    }
}

/// `AttachFace.getConnectedDirection` (`@0-20`): the cell a face-attached shape is glued to.
fn connected(face: AttachFace, facing: Direction) -> Direction {
    match face {
        AttachFace::Floor => Direction::Up,
        AttachFace::Ceiling => Direction::Down,
        AttachFace::Wall => facing,
    }
}

/// A click on the north face of `[0,64,0]` at its centre, looking along `look`.
fn click(face: Direction, replace: bool, look: Direction, pitch: f32, yaw: f32) -> PlaceContext {
    PlaceContext {
        clicked_pos: [0, 64, 0],
        clicked_face: face,
        click_location: Vec3::new(0.5, 64.5, 0.5),
        replace_clicked: replace,
        is_inside: false,
        is_sneaking: false,
        player_look_direction: Some(look),
        player_pitch_yaw: (pitch, yaw),
        held_block_id: BlockId(0),
        is_client_side: false,
    }
}


/// The observations of the shape a neighbour writes: one row per reading, in the shape every
/// witness keeps — `kind`, the row's provenance, then its own columns. It stands beside the test
/// rather than under `tests/data/` because every row names its own source, `jar:<Class.method@a-b>`.
const ROWS: &str = r##"
# The rows, one per observation of the shape a neighbour writes (26.2).
#
# PROVENANCE, second field.
#   jar:<Class.method@bytecode-offset> — read with `javap -p -c -constants` from
#       D:/path-tracing-lab/server/versions/26.2/server-26.2.jar; no harness ran, so the offset is
#       where the constant or the body sits in that jar.
#   derived:<file:line> — a rule already in this crate.
#
# A direction is `N`, `S`, `E`, `W`, `UP`, `DOWN`; `-` is nothing. A flag is `1` or `0`.
#
# PIPELINE prov order want    the six asks arrive in `order`, each handed the answer before it; the
#                             fake update adds the neighbour's ordinal, so six one-based adds fold to
#                             the last answer.
# SUPPORT  prov support cell ask answer want
#                             the cell a survive test reads and the question it asks; `answer` is
#                             what the world says, `want` whether the shape survives.
# ROTATION prov degrees segment          STANDING prov yaw rotation    SKULL prov yaw rotation
# ROT_DEGREES prov segment degrees
# WALL_FACING prov pitch yaw face replace solid_cell want
#                             the world has one solid cell (`solid_cell`); the scan takes the first
#                             horizontal look direction whose sign would hang on it, `FACING` turned
#                             back, and `want` is that `FACING`.
# WALL_TORCH prov pitch yaw face replace sturdy_cell want
#                             the torch's wall: the first horizontal look direction whose wall — the
#                             cell on `FACING.getOpposite()` — is sturdy, and `want` is the `FACING`
#                             it lands on.
# TORCH prov pitch yaw face replace floor wall want
#                             the one torch item: `floor` is whether the cell below would hold a
#                             standing torch, `wall` the wall state the scan found (`-` for none),
#                             and `want` is `FLOOR`, `WALL:<facing>` or `-`.
# TORCH_CLICK prov pitch yaw hit face replace sturdy_cell want_pos want
#                             the same item from the click alone: `hit` and `face` are the ray's
#                             strike, `sturdy_cell` the one cell any support read answers yes for
#                             (`-` for none), `want_pos` the cell the torch lands in and `want` its
#                             state, or `-` for both when the click places nothing.
# BED_PLACE prov look replace head_replaceable head_in_border want
#                             a bed's foot: `want` is the `FACING` it keeps, or `-` when the head's
#                             cell refuses.
# BED_HEAD prov facing x y z flags      the head `setPlacedBy` writes and the flags it uses.
# SKULL_FACING prov pitch yaw face replace solid_cell want
#                             as above, but the skull is glued to any cell that is not replaceable,
#                             which is the one solid cell here.
# CONNECT prov exception sturdy kind want
# SAME_FENCE prov fence wooden own_wooden want            BARS prov bars wall want
# FACE_ATTACHED prov pitch yaw face replace sturdy_cell want
#                             the world has one sturdy cell (`sturdy_cell`); `want` is the first
#                             `FACE:FACING` the scan finds whose connected side is that cell.
# WORKSTATION prov look facing             PILLAR prov face axis
# END_ROD prov face before_is_rod before_facing facing
# COMPOST_TAKES prov level in_table want
# COMPOST_ADD prov level chance draw next schedule
# COMPOST_ON_PLACE prov level schedule     COMPOST_TICK prov level ready     LIGHT prov level next
#
# The rows below, family by family.

# The placement pipeline: the jar's six-neighbour order, and the fold.
PIPELINE	jar:Block.updateFromNeighbourShapes@11-80	W,E,N,S,DOWN,UP	21

# canSurvive, one row per reading: the cell and the question.
SUPPORT	jar:CarpetBlock.canSurvive@0-18	NOT_EMPTY_BELOW	DOWN	NOT_EMPTY	1	1
SUPPORT	jar:CarpetBlock.canSurvive@0-18	NOT_EMPTY_BELOW	DOWN	NOT_EMPTY	0	0
SUPPORT	jar:StandingSignBlock.canSurvive@0-13	SOLID_BELOW	DOWN	SOLID	1	1
SUPPORT	jar:StandingSignBlock.canSurvive@0-13	SOLID_BELOW	DOWN	SOLID	0	0
SUPPORT	jar:BannerBlock.canSurvive@0-13	SOLID_BELOW	DOWN	SOLID	1	1
SUPPORT	jar:WallSignBlock.canSurvive@0-26	SOLID_BEHIND:N	S	SOLID	1	1
SUPPORT	jar:WallSignBlock.canSurvive@0-26	SOLID_BEHIND:N	S	SOLID	0	0
SUPPORT	jar:WallBannerBlock.canSurvive@0-26	SOLID_BEHIND:W	E	SOLID	1	1
SUPPORT	jar:FaceAttachedHorizontalDirectionalBlock.canAttach@0-22	STURDY_ON:DOWN	DOWN	STURDY	1	1
SUPPORT	jar:FaceAttachedHorizontalDirectionalBlock.canAttach@0-22	STURDY_ON:DOWN	DOWN	STURDY	0	0
SUPPORT	jar:GrindstoneBlock.canSurvive@0-1	ALWAYS	-	-	-	1
SUPPORT	jar:BlockBehaviour.canSurvive@0-1	ALWAYS	-	-	-	1
SUPPORT	jar:BaseTorchBlock.canSurvive@0-11	STURDY_ON:DOWN	DOWN	STURDY	1	1
SUPPORT	jar:BaseTorchBlock.canSurvive@0-11	STURDY_ON:DOWN	DOWN	STURDY	0	0
SUPPORT	jar:WallTorchBlock.canSurvive@0-15	STURDY_ON:E	E	STURDY	1	1
SUPPORT	jar:WallTorchBlock.canSurvive@0-15	STURDY_ON:E	E	STURDY	0	0

# The sixteen-way angle: convertToSegment(float) and convertToDegrees(int).
ROTATION	jar:RotationSegment.convertToSegment@0-7	0	0
ROTATION	jar:RotationSegment.convertToSegment@0-7	180	8
ROTATION	jar:RotationSegment.convertToSegment@0-7	360	0
ROTATION	jar:RotationSegment.convertToSegment@0-7	-90	12
ROTATION	jar:RotationSegment.convertToSegment@0-7	-135	10
ROTATION	jar:RotationSegment.convertToSegment@0-7	210	9
ROTATION	jar:RotationSegment.convertToSegment@0-7	280	12
ROTATION	jar:RotationSegment.convertToSegment@0-7	380	1
ROT_DEGREES	jar:RotationSegment.convertToDegrees@0-7	0	0
ROT_DEGREES	jar:RotationSegment.convertToDegrees@0-7	1	22.5
ROT_DEGREES	jar:RotationSegment.convertToDegrees@0-7	4	90
ROT_DEGREES	jar:RotationSegment.convertToDegrees@0-7	8	-180
ROT_DEGREES	jar:RotationSegment.convertToDegrees@0-7	12	-90
ROT_DEGREES	jar:RotationSegment.convertToDegrees@0-7	15	-22.5

# A standing sign or banner turns half around; a skull does not.
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	0	8
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	90	12
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	-90	4
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	45	10
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	180	0
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	30	9
STANDING	jar:StandingSignBlock.getStateForPlacement@12-54	200	1
STANDING	jar:UseOnContext.getRotation@0-18	-	8
SKULL	jar:SkullBlock.getStateForPlacement@5-24	0	0
SKULL	jar:SkullBlock.getStateForPlacement@5-24	90	4
SKULL	jar:SkullBlock.getStateForPlacement@5-24	-90	12
SKULL	jar:SkullBlock.getStateForPlacement@5-24	180	8
SKULL	jar:SkullBlock.getStateForPlacement@5-24	30	1
SKULL	jar:SkullBlock.getStateForPlacement@5-24	200	9
SKULL	jar:SkullBlock.getStateForPlacement@5-24	-135	10
SKULL	jar:UseOnContext.getRotation@0-18	-	0

# The wall families' scan: looking north at eye height, the look offers N, W, D, U, E, S; a click
# that replaces nothing offers the clicked face's opposite first.
WALL_FACING	jar:WallSignBlock.getStateForPlacement@29-133	0	180	N	1	S	N
WALL_FACING	jar:WallSignBlock.getStateForPlacement@29-133	0	180	N	1	N	S
WALL_FACING	jar:WallSignBlock.getStateForPlacement@29-133	0	180	N	1	W	E
WALL_FACING	jar:WallSignBlock.getStateForPlacement@29-133	0	180	N	1	-	-
WALL_FACING	jar:WallBannerBlock.getStateForPlacement@34-101	0	180	N	0	S	N
WALL_FACING	jar:WallBannerBlock.getStateForPlacement@34-101	0	180	N	0	W	E
SKULL_FACING	jar:WallSkullBlock.getStateForPlacement@49-112	0	180	N	1	S	N
SKULL_FACING	jar:WallSkullBlock.getStateForPlacement@49-112	0	180	N	1	N	S
SKULL_FACING	jar:WallSkullBlock.getStateForPlacement@49-112	0	180	N	1	-	-
SKULL_FACING	jar:WallSkullBlock.getStateForPlacement@49-112	0	180	N	0	N	S

# A torch's wall: the scan asks the first horizontal look direction whose wall holds, and the state
# it lands on looks away from that wall. The clicked face's opposite comes first, so a click on a
# north face offers south before the look's own order does.
WALL_TORCH	jar:WallTorchBlock.getStateForPlacement@0-101	0	180	N	0	S	N
WALL_TORCH	jar:WallTorchBlock.getStateForPlacement@0-101	0	180	N	0	N	S
WALL_TORCH	jar:WallTorchBlock.getStateForPlacement@0-101	0	0	N	0	E	W
WALL_TORCH	jar:WallTorchBlock.getStateForPlacement@0-101	0	0	N	0	-	-
WALL_TORCH	jar:WallTorchBlock.getStateForPlacement@0-101	0	0	N	0	UP	-

# One torch item, two blocks: the floor state is asked only on the look along the item's own
# attachment axis — `DOWN`, `Items`' `TORCH` row (`lambda$static$14`), because a torch stands while
# the look goes down at a floor — and the wall state is the scan's one answer, so a click with no
# wall behind it falls to the floor, a look that offers the axis first takes the floor even with a
# wall found, and a look that offers `UP` — the axis turned around, the direction the item refuses —
# hangs the wall torch instead.
TORCH	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	-90	N	1	1	-	FLOOR
TORCH	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	-90	N	1	0	-	-
TORCH	jar:StandingAndWallBlockItem.getPlacementState@0-144	-90	0	N	1	1	N	WALL:N
TORCH	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	180	N	0	1	N	WALL:N
TORCH	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	180	N	0	1	-	FLOOR
TORCH	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	180	N	0	0	-	-

# The click a scenario plays: `use_on <x> <y> <z> <face> main` gives the cell the ray struck and the
# side it struck, and the torch lands in `hit.relative(face)` — never in the cell the harness's
# context happened to carry, so a row that names both proves the entry derives its own.
TORCH_CLICK	jar:StandingAndWallBlockItem.getPlacementState@0-144	30	90	9 0 9	UP	0	9 0 9	9 1 9	FLOOR
TORCH_CLICK	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	0	9 0 9	E	0	9 0 9	10 0 9	WALL:E
TORCH_CLICK	jar:StandingAndWallBlockItem.getPlacementState@0-144	0	0	9 0 9	E	0	-	-	-
TORCH_CLICK	jar:StandingAndWallBlockItem.getPlacementState@0-144	-90	0	0 0 0	N	1	0 0 0	0 0 -1	WALL:N

# A bed's foot keeps the look and is refused when the head's own cell will not take it; the head is
# then written one cell along the facing, with the same flags a door's upper half is.
BED_PLACE	jar:BedBlock.getStateForPlacement@0-66	S	0	1	1	S
BED_PLACE	jar:BedBlock.getStateForPlacement@0-66	S	0	0	1	-
BED_PLACE	jar:BedBlock.getStateForPlacement@0-66	S	0	1	0	-
BED_PLACE	jar:BedBlock.getStateForPlacement@0-66	W	0	1	1	W
BED_HEAD	jar:BedBlock.setPlacedBy@0-47	N	0	64	-1	3
BED_HEAD	jar:BedBlock.setPlacedBy@0-47	W	-1	64	0	3

# The seven states a connector does not hold by being solid (Block.isExceptionForConnection), then
# the connector rule itself: a sturdy neighbour unless it is one of the seven, or its own kind.
EXCEPTION	jar:Block.isExceptionForConnection@0-75	0	0	0	0	0	0	0	0
EXCEPTION	jar:Block.isExceptionForConnection@0-75	1	0	0	0	0	0	0	1
EXCEPTION	jar:Block.isExceptionForConnection@0-75	0	0	0	0	0	0	1	1
CONNECT	jar:FenceBlock.connectsTo@0-62	0	1	0	1
CONNECT	jar:FenceBlock.connectsTo@0-62	1	1	0	0
CONNECT	jar:FenceBlock.connectsTo@0-62	1	0	1	1
CONNECT	jar:FenceBlock.connectsTo@0-62	0	0	0	0
CONNECT	jar:IronBarsBlock.attachsTo@0-36	1	1	1	1
SAME_FENCE	jar:FenceBlock.isSameFence@0-35	1	1	1	1
SAME_FENCE	jar:FenceBlock.isSameFence@0-35	1	0	1	0
SAME_FENCE	jar:FenceBlock.isSameFence@0-35	1	0	0	1
SAME_FENCE	jar:FenceBlock.isSameFence@0-35	0	1	1	0
BARS	jar:IronBarsBlock.attachsTo@11-28	0	0	0
BARS	jar:IronBarsBlock.attachsTo@11-28	1	0	1
BARS	jar:IronBarsBlock.attachsTo@11-28	0	1	1

# A face-attached shape: the scan skips the walls it cannot reach before the floor it can.
FACE_ATTACHED	jar:FaceAttachedHorizontalDirectionalBlock.getStateForPlacement@0-139	0	180	N	1	UP	FLOOR:N
FACE_ATTACHED	jar:FaceAttachedHorizontalDirectionalBlock.getStateForPlacement@0-139	0	180	N	1	S	WALL:S
FACE_ATTACHED	jar:FaceAttachedHorizontalDirectionalBlock.getStateForPlacement@0-139	0	180	N	1	E	WALL:E
FACE_ATTACHED	jar:FaceAttachedHorizontalDirectionalBlock.getStateForPlacement@0-139	0	180	N	1	-	-
FACE_ATTACHED	jar:FaceAttachedHorizontalDirectionalBlock.getStateForPlacement@0-139	90	180	N	1	UP	FLOOR:N
FACE_ATTACHED	jar:FaceAttachedHorizontalDirectionalBlock.getStateForPlacement@0-139	0	180	N	0	N	WALL:N

# The menu-only workstations face the player; a pillar takes the clicked face's axis; a rod
# continues the rod behind it.
WORKSTATION	jar:LoomBlock.getStateForPlacement@7-14	N	S
WORKSTATION	jar:StonecutterBlock.getStateForPlacement@7-14	S	N
WORKSTATION	jar:LoomBlock.getStateForPlacement@7-14	E	W
PILLAR	jar:RotatedPillarBlock.getStateForPlacement@0-20	UP	Y
PILLAR	jar:RotatedPillarBlock.getStateForPlacement@0-20	DOWN	Y
PILLAR	jar:RotatedPillarBlock.getStateForPlacement@0-20	N	Z
PILLAR	jar:ChainBlock.getStateForPlacement@20-38	E	X
END_ROD	jar:EndRodBlock.getStateForPlacement@27-75	UP	0	N	UP
END_ROD	jar:EndRodBlock.getStateForPlacement@27-75	UP	1	UP	DOWN
END_ROD	jar:EndRodBlock.getStateForPlacement@27-75	UP	1	DOWN	UP
END_ROD	jar:EndRodBlock.getStateForPlacement@27-75	E	0	E	E

# The composter shell: what goes in, the draw that raises the level, and the ready tick.
COMPOST_TAKES	jar:ComposterBlock.insertItem@0-57	3	1	1
COMPOST_TAKES	jar:ComposterBlock.insertItem@0-57	7	1	0
COMPOST_TAKES	jar:ComposterBlock.insertItem@0-57	3	0	0
COMPOST_ADD	jar:ComposterBlock.addItem@0-133	3	0.5	0.25	4	-
COMPOST_ADD	jar:ComposterBlock.addItem@0-133	6	1.0	0.0	7	20
COMPOST_ADD	jar:ComposterBlock.addItem@0-133	3	0.5	0.75	3	-
COMPOST_ADD	jar:ComposterBlock.addItem@0-133	0	0.0	0.0	0	-
COMPOST_ADD	jar:ComposterBlock.addItem@0-133	0	0.3	0.1	1	-
COMPOST_ON_PLACE	jar:ComposterBlock.onPlace@0-26	7	20
COMPOST_ON_PLACE	jar:ComposterBlock.onPlace@0-26	3	-
COMPOST_ON_PLACE	jar:ComposterBlock.onPlace@0-26	8	-
COMPOST_TICK	jar:ComposterBlock.tick@0-46	7	8
COMPOST_TICK	jar:ComposterBlock.tick@0-46	3	-
COMPOST_TICK	jar:ComposterBlock.tick@0-46	8	-

# Admin, structural, no world law: the light's level, cycled by a game-master's click.
LIGHT	jar:LightBlock.useWithoutItem@15-31	15	0
LIGHT	jar:LightBlock.useWithoutItem@15-31	14	15
LIGHT	jar:LightBlock.useWithoutItem@15-31	0	1
"##;

#[test]
fn place_shapes_are_what_a_neighbour_writes() {
    let mut count = 0usize;
    let table = walk::Table::kinds("place_witness.rs", ROWS)
        .names(&["kind", "provenance", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    for row in table.rows() {
        let f = row.fields();
        let (kind, provenance) = (row.text("kind"), row.text("provenance"));
        let at = format!("{row} {kind} {provenance}");
        assert!(
            provenance.starts_with("jar:") || provenance.starts_with("derived:"),
            "{at}: a row states its provenance"
        );
        count += 1;
        match kind {
            // The six asks, in the jar's order, each handed the answer before it.
            "PIPELINE" => {
                let order: Vec<&str> = f[2].split(',').collect();
                let mut asked: Vec<String> = Vec::new();
                let mut handed: Vec<u16> = Vec::new();
                let end = update_from_neighbour_shapes(
                    StateId(0),
                    |direction| StateId(direction as u16 + 1),
                    |state, direction, neighbour| {
                        asked.push(dir_token(direction).to_string());
                        handed.push(state.0);
                        StateId(state.0 + neighbour.0)
                    },
                );
                assert_eq!(asked, order, "{at}: the order the six asks arrive in");
                // The fold: an ask is handed the sum of the neighbour states before it, never the
                // state the placement started from.
                let (mut running, mut prefix) = (0u16, Vec::new());
                for token in &order {
                    prefix.push(running);
                    running += dir(token) as u16 + 1;
                }
                assert_eq!(handed, prefix, "{at}: each ask hands the last answer");
                assert_eq!(end.0 as i32, f[3].parse::<i32>().unwrap(), "{at}: the state it keeps");
            }
            "SUPPORT" => {
                let read = support(f[2]);
                assert_eq!(read.read_from().map(dir_token).unwrap_or("-"), f[3], "{at}: the cell read");
                assert_eq!(read.ask().map(ask_token).unwrap_or("-"), f[4], "{at}: the question asked");
                let answer = flag(f[5]);
                let mut asked = 0usize;
                let survives = can_survive(read, |cell, what| {
                    asked += 1;
                    assert_eq!(dir_token(cell), f[3], "{at}: the cell the world answers on");
                    assert_eq!(ask_token(what), f[4], "{at}: the question the world answers");
                    answer
                });
                assert_eq!(survives, flag(f[6]), "{at}: whether the shape survives");
                assert_eq!(asked, f[5].len() - f[5].chars().filter(|c| *c == '-').count(), "{at}: one read");
            }
            "ROTATION" => {
                let degrees: f32 = f[2].parse().unwrap();
                assert_eq!(rotation_segment(degrees), f[3].parse::<u8>().unwrap(), "{at}: segment of {degrees}");
            }
            "ROT_DEGREES" => {
                let segment: u8 = f[2].parse().unwrap();
                assert_eq!(rotation_degrees(segment), f[3].parse::<f32>().unwrap(), "{at}: degrees of {segment}");
            }
            "STANDING" | "SKULL" => {
                let yaw = if f[2] == "-" { None } else { Some(f[2].parse::<f32>().unwrap()) };
                let got = if kind == "STANDING" { standing_rotation(yaw) } else { skull_rotation(yaw) };
                assert_eq!(got, f[3].parse::<u8>().unwrap(), "{at}: the rotation a {kind} takes");
            }
            "WALL_FACING" | "SKULL_FACING" => {
                let (pitch, yaw) = (f[2].parse::<f32>().unwrap(), f[3].parse::<f32>().unwrap());
                let ctx = click(dir(f[4]), flag(f[5]), Direction::North, pitch, yaw);
                let solid = if f[6] == "-" { None } else { Some(dir(f[6])) };
                let got = if kind == "WALL_FACING" {
                    against_wall_facing(&ctx, |facing| solid == Some(facing.opposite()))
                } else {
                    wall_skull_facing(&ctx, |neighbour| solid != Some(neighbour))
                };
                assert_eq!(got.map(dir_token).unwrap_or("-"), f[7], "{at}: the facing the scan lands on");
            }
            "WALL_TORCH" => {
                let (pitch, yaw) = (f[2].parse::<f32>().unwrap(), f[3].parse::<f32>().unwrap());
                let ctx = click(dir(f[4]), flag(f[5]), Direction::North, pitch, yaw);
                let wall = if f[6] == "-" { None } else { Some(dir(f[6]).relative(ctx.clicked_pos)) };
                let got = wall_torch_facing(&ctx, |cell, facing| {
                    assert_eq!(facing.opposite().relative(ctx.clicked_pos), cell, "{at}: the cell a torch asks about");
                    wall == Some(cell)
                });
                assert_eq!(got.map(dir_token).unwrap_or("-"), f[7], "{at}: the facing a wall torch takes");
            }
            "TORCH" => {
                let (pitch, yaw) = (f[2].parse::<f32>().unwrap(), f[3].parse::<f32>().unwrap());
                let ctx = click(dir(f[4]), flag(f[5]), Direction::North, pitch, yaw);
                let wall = if f[7] == "-" { None } else { Some(dir(f[7])) };
                let got = torch_get_state_for_placement(&ctx, TORCH_ATTACHMENT, flag(f[6]), wall);
                let shown = match got {
                    None => "-".to_string(),
                    Some(TorchPlacement::Floor) => "FLOOR".to_string(),
                    Some(TorchPlacement::Wall(facing)) => format!("WALL:{}", dir_token(facing)),
                };
                assert_eq!(shown, f[8], "{at}: the one state a torch item places");
            }
            "TORCH_CLICK" => {
                let (pitch, yaw) = (f[2].parse::<f32>().unwrap(), f[3].parse::<f32>().unwrap());
                let hit = pos(f[4]);
                let sturdy = if f[7] == "-" { None } else { Some(pos(f[7])) };
                // The harness's context carries a cell of its own; the entry must derive the torch's
                // cell from the strike, so a row that names both is a row about the derivation.
                let ctx = click(Direction::North, flag(f[6]), Direction::North, pitch, yaw);
                let got = torch_place(&ctx, hit, dir(f[5]), |cell, _face| sturdy == Some(cell));
                let (written, shown) = match got {
                    None => ("-".to_string(), "-".to_string()),
                    Some(TorchPlaceState { pos, placement }) => (
                        pos_token(pos),
                        match placement {
                            TorchPlacement::Floor => "FLOOR".to_string(),
                            TorchPlacement::Wall(facing) => format!("WALL:{}", dir_token(facing)),
                        },
                    ),
                };
                assert_eq!(written, f[8], "{at}: the cell the one torch item writes");
                assert_eq!(shown, f[9], "{at}: the state it writes there");
            }
            "BED_PLACE" => {
                let ctx = click(Direction::North, flag(f[3]), dir(f[2]), 0.0, 0.0);
                let got = bed_get_state_for_placement(&ctx, flag(f[4]), flag(f[5]));
                assert_eq!(got.map(|bed| dir_token(bed.facing)).unwrap_or("-"), f[6], "{at}: the foot a bed keeps");
                if let Some(bed) = got {
                    assert_eq!(bed.part, BedPart::Foot, "{at}: the cell the item lands on is the foot");
                    assert!(!bed.occupied, "{at}: a bed is placed unoccupied");
                }
            }
            "BED_HEAD" => {
                let foot = BedPlaceState { facing: dir(f[2]), part: BedPart::Foot, occupied: false };
                let (head, state, flags) = bed_set_placed_by(foot, [0, 64, 0]);
                let want: [i32; 3] = [f[3].parse().unwrap(), f[4].parse().unwrap(), f[5].parse().unwrap()];
                assert_eq!(head, want, "{at}: the cell the head lands on");
                assert_eq!(state.part, BedPart::Head, "{at}: the head's part");
                assert_eq!(state.facing, foot.facing, "{at}: the head keeps the foot's facing");
                assert_eq!(flags, f[6].parse::<u8>().unwrap(), "{at}: the flags it writes with");
            }
            "EXCEPTION" => {
                let flags = ConnectionException {
                    leaves: flag(f[2]),
                    barrier: flag(f[3]),
                    carved_pumpkin: flag(f[4]),
                    jack_o_lantern: flag(f[5]),
                    melon: flag(f[6]),
                    pumpkin: flag(f[7]),
                    shulker_box: flag(f[8]),
                };
                assert_eq!(flags.holds(), flag(f[9]), "{at}: whether a connector refuses it");
            }
            "CONNECT" => {
                let got = connects_to(flag(f[2]), flag(f[3]), flag(f[4]));
                assert_eq!(got, flag(f[5]), "{at}: whether it holds");
            }
            "SAME_FENCE" => {
                let got = same_fence(flag(f[2]), flag(f[3]), flag(f[4]));
                assert_eq!(got, flag(f[5]), "{at}: whether the fences are the same kind");
            }
            "BARS" => {
                let got = bars_attach(flag(f[2]), flag(f[3]));
                assert_eq!(got, flag(f[4]), "{at}: whether the bars hold");
            }
            "FACE_ATTACHED" => {
                let (pitch, yaw) = (f[2].parse::<f32>().unwrap(), f[3].parse::<f32>().unwrap());
                let ctx = click(dir(f[4]), flag(f[5]), Direction::North, pitch, yaw);
                let sturdy = if f[6] == "-" { None } else { Some(dir(f[6])) };
                let got = face_attached_get_state(&ctx, |face, facing| sturdy == Some(connected(face, facing)));
                let shown = match got {
                    None => "-".to_string(),
                    Some((face, facing)) => {
                        let word = match face {
                            AttachFace::Floor => "FLOOR",
                            AttachFace::Ceiling => "CEILING",
                            AttachFace::Wall => "WALL",
                        };
                        format!("{word}:{}", dir_token(facing))
                    }
                };
                assert_eq!(shown, f[7], "{at}: the face and facing it lands on");
            }
            "WORKSTATION" => {
                let ctx = click(Direction::North, false, dir(f[2]), 0.0, 180.0);
                assert_eq!(dir_token(workstation_facing(&ctx)), f[3], "{at}: the facing a workstation takes");
            }
            "PILLAR" => {
                assert_eq!(axis_token(pillar_axis(dir(f[2]))), f[3], "{at}: the axis it takes");
            }
            "END_ROD" => {
                let got = end_rod_facing(dir(f[2]), flag(f[3]), dir(f[4]));
                assert_eq!(dir_token(got), f[5], "{at}: the facing a rod takes");
            }
            "COMPOST_TAKES" => {
                let got = composter_takes(f[2].parse().unwrap(), flag(f[3]));
                assert_eq!(got, flag(f[4]), "{at}: whether an item goes in");
            }
            "COMPOST_ADD" => {
                let (next, schedule) = composter_add_item(
                    f[2].parse().unwrap(),
                    f[3].parse().unwrap(),
                    f[4].parse().unwrap(),
                );
                assert_eq!(next, f[5].parse::<u8>().unwrap(), "{at}: the level after the draw");
                assert_eq!(schedule.map(|t| t as i32).unwrap_or(-1), absent(f[6]), "{at}: the tick it owes");
            }
            "COMPOST_ON_PLACE" => {
                let got = composter_on_place(f[2].parse().unwrap());
                assert_eq!(got.map(|t| t as i32).unwrap_or(-1), absent(f[3]), "{at}: the tick it owes");
            }
            "COMPOST_TICK" => {
                let got = composter_tick(f[2].parse().unwrap());
                assert_eq!(got.map(|l| l as i32).unwrap_or(-1), absent(f[3]), "{at}: the level it becomes");
            }
            "LIGHT" => {
                assert_eq!(light_level_cycle(f[2].parse().unwrap()), f[3].parse::<u8>().unwrap(), "{at}: the next level");
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(count, 127, "every row of the table is an observation");
}
