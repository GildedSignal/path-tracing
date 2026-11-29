//! The plane's witness: one row, one observation, one provenance.
//!
//! Every row states where its numbers come from. `jar:Class.method@offset` is read from
//! `minecraft-26.2-server.jar` (`META-INF/versions/26.2/server-26.2.jar`, class major 69) with a
//! class-file reader kept outside the crate: the citation names the instruction offsets, so a
//! disputed row is re-read, not argued about. `derived:` rows name a file and line of the crate.
//! No row is a guess, and no expected value was taken from running this port.
//!
//! A row's edits are the scene the query stands in: `x,y,z,dampening,emission`, or
//! `box,x0,y0,z0,x1,y1,z1,dampening,emission` for a filled box, joined by `;` — `-` for a world of
//! nothing but sky. A column's top is the scene's own: one above its highest cell with a dampening,
//! `-64` where a column has none (`SkyLightEngine.getLowestSourceY`).

use law::light::{cells_in_ball, distance, Cells, Channel, Optics, Plane, MAX, OPAQUE, RADIUS, READ_RADIUS};
use std::collections::HashMap;

/// A world's bottom: a column with no block is open all the way down.
const FLOOR: i32 = -64;

type Pos = [i32; 3];

/// A scene: the cells an edit changed, and the column tops they imply. A witness's world.
struct Scene {
    cells: HashMap<Pos, Optics>,
    tops: HashMap<(i32, i32), i32>,
}

impl Scene {
    fn of(cells: &[(Pos, Optics)]) -> Self {
        let mut scene = Scene { cells: HashMap::new(), tops: HashMap::new() };
        for (pos, optics) in cells {
            scene.cells.insert(*pos, *optics);
            if optics.blocks_sky() {
                let top = scene.tops.entry((pos[0], pos[2])).or_insert(FLOOR);
                *top = (*top).max(pos[1] + 1);
            }
        }
        scene
    }
}

impl Cells for Scene {
    fn optics(&self, pos: Pos) -> Optics {
        self.cells.get(&pos).copied().unwrap_or(Optics::AIR)
    }

    fn column_top(&self, x: i32, z: i32) -> i32 {
        self.tops.get(&(x, z)).copied().unwrap_or(FLOOR)
    }
}

fn int(s: &str) -> i32 {
    s.parse().unwrap_or_else(|_| panic!("not an int: {s}"))
}

fn pos(s: &str) -> Pos {
    let v: Vec<i32> = s.split(',').map(int).collect();
    assert_eq!(v.len(), 3, "not a cell: {s}");
    [v[0], v[1], v[2]]
}

/// One row's edits: the cells the scene holds, in the row's own order.
fn edits(spec: &str) -> Vec<(Pos, Optics)> {
    if spec == "-" {
        return Vec::new();
    }
    let mut cells = Vec::new();
    for item in spec.split(';') {
        let (filled, body) = match item.strip_prefix("box,") {
            Some(rest) => (true, rest),
            None => (false, item),
        };
        let fields: Vec<i32> = body.split(',').map(int).collect();
        let (bounds, optics) = match (filled, fields.len()) {
            (false, 5) => (None, (fields[3], fields[4])),
            (true, 8) => (Some(&fields[..6]), (fields[6], fields[7])),
            (true, n) => panic!("a box states 8 numbers, not {n}: {item}"),
            (false, n) => panic!("a cell states 5 numbers, not {n}: {item}"),
        };
        let optics = Optics { dampening: optics.0 as u8, emission: optics.1 as u8 };
        match bounds {
            Some(b) => {
                for x in b[0]..=b[3] {
                    for y in b[1]..=b[4] {
                        for z in b[2]..=b[5] {
                            cells.push(([x, y, z], optics));
                        }
                    }
                }
            }
            None => cells.push(([fields[0], fields[1], fields[2]], optics)),
        }
    }
    cells
}

/// The scene a row stands in, and the derivation its query asks for: a reader relights its own cell
/// and the answer is exact, because the ball it reads holds every input.
fn ask(cells: &[(Pos, Optics)], at: Pos) -> Plane<Scene> {
    let mut plane = Plane::new(Scene::of(cells));
    let cost = plane.relight(at);
    assert_eq!(cost.radius, RADIUS);
    assert_eq!(cost.read, 2 * cells_in_ball(READ_RADIUS));
    assert!(cost.cells <= 2 * (cells_in_ball(RADIUS) + cells_in_ball(READ_RADIUS)), "{cost:?}");
    plane
}

/// One row is one observation, and every row must say where it came from.
fn provenance<'a>(row: &[&'a str], line: usize) -> &'a str {
    let last = row.last().copied().unwrap_or("");
    let jar = last.starts_with("jar:") && last.contains('@');
    let derived = last.starts_with("derived:") && last.contains(".rs:");
    assert!(jar || derived, "row {line} states no provenance: {last}");
    last
}

