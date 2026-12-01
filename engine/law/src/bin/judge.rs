//! The judge: the law plays a scenario that nature already played, and says where it first parts.
//!
//! usage: `judge <scenario.txt> <nature.trace> [--print]`
//!
//! Nature's trace comes from `oracles/nature/run.sh` (the 26.2 server, driven in lockstep). The
//! law plays the same scenario on `sim::SimWorld` and writes the same lines; the two are compared
//! stream by stream: the cells by `(tick, cell)`, each entity by its type and the order it
//! appeared in among its type. The verdict names the first tick and field each stream parts at,
//! or `PASS`. A scenario the law cannot express (an op or an entity it has no row for) is
//! `REFUSED` with the reason: never skipped, never guessed.

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;

use law::basis::cell::{lookup, StateId};
use law::sim::SimWorld;
use law::{BlockPos, BoxWorld, Vec3};

struct Scenario {
    name: String,
    box_lo: BlockPos,
    box_hi: BlockPos,
    ticks: i64,
    seed: i64,
    /// The level the scenario plays in (`dim`), the overworld when it names none.
    dim: String,
    /// The End's own fight at the real main island (`arena`), which the law has no machinery for.
    arena: bool,
    build: Vec<Vec<String>>,
    at: BTreeMap<i64, Vec<Vec<String>>>,
}

fn parse_scenario(path: &str) -> Scenario {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().into_owned();
    let mut s = Scenario {
        name, box_lo: [0; 3], box_hi: [0; 3], ticks: 0, seed: 0,
        dim: "overworld".to_owned(), arena: false, build: vec![], at: BTreeMap::new(),
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let w: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        let n = |i: usize| w[i].parse::<i32>().unwrap();
        match w[0].as_str() {
            "box" => {
                s.box_lo = [n(1), n(2), n(3)];
                s.box_hi = [n(4), n(5), n(6)];
            }
            "ticks" => s.ticks = w[1].parse().unwrap(),
            "seed" => s.seed = w[1].parse().unwrap(),
            "dim" => s.dim = w[1].clone(),
            "arena" => s.arena = true,
            "at" => s.at.entry(w[1].parse().unwrap()).or_default().push(w[2..].to_vec()),
            _ => s.build.push(w),
        }
    }
    s
}

/// `minecraft:water[level=0]` → the law's state, or the reason it has none.
fn state(text: &str) -> Result<StateId, String> {
    let (name, props) = match text.split_once('[') {
        Some((n, rest)) => (n, rest.trim_end_matches(']')),
        None => (text, ""),
    };
    let name = if name.contains(':') { name.to_owned() } else { format!("minecraft:{name}") };
    let kv: Vec<(&str, &str)> = props.split(',').filter(|p| !p.is_empty()).filter_map(|p| p.split_once('=')).collect();
    lookup(&name, |p| kv.iter().find(|(k, _)| *k == p).map(|(_, v)| *v))
}

fn hex(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

/// The levels a scenario can name. The law plays the overworld's; a nether or an end scenario it plays as the
/// box the scenario builds, without the overworld's flat preset under it.
#[derive(Clone, Copy, PartialEq)]
enum Dim {
    Overworld,
    Nether,
    End,
}

/// The jar's flat preset under every scenario: bedrock, two dirt, grass.
fn flat(world: &mut SimWorld<'_, BoxWorld>, lo: BlockPos, hi: BlockPos) -> Result<(), String> {
    let layers = [(-64, "minecraft:bedrock"), (-63, "minecraft:dirt"), (-62, "minecraft:dirt"), (-61, "minecraft:grass_block[snowy=false]")];
    for (y, s) in layers {
        let id = state(s)?;
        for x in lo[0] - 16..=hi[0] + 16 {
            for z in lo[2] - 16..=hi[2] + 16 {
                world.set_cell_raw([x, y, z], id);
            }
        }
    }
    Ok(())
}

/// An entity the law holds, by the vector it lives in.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Falling(usize),
    Living(usize),
    Boat(usize),
    Pearl(usize),
    Item(usize),
    /// A mob on the world's mob column: the body the goal selector drives, drawing from its own
    /// random (`mob::Mob`), not a plain living body.
    Mob(u32),
}

