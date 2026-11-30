//! The memoised spread and a plain depth-first spread must answer the same thing, cell for cell.
//!
//! `compute_spread_directions` reaches `StackSpreadCache` (`fluid_flow.rs`), which memoises the two
//! predicates it is handed in an 11x11 window around the origin (`(dx, dz) in -5..=5`, four bits a
//! cell) and asks them directly outside that window. Memoisation is meant to be transparent: a
//! cache that answers one cell wrongly answers the whole turn wrongly, and no table of states can
//! see it, because both paths read the same state. This is the differential witness for it: one
//! maze read twice, once through the cache, once by the plain `getSlopeDistance` depth-first
//! transcribed from the bytecode range cited in `fluid_flow.rs`, must agree on `(mask, distance)`
//! at every origin, with `can_replace` all-true and with masks that drop the winning side.
//!
//! The mazes are **generated, not data**: a 64-bit LCG (`0x517c_c1b7_2722_0a95`), `MAZES = 40`
//! seeds, 13x13 cells of walls and holes, the centre cleared. Every maze is read from **every** one
//! of its 169 cells as the origin, because the cache is keyed by offset from the origin: shifting
//! the origin is what moves keys in and out of its window. `COMPARED` pins the comparisons made,
//! `OPEN`/`HOLES` pin the generated data and `LIES_CAUGHT` pins how many planted faults the set can
//! see, so any change in the generator shows up as a number rather than as silence.
//!
//! The last two tests are the fault: the cached path is handed the wrong answer about one cell —
//! the shape of a stale key — and the comparison must report it. The `should_panic` twin runs the
//! witness's own comparison on such a cache and is what proves the witness itself bites; if no lie
//! were observable the scan finds none and fails, which is what stops this witness from passing on
//! a wrong cache.

use law::fluid::FlowKind;
use law::fluid_flow::{compute_spread_directions, NO_HOLE};
use law::neighbor::Direction;

/// Cells on a side of a maze.
const SIDE: usize = 13;
/// The maze coordinate `(x, z)` sits at cell `(x + HALF, z + HALF)`.
const HALF: i32 = 6;
/// Pinned: mazes in the generated set.
const MAZES: usize = 40;
/// The kinds a fluid can be: the slope search radius is 4 for water, 2 for slow lava.
const KINDS: [FlowKind; 2] = [FlowKind::Water, FlowKind::Lava { fast: false }];
/// Pinned: `(maze, origin, kind)` comparisons in the all-true pass.
const COMPARED: usize = MAZES * SIDE * SIDE * KINDS.len();
/// Pinned: open cells over the whole generated set (`the_maze_set_is_the_pinned_one`).
const OPEN: usize = 5088;
/// Pinned: holes over the whole generated set.
const HOLES: usize = 311;
/// Pinned: `(maze, origin, kind, mask)` answers whose mask the filter emptied
/// (`a_mask_only_filters_the_sides_the_search_chose`).
const EMPTIED: usize = 28996;
/// Pinned: `(maze, kind, origin, cell, polarity)` planted faults that changed the answer
/// (`a_one_cell_lie_is_caught`).
const LIES_CAUGHT: usize = 2359;

/// The cells read as origins when a lie is planted: the centre, and two off-centre cells so the
/// window is shifted in both axes.
const LIE_ORIGINS: [(i32, i32); 3] = [(0, 0), (2, -3), (-4, 1)];

struct Maze {
    blocked: [[bool; SIDE]; SIDE],
    holes: [[bool; SIDE]; SIDE],
}

impl Maze {
    fn cell(x: i32, z: i32) -> Option<(usize, usize)> {
        let (ix, iz) = (x + HALF, z + HALF);
        let inside = |i: i32| (0..SIDE as i32).contains(&i);
        (inside(ix) && inside(iz)).then(|| (ix as usize, iz as usize))
    }

    fn passable(&self, x: i32, z: i32) -> bool {
        Self::cell(x, z).map_or(false, |(i, j)| !self.blocked[i][j])
    }

    fn hole(&self, x: i32, z: i32) -> bool {
        Self::cell(x, z).map_or(false, |(i, j)| self.holes[i][j])
    }
}

fn mazes() -> Vec<Maze> {
    let mut rng = 0x517c_c1b7_2722_0a95u64;
    (0..MAZES)
        .map(|_| {
            let mut maze = Maze { blocked: [[false; SIDE]; SIDE], holes: [[false; SIDE]; SIDE] };
            for x in 0..SIDE {
                for z in 0..SIDE {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                    if (rng >> 60) < 4 {
                        maze.blocked[x][z] = true;
                    } else if (rng >> 56) & 15 == 0 {
                        maze.holes[x][z] = true;
                    }
                }
            }
            maze.blocked[6][6] = false;
            maze.holes[6][6] = false;
            maze
        })
        .collect()
}