fn rows() -> Vec<(usize, Vec<&'static str>)> {
    include_str!("data/light.tsv")
        .lines()
        .enumerate()
        .filter(|(_, row)| !row.trim().is_empty() && !row.trim_start().starts_with('#'))
        .map(|(line, row)| (line + 1, row.split_whitespace().collect()))
        .collect()
}

/// `Level.getBrightness(LightLayer, pos)`: the sky's and a source's level at one cell.
#[test]
fn light_witness() {
    let mut seen = 0;
    for (line, row) in rows() {
        if row[0] != "LIGHT" {
            continue;
        }
        assert_eq!(row.len(), 6, "row {line}: LIGHT <edits> <qx,qy,qz> <sky> <block> <prov>");
        provenance(&row, line);
        let at = pos(row[2]);
        let plane = ask(&edits(row[1]), at);
        assert_eq!(plane.level(Channel::Sky, at), int(row[3]) as u8, "row {line}: sky at {at:?} in {}", row[1]);
        assert_eq!(plane.level(Channel::Block, at), int(row[4]) as u8, "row {line}: block at {at:?} in {}", row[1]);
        seen += 1;
    }
    assert!(seen > 20, "only {seen} LIGHT rows");
}

/// `LevelReader.getMaxLocalRawBrightness(pos)`: `max(block, sky - skyDarken)`.
#[test]
fn brightness_witness() {
    let mut seen = 0;
    for (line, row) in rows() {
        if row[0] != "BRIGHT" {
            continue;
        }
        assert_eq!(row.len(), 6, "row {line}: BRIGHT <edits> <darken> <qx,qy,qz> <level> <prov>");
        provenance(&row, line);
        let at = pos(row[3]);
        let plane = ask(&edits(row[1]), at);
        assert_eq!(plane.brightness(at, int(row[2])), int(row[4]) as u8, "row {line}: brightness at {at:?}");
        seen += 1;
    }
    assert!(seen > 3, "only {seen} BRIGHT rows");
}

/// The two radii as counts, and the occluding face above every level.
#[test]
fn ball_and_opaque_witness() {
    for (line, row) in rows() {
        provenance(&row, line);
        match row[0] {
            "BALL" => {
                assert_eq!(row.len(), 4, "row {line}: BALL <radius> <cells> <prov>");
                let radius = int(row[1]);
                assert_eq!(cells_in_ball(radius), int(row[2]) as usize, "row {line}: the closed form");
                assert_eq!(law::light::ball([0, 0, 0], radius).len(), int(row[2]) as usize, "row {line}: counted");
            }
            "OPAQUE" => {
                assert_eq!(row.len(), 4, "row {line}: OPAQUE <returned> <max> <prov>");
                assert_eq!(OPAQUE, int(row[1]) as u8, "row {line}: an occluding face returns");
                assert_eq!(MAX, int(row[2]) as u8, "row {line}: the highest level");
                assert!(OPAQUE > MAX && MAX == RADIUS as u8, "row {line}: a face above every level");
            }
            _ => {}
        }
    }
}

/// The certificate, as an observation: two worlds that differ in one cell answer the same outside
/// the ball around it, and the derivation costs the balls whatever the world's extent.
#[test]
fn a_change_moves_nothing_outside_its_ball() {
    let changed: Pos = [2, 64, 3];
    let lamp = ([3, 64, 3], Optics::source(14));
    let mut before_cells = vec![lamp];
    let mut after_cells = Vec::new();
    for x in -8..=8 {
        for z in -8..=8 {
            before_cells.push(([x, 70, z], Optics::opaque()));
            after_cells.push(([x, 70, z], Optics::opaque()));
        }
    }
    after_cells.push((changed, Optics::opaque()));
    let mut before = Plane::new(Scene::of(&before_cells));
    let mut after = Plane::new(Scene::of(&after_cells));

    // Outside the change's ball, the two worlds answer alike; inside it, they must not.
    let mut probes = 0;
    for step in [16, 18, 21, 25, 30, 36] {
        for at in [[changed[0] + step, 64, 3], [changed[0] - step, 64, 3], [2, 64, 3 + step], [2, 64 - step / 2, 3]] {
            if distance(at, changed) <= RADIUS {
                continue;
            }
            before.relight(at);
            after.relight(at);
            for channel in [Channel::Sky, Channel::Block] {
                assert_eq!(before.level(channel, at), after.level(channel, at), "{channel:?} at {at:?} moved");
            }
            probes += 1;
        }
    }
    assert!(probes > 15, "only {probes} probes");
    before.relight(changed);
    after.relight(changed);
    assert_ne!(
        before.level(Channel::Block, changed),
        after.level(Channel::Block, changed),
        "the changed cell must answer differently"
    );

    // The same derivation in a world that is otherwise empty touches the same cells: the diameter is
    // the radius, not the world.
    let lonely = Plane::new(Scene::of(&[])).relight(changed).cells;
    let crowded = Plane::new(Scene::of(&[([100, 64, 100], Optics::source(15))])).relight(changed).cells;
    assert_eq!(lonely, crowded, "a derivation's cost mentions the world's extent");
}