struct Law<'a> {
    world: SimWorld<'a, BoxWorld>,
    entities: Vec<(&'static str, Held)>,
    falling_seen: usize,
    items_seen: usize,
    /// Nature's origin for this scenario: the law plays at the same absolute coordinates, because
    /// the float grid a body moves on depends on where it is.
    ox: i32,
    oz: i32,
}

impl<'a> Law<'a> {
    fn op(&mut self, w: &[String], flags: i32) -> Result<(), String> {
        let n = |i: usize| w[i].parse::<i32>().map_err(|e| format!("{}: {e}", w[i]));
        let f = |i: usize| w[i].parse::<f64>().map_err(|e| format!("{}: {e}", w[i]));
        match w[0].as_str() {
            "set" => {
                let id = state(&w[4])?;
                self.put([n(1)? + self.ox, n(2)?, n(3)? + self.oz], id, flags);
            }
            "fill" => {
                let id = state(&w[7])?;
                for x in n(1)?..=n(4)? {
                    for y in n(2)?..=n(5)? {
                        for z in n(3)?..=n(6)? {
                            self.put([x + self.ox, y, z + self.oz], id, flags);
                        }
                    }
                }
            }
            "summon" => {
                let kind = w[1].trim_start_matches("minecraft:");
                let at = Vec3::new(f(2)? + self.ox as f64, f(3)?, f(4)? + self.oz as f64);
                let motion = Vec3::new(f(5)?, f(6)?, f(7)?);
                let yaw = if w.len() > 8 { w[8].parse::<f32>().map_err(|e| e.to_string())? } else { 0.0 };
                if kind.ends_with("_boat") || kind.ends_with("_raft") {
                    let i = self.world.spawn_boat(at, yaw);
                    self.world.boats[i].body.boat.velocity = motion;
                    self.entities.push((leak(kind), Held::Boat(i)));
                    return Ok(());
                }
                if kind == "ender_pearl" {
                    self.world.pearls.push(law::sim::SimPearl { state: law::pearl::PearlState::new(at, motion), owner_idx: None, removed: false });
                    self.entities.push((leak(kind), Held::Pearl(self.world.pearls.len() - 1)));
                    return Ok(());
                }
                if kind == "cow" {
                    // `ServerLevel` numbers every body from one counter, and nature resets it per
                    // scenario: the first body a scenario makes has id 1, so a body's id is the order
                    // it appeared in (`Mob.serverAiStep`'s parity is `(tickCount + id) % 2`).
                    let id = self.entities.len() as i32 + 1;
                    let slot = self.world.spawn_live(&law::mob::COW, at, id, 0);
                    let m = self.world.mob_mut(slot);
                    m.velocity = motion;
                    m.y_rot = yaw;
                    self.entities.push((leak(kind), Held::Mob(slot)));
                    return Ok(());
                }
                let (width, height, eye) = match kind {
                    "zombie" => (0.6f32, 1.95f32, 1.74f32),
                    "pig" => (0.9f32, 0.9f32, 0.765f32),
                    other => return Err(format!("summon {other}: no law row in the judge yet")),
                };
                let mut e = law::sim::SimLivingEntity::default();
                e.position = at;
                e.velocity = motion;
                e.width = width;
                e.height = height;
                e.eye_height = eye;
                e.on_ground = false; // a summoned body has not touched anything yet (Entity.onGround starts false)
                e.yaw = yaw;
                let idx = self.world.spawn_living(e);
                self.entities.push((leak(kind), Held::Living(idx)));
            }
            // A scenario's player and the verbs a client's packets reach: nature places one and plays
            // them; the law has no server player to place, so it is refused, never guessed at.
            "player" | "hold" | "select" | "use" | "use_on" | "release" | "attack" | "look" | "move" => {
                return Err(format!("op {}: the law has no server player to place or drive yet", w[0]));
            }
            other => return Err(format!("op {other}: the judge cannot play it on the law yet")),
        }
        Ok(())
    }

    fn put(&mut self, pos: BlockPos, id: StateId, flags: i32) {
        // The same call nature makes: `Level.setBlock(pos, state, flags)`. Even the build's flags
        // (`2|16|32`: no neighbour or shape updates, no drops) still run `onPlace`, so a built sand
        // schedules its fall exactly as the server's does.
        self.world.set_cell_with_flags(pos, id, flags);
    }