fn origins() -> impl Iterator<Item = (i32, i32)> {
    (-HALF..=HALF).flat_map(|x| (-HALF..=HALF).map(move |z| (x, z)))
}

/// `FlowingFluid.getSlopeDistance 0-150`, unmemoized: the first hole in direction order wins,
/// otherwise the best of the recursions, bounded by the kind's find distance.
fn slope_distance<P, H>(
    kind: FlowKind,
    from: (i32, i32),
    came_from: Direction,
    distance: u8,
    passable: &mut P,
    hole: &mut H,
) -> u16
where
    P: FnMut(i32, i32) -> bool,
    H: FnMut(i32, i32) -> bool,
{
    let mut best = NO_HOLE;
    for dir in Direction::HORIZONTAL {
        if dir == came_from {
            continue;
        }
        let [sx, _, sz] = dir.step();
        let next = (from.0 + sx, from.1 + sz);
        if !passable(next.0, next.1) {
            continue;
        }
        if hole(next.0, next.1) {
            return distance as u16;
        }
        if distance < kind.slope_find_distance() {
            let d = slope_distance(kind, next, dir.opposite(), distance + 1, passable, hole);
            if d < best {
                best = d;
            }
        }
    }
    best
}

/// `FlowingFluid.getSpread 0-231` without the cache: the nearest side wins, ties keep every side at
/// that distance, and `can_replace` is asked only after the minimum is chosen (`@192-207`).
fn plain_spread<P, H, R>(
    kind: FlowKind,
    origin: (i32, i32),
    passable: &mut P,
    hole: &mut H,
    mut can_replace: R,
) -> (u8, u16)
where
    P: FnMut(i32, i32) -> bool,
    H: FnMut(i32, i32) -> bool,
    R: FnMut(Direction) -> bool,
{
    let mut min_dist = NO_HOLE;
    let mut raw_mask = 0u8;
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        let [sx, _, sz] = dir.step();
        let (nx, nz) = (origin.0 + sx, origin.1 + sz);
        if !passable(nx, nz) {
            continue;
        }
        let d = if hole(nx, nz) {
            0
        } else {
            slope_distance(kind, (nx, nz), dir.opposite(), 1, passable, hole)
        };
        if d < min_dist {
            min_dist = d;
            raw_mask = 1 << i;
        } else if d == min_dist {
            raw_mask |= 1 << i;
        }
    }
    let mut final_mask = 0u8;
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        if (raw_mask & (1 << i)) != 0 && can_replace(dir) {
            final_mask |= 1 << i;
        }
    }
    (final_mask, min_dist)
}

fn mask_bit(mask: u8) -> impl Fn(Direction) -> bool {
    move |dir| {
        let i = Direction::HORIZONTAL.iter().position(|d| *d == dir).unwrap();
        (mask & (1 << i)) != 0
    }
}

fn spread_with_cache(maze: &Maze, kind: FlowKind, origin: (i32, i32)) -> (u8, u16) {
    compute_spread_directions(
        kind,
        origin,
        |x, z| maze.passable(x, z),
        |x, z| maze.hole(x, z),
        |_| true,
    )
}

fn spread_without_cache(maze: &Maze, kind: FlowKind, origin: (i32, i32)) -> (u8, u16) {
    plain_spread(
        kind,
        origin,
        &mut |x, z| maze.passable(x, z),
        &mut |x, z| maze.hole(x, z),
        |_| true,
    )
}

/// The cache answer when it holds `value` for the one cell `at`: a stale key, wrong about one cell
/// and right about every other.
fn spread_with_cache_holding(
    maze: &Maze,
    kind: FlowKind,
    origin: (i32, i32),
    at: (i32, i32),
    value: bool,
) -> (u8, u16) {
    compute_spread_directions(
        kind,
        origin,
        |x, z| maze.passable(x, z),
        |x, z| if (x, z) == at { value } else { maze.hole(x, z) },
        |_| true,
    )
}

/// The witness's body: the cached and plain spread must agree at every origin of one maze under one
/// kind. `m` names the maze so a failure says which maze, origin and kind disagreed.
fn compare_at_every_origin(maze: &Maze, m: usize, kind: FlowKind) -> usize {
    let mut compared = 0usize;
    for origin in origins() {
        let memo = spread_with_cache(maze, kind, origin);
        let plain = spread_without_cache(maze, kind, origin);
        assert_eq!(memo, plain, "maze {m}, origin {origin:?}, kind {kind:?}");
        compared += 1;
    }
    compared
}

/// The first planted fault a maze can see: one cell, one polarity, at one of `LIE_ORIGINS`.
fn first_observable_lie(maze: &Maze, kind: FlowKind) -> Option<((i32, i32), bool)> {
    for origin in LIE_ORIGINS {
        let truth = spread_without_cache(maze, kind, origin);
        for (lx, lz) in (-4..=4).flat_map(|x| (-4..=4).map(move |z| (x, z))) {
            for value in [true, false] {
                if spread_with_cache_holding(maze, kind, origin, (lx, lz), value) != truth {
                    return Some(((lx, lz), value));
                }
            }
        }
    }
    None
}