    /// New falling blocks appear in the law's vector; they join the appearance order.
    fn adopt(&mut self) {
        while self.falling_seen < self.world.falling_blocks.len() {
            self.entities.push(("falling_block", Held::Falling(self.falling_seen)));
            self.falling_seen += 1;
        }
        while self.items_seen < self.world.items.len() {
            self.entities.push(("item", Held::Item(self.items_seen)));
            self.items_seen += 1;
        }
    }

    fn entity_line(&self, t: i64, n: usize) -> String {
        let (kind, held) = self.entities[n];
        let (p, v, yaw, ground, removed, random) = match held {
            Held::Falling(i) => {
                let e = &self.world.falling_blocks[i];
                (e.pos, e.vel, 0f32, e.on_ground, e.removed, format!("{:x}", e.random.state()))
            }
            Held::Living(i) => {
                let e = &self.world.living_entities[i];
                (e.position, e.velocity, e.yaw, e.on_ground, !e.alive, format!("{:x}", e.random.state()))
            }
            Held::Boat(i) => {
                let b = &self.world.boats[i];
                (b.body.boat.position, b.body.boat.velocity, b.body.boat.yaw, b.body.on_ground, b.removed, "-".to_owned())
            }
            Held::Pearl(i) => {
                let p = &self.world.pearls[i];
                (p.state.pos, p.state.vel, 0f32, false, p.removed, "-".to_owned())
            }
            Held::Item(i) => {
                let e = &self.world.items[i];
                (e.body.position, e.body.velocity, e.yaw, e.body.on_ground, e.removed, format!("{:x}", e.random.state()))
            }
            Held::Mob(i) => {
                let m = self.world.mob(i as u32);
                (m.position, m.velocity, m.y_rot, m.on_ground, m.removed, format!("{:x}", m.random.state()))
            }
        };
        format!(
            "E {t} {n} {kind} {} {} {} {} {} {} {:08x} {} {} {random}",
            hex(p.x), hex(p.y), hex(p.z), hex(v.x), hex(v.y), hex(v.z), yaw.to_bits(), ground as u8, removed as u8
        )
    }

    /// The body's state, beside the `E` row above: the paths the law models and their values, in the
    /// game's spelling, so nature's `N` line of the same path can be held to it. Empty today: no
    /// mechanism in `SimWorld` writes a body's state (its `health` field is a default nothing moves),
    /// so every path the game prints is counted as unjudged and the frontier carries it. A lane that
    /// ports a mechanism adds its path here - never a harness change per field.
    ///
    /// `JUDGE_MODEL=health` is the negative control, as `JUDGE_NO_SEEDS` is for the seeds: the judge
    /// claims the body's health while the law applies no damage, so the scenarios where the game
    /// damages a body must FAIL naming `Health`. A comparison that can never fail is not a comparison.
    fn state_of(&self, n: usize) -> Vec<(&'static str, String)> {
        match (std::env::var("JUDGE_MODEL").ok().as_deref(), self.entities[n].1) {
            (Some("health"), Held::Living(i)) => vec![("Health", float_text(self.world.living_entities[i].health))],
            _ => vec![],
        }
    }
}

/// Java's `Float.toString` spelling, which is what the game writes into the trace: `20.0`, not `20`.
fn float_text(f: f32) -> String {
    let s = format!("{f:?}");
    if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

/// Plays the scenario on the law; the trace in nature's format, the paths the law models for each
/// body and tick, or the refusal.
fn play(s: &Scenario, start_time: i64, ox: i32, oz: i32, seeds: &HashMap<(String, String), i64>) -> Result<(Vec<String>, States), String> {
    let dim = match s.dim.as_str() {
        "overworld" | "minecraft:overworld" => Dim::Overworld,
        "the_nether" | "minecraft:the_nether" => Dim::Nether,
        "the_end" | "minecraft:the_end" => Dim::End,
        other => return Err(format!("dim {other}: the law knows the overworld, the nether and the end")),
    };
    if s.arena {
        return Err("arena: the law has no EnderDragonFight, no dragon, no crystals and no exit portal".into());
    }
    let base = BoxWorld::default();
    let mut law = Law { world: SimWorld::new(&base), entities: vec![], falling_seen: 0, items_seen: 0, ox, oz };
    law.world.game_time = start_time;
    // The level's random, seeded as nature seeds it before the build; each body's from its `R` line.
    law.world.set_seed(s.seed);
    let mut seeded = 0usize;
    // The flat preset is the overworld's: the nether and the end hold what the scenario builds.
    if dim == Dim::Overworld {
        flat(&mut law.world, [s.box_lo[0] + ox, 0, s.box_lo[2] + oz], [s.box_hi[0] + ox, 0, s.box_hi[2] + oz])?;
    }
    for w in &s.build {
        law.op(w, 2 | 16 | 32)?;
    }
    let mut out = vec![format!("S {} {start_time}", s.name)];
    let mut states = States::new();
    let mut seen: HashMap<BlockPos, StateId> = HashMap::new();
    for x in s.box_lo[0]..=s.box_hi[0] {
        for y in s.box_lo[1]..=s.box_hi[1] {
            for z in s.box_lo[2]..=s.box_hi[2] {
                seen.insert([x + ox, y, z + oz], law.world.cell([x + ox, y, z + oz]));
            }
        }
    }
    let mut cells: Vec<BlockPos> = seen.keys().copied().collect();
    cells.sort_by_key(|p| (p[0], p[1], p[2]));
    for t in 0..=s.ticks {
        if let Some(ops) = s.at.get(&t) {
            for w in ops {
                law.op(w, 3)?;
            }
        }
        if t > 0 {
            law.world.step_tick();
        }
        law.adopt();
        while seeded < law.entities.len() {
            let (kind, held) = law.entities[seeded];
            let line = law.entity_line(t, seeded);
            let w: Vec<&str> = line.split_whitespace().collect();
            let birth = format!("t{t}@{},{},{}", f64_of(w[4]), f64_of(w[5]), f64_of(w[6]));
            // JUDGE_NO_SEEDS: the negative control, the law with its default seeds; it must part where a roll decides.
            if let Some(&seed) = seeds.get(&(kind.to_owned(), birth)).filter(|_| std::env::var_os("JUDGE_NO_SEEDS").is_none()) {
                match held {
                    Held::Falling(i) => law.world.falling_blocks[i].random.set_seed(seed),
                    Held::Living(i) => law.world.living_entities[i].random.set_seed(seed),
                    Held::Item(i) => law.world.items[i].random.set_seed(seed),
                    Held::Mob(i) => law.world.mob_mut(i).random.set_seed(seed),
                    Held::Boat(_) | Held::Pearl(_) => {}
                }
            }
            seeded += 1;
        }
        for p in &cells {
            let now = law.world.cell(*p);
            if seen[p] != now {
                out.push(format!("B {t} {} {} {} {}", p[0] - ox, p[1], p[2] - oz, now.describe()));
                seen.insert(*p, now);
            }
        }
        for n in 0..law.entities.len() {
            out.push(law.entity_line(t, n));
            let state = law.state_of(n);
            if !state.is_empty() {
                states.insert((t, n), state.into_iter().map(|(p, v)| (p.to_owned(), v)).collect());
            }
        }
        out.push(format!("L {t} {:x}", law.world.random_state()));
    }
    out.push(format!("Z {}", s.name));
    Ok((out, states))
}

/// One scenario's lines from a trace that may hold many.
fn nature_lines(trace: &str, name: &str) -> Option<(i64, i32, i32, Vec<String>)> {
    let mut lines = trace.lines();
    let head = lines.find(|l| l.starts_with("S ") && l.split_whitespace().nth(1) == Some(name))?;
    let h: Vec<&str> = head.split_whitespace().collect();
    let start: i64 = h.get(2)?.parse().ok()?;
    let (ox, oz) = (h.get(3).and_then(|v| v.parse().ok()).unwrap_or(0), h.get(4).and_then(|v| v.parse().ok()).unwrap_or(0));
    let body = lines.take_while(|l| !l.starts_with("Z ")).map(str::to_owned).collect();
    Some((start, ox, oz, body))
}

/// Cells as `(tick, x, y, z) → state`; entities as `(type, birth) → [(tick, fields)]`, where the
/// birth is the tick and the position (as bits) it was first seen at: an entity is what it is,
/// when and where it came, never the order a loop happened to list it in.
type Cells = BTreeMap<(i64, i32, i32, i32), String>;
type Bodies = BTreeMap<(String, String), Vec<(i64, Vec<String>)>>;
/// A body's state as the game serializes it: `(tick, trace index) → [(path, value)]`, the pairs that
/// changed at that tick. The law reports the paths it models in the same shape.
type States = BTreeMap<(i64, usize), Vec<(String, String)>>;

fn split(lines: &[String]) -> (Cells, Bodies, HashMap<String, (String, String)>) {
    let mut cells = Cells::new();
    let mut bodies = Bodies::new();
    let mut order: HashMap<String, (String, String)> = HashMap::new(); // trace index -> (type, birth)
    let mut twins: HashMap<(String, String), usize> = HashMap::new();
    for l in lines {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.first() {
            Some(&"B") => {
                let p = |i: usize| w[i].parse::<i32>().unwrap();
                cells.insert((w[1].parse().unwrap(), p(2), p(3), p(4)), w[5].to_owned());
            }
            Some(&"E") => {
                let key = order.entry(w[2].to_owned()).or_insert_with(|| {
                    let birth = format!("t{}@{},{},{}", w[1], f64_of(w[4]), f64_of(w[5]), f64_of(w[6]));
                    let c = twins.entry((w[3].to_owned(), birth.clone())).or_default();
                    *c += 1;
                    (w[3].to_owned(), if *c == 1 { birth } else { format!("{birth}~{}", *c - 1) })
                });
                bodies.entry(key.clone()).or_default().push((w[1].parse().unwrap(), w[4..].iter().map(|s| s.to_string()).collect()));
            }
            _ => {}
        }
    }
    (cells, bodies, order)
}

const FIELDS: [&str; 10] = ["x", "y", "z", "vx", "vy", "vz", "yaw", "on_ground", "removed", "random"];

fn f64_of(h: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(h, 16).unwrap_or(0))
}