/// The mazes are the pinned generated ones, not an empty or shrunken set.
#[test]
fn the_maze_set_is_the_pinned_one() {
    let mazes = mazes();
    assert_eq!(mazes.len(), MAZES, "maze count");
    let mut open = 0usize;
    let mut holes = 0usize;
    for maze in mazes.iter() {
        for (x, z) in origins() {
            if maze.passable(x, z) {
                open += 1;
            }
            if maze.hole(x, z) {
                holes += 1;
            }
        }
    }
    assert_eq!((open, holes), (OPEN, HOLES), "generated maze data");
}

/// Every origin, every maze, both kinds: the cache must be invisible in the answer.
#[test]
fn memoized_spread_matches_plain_dfs_at_every_origin() {
    let mazes = mazes();
    assert_eq!(mazes.len(), MAZES, "maze count");
    let mut compared = 0usize;
    for (m, maze) in mazes.iter().enumerate() {
        for kind in KINDS {
            compared += compare_at_every_origin(maze, m, kind);
        }
    }
    assert_eq!(compared, COMPARED, "comparisons made");
}

/// `can_replace` is a filter on the sides the search chose, never part of the choice: the distance
/// is the same as with all-true, and nothing outside the mask survives. Dropping the winning side
/// leaves an empty mask while the distance stays, and that must happen somewhere in the set, or the
/// check is vacuous.
#[test]
fn a_mask_only_filters_the_sides_the_search_chose() {
    const MASKS: [u8; 4] = [0b0110, 0b1001, 0b0000, 0b0001];
    let mazes = mazes();
    let mut emptied = 0usize;
    for (m, maze) in mazes.iter().enumerate() {
        for kind in KINDS {
            for origin in origins() {
                let (all_mask, all_dist) = spread_with_cache(maze, kind, origin);
                for mask in MASKS {
                    let filtered = compute_spread_directions(
                        kind,
                        origin,
                        |x, z| maze.passable(x, z),
                        |x, z| maze.hole(x, z),
                        mask_bit(mask),
                    );
                    let reference = plain_spread(
                        kind,
                        origin,
                        &mut |x, z| maze.passable(x, z),
                        &mut |x, z| maze.hole(x, z),
                        mask_bit(mask),
                    );
                    assert_eq!(filtered, reference, "maze {m}, origin {origin:?}, mask {mask:04b}");
                    assert_eq!(filtered.1, all_dist, "the mask moved the distance");
                    assert_eq!(filtered.0 & !mask, 0, "a side outside the mask survived");
                    assert_eq!(filtered.0 & !all_mask, 0, "a side the search did not choose");
                    if filtered.0 == 0 && all_mask != 0 {
                        emptied += 1;
                    }
                }
            }
        }
    }
    assert_eq!(emptied, EMPTIED, "masks the filter emptied");
    assert!(emptied > 0, "no mask ever dropped the winning side: the filter check is vacuous");
}

/// The planted fault, counted: how many one-cell lies this maze set can see. If the answer were
/// insensitive to the cache the count would be zero and this test would fail.
#[test]
fn a_one_cell_lie_is_caught() {
    let mazes = mazes();
    let mut caught = 0usize;
    for maze in mazes.iter() {
        for kind in KINDS {
            for origin in LIE_ORIGINS {
                let truth = spread_without_cache(maze, kind, origin);
                for (lx, lz) in (-4..=4).flat_map(|x| (-4..=4).map(move |z| (x, z))) {
                    for value in [true, false] {
                        if spread_with_cache_holding(maze, kind, origin, (lx, lz), value) != truth {
                            caught += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(caught, LIES_CAUGHT, "one-cell lies that changed the answer");
    assert!(caught > 0, "no one-cell lie was observable: the comparison is blind");
}

/// The twin: the witness's own comparison, run on a cache that holds one wrong cell, must fail.
#[test]
#[should_panic(expected = "maze 0")]
fn the_comparison_fails_on_a_one_cell_lie() {
    let mazes = mazes();
    let ((lx, lz), value) =
        first_observable_lie(&mazes[0], FlowKind::Water).expect("a one-cell lie is observable");
    let key = ((lx, lz), value);
    let mut compared = 0usize;
    for origin in origins() {
        let memo = spread_with_cache_holding(&mazes[0], FlowKind::Water, origin, (lx, lz), value);
        let plain = spread_without_cache(&mazes[0], FlowKind::Water, origin);
        assert_eq!(memo, plain, "maze 0, origin {origin:?}, stale key {key:?}");
        compared += 1;
    }
    unreachable!("a wrong cache cell survived {compared} comparisons");
}