/// The verdict lines; empty means the law and nature agree on every line. Beside them, the paths
/// nature changed that the law does not model, counted per path, most-changed first.
fn compare(nature: &[String], law: &[String], law_state: &States) -> (Vec<String>, Vec<(String, usize)>) {
    let (nc, nb, names) = split(nature);
    let (lc, lb, _) = split(law);
    let mut out = vec![];
    out.extend(level_random(nature, law));
    // Cells: the first tick where the two sets of changes differ.
    let ticks: std::collections::BTreeSet<i64> = nc.keys().chain(lc.keys()).map(|k| k.0).collect();
    for t in ticks {
        let a: BTreeMap<_, _> = nc.range((t, i32::MIN, i32::MIN, i32::MIN)..=(t, i32::MAX, i32::MAX, i32::MAX)).collect();
        let b: BTreeMap<_, _> = lc.range((t, i32::MIN, i32::MIN, i32::MIN)..=(t, i32::MAX, i32::MAX, i32::MAX)).collect();
        if a != b {
            let mut diffs = vec![];
            for k in a.keys().chain(b.keys()).collect::<std::collections::BTreeSet<_>>() {
                let (x, y) = (a.get(k), b.get(k));
                if x != y {
                    diffs.push(format!("({},{},{}) nature={} law={}", k.1, k.2, k.3,
                        x.map_or("unchanged", |s| s.as_str()), y.map_or("unchanged", |s| s.as_str())));
                }
            }
            let n = diffs.len();
            diffs.truncate(4);
            out.push(format!("cells part at tick {t}: {n} cells, first {}", diffs.join("; ")));
            break;
        }
    }
    for key in nb.keys().chain(lb.keys()).collect::<std::collections::BTreeSet<_>>() {
        let name = format!("{}#{}", key.0, key.1);
        match (nb.get(key), lb.get(key)) {
            (Some(_), None) => out.push(format!("{name}: nature has it, the law never made it")),
            (None, Some(_)) => out.push(format!("{name}: the law made it, nature never did")),
            (Some(a), Some(b)) => {
                let ma: BTreeMap<i64, &Vec<String>> = a.iter().map(|(t, f)| (*t, f)).collect();
                let mb: BTreeMap<i64, &Vec<String>> = b.iter().map(|(t, f)| (*t, f)).collect();
                for (t, fa) in &ma {
                    let Some(fb) = mb.get(t) else {
                        out.push(format!("{name}: tick {t} nature has it, the law has not"));
                        break;
                    };
                    if let Some(i) = (0..FIELDS.len()).find(|&i| fa.get(i) != fb.get(i) && !(i == 9 && (fa.get(i).map(String::as_str) == Some("-") || fb.get(i).map(String::as_str) == Some("-")))) {
                        let shown = |v: &Vec<String>| match i {
                            0..=5 => format!("{} ({})", f64_of(&v[i]), v[i]),
                            _ => v[i].clone(),
                        };
                        if i == 9 {
                            out.push(format!("{name}: its random parts at tick {t}: {}", draws_apart(&fa[9], &fb[9])));
                            break;
                        }
                        out.push(format!("{name}: parts at tick {t} on {}: nature {} law {}", FIELDS[i], shown(fa), shown(fb)));
                        break;
                    }
                }
            }
            (None, None) => {}
        }
    }
    let (state, unjudged) = compare_state(nature, law_state, &names);
    out.extend(state);
    let mut counts: Vec<(String, usize)> = unjudged.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    (out, counts)
}

/// The state partings: for each body and tick, the paths the law models against the game's own
/// serialization of it, accumulated from the `N` lines. A modeled path that differs is a parting
/// naming the entity, the tick, the path and both values; the first parting per body and path, so a
/// field that stays wrong for forty ticks is named once, at the tick it parted.
///
/// A path the law does not model is not a failure - nobody models it yet - but it is counted, per
/// path, and the verdict line prints the counts: that is the frontier's list (`jobs/port-system/
/// frontier.md`), and an untraced output would otherwise count as judged.
fn compare_state(nature: &[String], law_state: &States, names: &HashMap<String, (String, String)>) -> (Vec<String>, BTreeMap<String, usize>) {
    let changes = nature_state(nature);
    let mut now: BTreeMap<usize, BTreeMap<String, String>> = BTreeMap::new();
    let mut said: std::collections::BTreeSet<(usize, String)> = std::collections::BTreeSet::new();
    let mut out = vec![];
    let mut ticks: std::collections::BTreeSet<i64> = changes.keys().map(|(t, _)| *t).collect();
    ticks.extend(law_state.keys().map(|(t, _)| *t));
    for t in ticks {
        for ((_, n), pairs) in changes.range((t, 0)..=(t, usize::MAX)) {
            let cur = now.entry(*n).or_default();
            for (path, value) in pairs {
                if value == "-" {
                    cur.remove(path); // the path went away (an effect that expired, a field dropped)
                } else {
                    cur.insert(path.clone(), value.clone());
                }
            }
        }
        for ((_, n), pairs) in law_state.range((t, 0)..=(t, usize::MAX)) {
            for (path, value) in pairs {
                let seen = now.get(n).and_then(|c| c.get(path));
                let Some(seen) = seen else { continue }; // the game printed no such path: nothing to hold the law to
                if seen == value || !said.insert((*n, path.to_string())) {
                    continue;
                }
                let name = names.get(&n.to_string()).map_or_else(|| format!("body {n}"), |(kind, birth)| format!("{kind}#{birth}"));
                out.push(format!("{name}: parts at tick {t} on {path}: nature {seen} law {value}"));
            }
        }
    }
    let modeled: std::collections::BTreeSet<&str> = law_state.values().flatten().map(|(p, _)| p.as_str()).collect();
    let mut unjudged: BTreeMap<String, usize> = BTreeMap::new();
    for pairs in changes.values() {
        for (path, _) in pairs {
            if !modeled.contains(path.as_str()) {
                *unjudged.entry(path.clone()).or_default() += 1;
            }
        }
    }
    (out, unjudged)
}

/// Nature's `N` lines: `N t n path value`, the pairs that changed at tick `t` for trace entity `n`.
fn nature_state(lines: &[String]) -> States {
    let mut states = States::new();
    for l in lines {
        let mut w = l.trim_end().splitn(5, ' ');
        if w.next() != Some("N") {
            continue;
        }
        let (Some(t), Some(n), Some(path), Some(value)) = (w.next(), w.next(), w.next(), w.next()) else { continue };
        let (Ok(t), Ok(n)) = (t.parse::<i64>(), n.parse::<usize>()) else { continue };
        states.entry((t, n)).or_default().push((path.to_owned(), value.to_owned()));
    }
    states
}

/// One verdict: the word (`PASS`, `FAIL`, `REFUSED`, `INERT`, `NO-NATURE`), its one-line reason, the
/// partings under it, and the paths nature changed that the law does not model (counted, most-changed
/// first): a path nobody models yet never fails a scenario, it is the frontier's list.
struct Verdict {
    word: &'static str,
    reason: String,
    partings: Vec<String>,
    unjudged: Vec<(String, usize)>,
}

impl Verdict {
    /// `unjudged: Health 40, Fire 12`: what the law must model next, on the verdict line itself.
    fn reason(&self) -> String {
        if self.unjudged.is_empty() {
            return self.reason.clone();
        }
        let shown: Vec<String> = self.unjudged.iter().take(12).map(|(p, n)| format!("{p} {n}")).collect();
        let more = self.unjudged.len().saturating_sub(shown.len());
        let tail = if more > 0 { format!(" (+{more} more paths)") } else { String::new() };
        format!("{}; unjudged: {}{}", self.reason, shown.join(", "), tail)
    }
}

fn judge_one(scenario: &str, trace: &str, print: bool) -> (String, Verdict) {
    let s = parse_scenario(scenario);
    let verdict = |word, reason: String, partings| Verdict { word, reason, partings, unjudged: vec![] };
    let Some((start, ox, oz, nature)) = nature_lines(trace, &s.name) else {
        return (s.name, verdict("NO-NATURE", "the trace holds no run of it".into(), vec![]));
    };
    let (law, law_state) = match play(&s, start, ox, oz, &nature_seeds(&nature)) {
        Err(reason) => return (s.name, verdict("REFUSED", reason, vec![])),
        Ok(law) => law,
    };
    if print {
        for l in &law {
            eprintln!("{l}");
        }
    }
    let (partings, unjudged) = compare(&nature, &law[1..law.len() - 1], &law_state);
    // A scenario where nature changes nothing after tick 0 proves nothing: it is inert. A cell
    // changing after tick 0, a body that is born later or moves, or a body whose state changes, is a
    // change.
    let mut first: HashMap<&str, &[&str]> = HashMap::new();
    let words: Vec<Vec<&str>> = nature.iter().map(|l| l.split_whitespace().collect()).collect();
    let mut moved = false;
    for w in &words {
        match w.first() {
            Some(&"B") if w[1] != "0" => moved = true,
            Some(&"N") if w[1] != "0" => moved = true,
            Some(&"E") => match first.get(w[2]) {
                None => {
                    moved |= w[1] != "0";
                    first.insert(w[2], &w[4..]);
                }
                Some(f) => moved |= *f != &w[4..],
            },
            _ => {}
        }
    }
    let lines = nature.len();
    let v = match (partings.is_empty(), moved) {
        (true, false) => verdict("INERT", "nature changed nothing after tick 0; the scenario proves nothing".into(), vec![]),
        (true, true) => verdict("PASS", format!("{lines} lines"), vec![]),
        (false, _) => verdict("FAIL", partings[0].clone(), partings),
    };
    (s.name, Verdict { unjudged, ..v })
}

/// `judge --batch <list> [--jobs N]`: every line of the list is `<scenario> <trace>`; one process
/// judges them all, `N` at a time, and prints one verdict line per scenario in the list's order,
/// partings indented beneath.
fn batch(list: &str, jobs: usize) -> ExitCode {
    let text = std::fs::read_to_string(list).unwrap_or_else(|e| panic!("{list}: {e}"));
    let work: Vec<(String, String)> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (a, b) = l.trim().split_once(' ').expect("<scenario> <trace>");
            (a.to_owned(), b.trim().to_owned())
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<(String, Verdict)>>> = work.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((scenario, trace)) = work.get(i) else { break };
                let trace = std::fs::read_to_string(trace).unwrap_or_default();
                let one = std::panic::catch_unwind(|| judge_one(scenario, &trace, false)).unwrap_or_else(|p| {
                    let why = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
                    let name = std::path::Path::new(scenario).file_name().unwrap().to_string_lossy().into_owned();
                    (name, Verdict { word: "PANIC", reason: why.unwrap_or_default().replace('\n', " "), partings: vec![], unjudged: vec![] })
                });
                *results[i].lock().unwrap() = Some(one);
            });
        }
    });
    let mut failed = false;
    let mut unjudged: BTreeMap<String, usize> = BTreeMap::new();
    for r in results {
        let (name, v) = r.into_inner().unwrap().expect("every scenario judged");
        failed |= v.word != "PASS";
        for (path, n) in &v.unjudged {
            *unjudged.entry(path.clone()).or_default() += n;
        }
        println!("{name} {} {}", v.word, v.reason());
        for p in v.partings.iter().skip(1).take(4) {
            println!("  {p}");
        }
    }
    // The corpus's frontier, on stderr so the verdicts on stdout stay the ratchet's input.
    if !unjudged.is_empty() {
        let mut all: Vec<(String, usize)> = unjudged.into_iter().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let shown: Vec<String> = all.iter().take(20).map(|(p, n)| format!("{p} {n}")).collect();
        eprintln!("unjudged over the corpus: {} (+{} more paths)", shown.join(", "), all.len().saturating_sub(shown.len()));
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--batch") && args.len() >= 3 {
        let jobs = args.iter().position(|a| a == "--jobs").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok());
        let jobs = jobs.unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
        return batch(&args[2], jobs);
    }
    if args.len() < 3 {
        eprintln!("usage: judge <scenario.txt> <nature.trace> [--print] | judge --batch <list> [--jobs N]");
        return ExitCode::from(2);
    }
    let trace = std::fs::read_to_string(&args[2]).expect("nature trace");
    let (name, v) = judge_one(&args[1], &trace, args.iter().any(|a| a == "--print"));
    println!("{name} {} {}", v.word, v.reason());
    for p in v.partings.iter().skip(1) {
        println!("  {p}");
    }
    match v.word {
        "PASS" => ExitCode::SUCCESS,
        "REFUSED" => ExitCode::from(3),
        "INERT" => ExitCode::from(4),
        _ => ExitCode::from(1),
    }
}

/// Nature's seeds: each `R t n seed` names the body nature seeded when it first listed it; its first
/// `E` line gives its type and birth, the key the law finds its own body by.
fn nature_seeds(nature: &[String]) -> HashMap<(String, String), i64> {
    let mut seed_of: HashMap<String, i64> = HashMap::new();
    let mut out = HashMap::new();
    for l in nature {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.first() {
            Some(&"R") => {
                seed_of.insert(w[2].to_owned(), u64::from_str_radix(w[3], 16).expect("a seed") as i64);
            }
            Some(&"E") => {
                if let Some(seed) = seed_of.remove(w[2]) {
                    let birth = format!("t{}@{},{},{}", w[1], f64_of(w[4]), f64_of(w[5]), f64_of(w[6]));
                    out.insert((w[3].to_owned(), birth), seed);
                }
            }
            _ => {}
        }
    }
    out
}

/// How far apart two states of one LCG are, in steps: what a lane needs to hear when a random parts
/// ("the law took one draw fewer"), not only that a number parted. A `nextInt`, `nextFloat` or
/// `nextBoolean` is one step; a `nextDouble` or `nextLong` two; a gaussian at least four.
fn draws_apart(nature: &str, law: &str) -> String {
    let (Ok(n), Ok(l)) = (u64::from_str_radix(nature, 16), u64::from_str_radix(law, 16)) else {
        return format!("nature {nature}, law {law}");
    };
    let step = law::math::LcgJump::STEP;
    let (mut a, mut b) = (l, n);
    for k in 1..=4096u32 {
        a = step.apply(a);
        b = step.apply(b);
        if a == n {
            return format!("the law took {k} LCG steps fewer than nature (nature {nature}, law {law})");
        }
        if b == l {
            return format!("the law took {k} LCG steps more than nature (nature {nature}, law {law})");
        }
    }
    format!("not one stream within 4,096 steps: another seed (nature {nature}, law {law})")
}

/// The level's random, compared tick by tick (`L` lines): the first tick its state parts, and by how
/// many steps.
fn level_random(nature: &[String], law: &[String]) -> Option<String> {
    let states = |lines: &[String]| -> BTreeMap<i64, String> {
        lines.iter().filter(|l| l.starts_with("L ")).filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            Some((w.get(1)?.parse().ok()?, w.get(2)?.to_string()))
        }).collect()
    };
    let (a, b) = (states(nature), states(law));
    for (t, n) in &a {
        match b.get(t) {
            Some(l) if l != n && n != "-" => return Some(format!("the level's random parts at tick {t}: {}", draws_apart(n, l))),
            _ => {}
        }
    }
    None
}
