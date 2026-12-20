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
    /// The End's own fight at the real main island (`arena`): `SimWorld::setup_end_arena`.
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

/// `minecraft:water[level=0]` → the law's state, or the reason it has none. A block entity's tags
/// after the state (`beacon{primary_effect:…}`, `BlockStateParser`'s `{…}`) are the block entity's,
/// not the cell's: the law holds no block entity, so the cell is played and the game judges what the
/// tags did.
fn state(text: &str) -> Result<StateId, String> {
    let text = text.split_once('{').map_or(text, |(cell, _)| cell);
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

/// The flags `/setblock` and `/fill` write their cells with. The jar sets `UPDATE_CLIENTS |
/// UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS` (`2|256`) and then calls `Level.updateNeighboursOnBlockSet`
/// on every cell it changed; the law has one entry for a cell write, so the judge plays the
/// placement's `UPDATE_ALL` (`3`) — the same neighbour and shape work, in the placement's order — and
/// the game names any parting the difference makes.
const CMD_FLAGS: i32 = 3;

/// One tag out of a command's `{...}`, by name, as written. The scan counts braces, so a nested
/// compound's own keys are never mistaken for the outer one's; the value runs to the comma or the
/// brace that closes it, brackets and braces of its own included.
fn nbt_field<'a>(nbt: &'a str, name: &str) -> Option<&'a str> {
    let b = nbt.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    while i < b.len() {
        match b[i] {
            b'{' | b'[' => { depth += 1; i += 1; continue; }
            b'}' | b']' => { depth -= 1; i += 1; continue; }
            _ => {}
        }
        if depth == 1 && b[i..].starts_with(name.as_bytes()) && b.get(i + name.len()) == Some(&b':') {
            let fresh = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
            if fresh {
                let mut j = i + name.len() + 1;
                while j < b.len() && (b[j] as char).is_ascii_whitespace() {
                    j += 1;
                }
                let start = j;
                let mut inner = 0i32;
                while j < b.len() {
                    match b[j] {
                        b'{' | b'[' => inner += 1,
                        b'}' | b']' if inner == 0 => break,
                        b'}' | b']' => inner -= 1,
                        b',' if inner == 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                return Some(&nbt[..][start..j]);
            }
        }
        i += 1;
    }
    None
}

/// A number as the game's own parser reads it: the suffix is the tag's width, not part of the value
/// (`0.3d`, `1b`, `64L`, `360f`).
fn nbt_number(text: &str) -> Option<f64> {
    text.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok()
}

/// A list tag's numbers: `[0.3d,0.2d,0.1d]` is three, `[]` is none.
fn nbt_numbers(text: &str) -> Vec<f64> {
    text.trim().trim_start_matches('[').trim_end_matches(']').split(',').filter_map(nbt_number).collect()
}

fn nbt_vec(nbt: &str, name: &str) -> Option<Vec3> {
    let n = nbt_numbers(nbt_field(nbt, name)?);
    (n.len() == 3).then(|| Vec3::new(n[0], n[1], n[2]))
}

/// The stack a `summon minecraft:item … {Item:{id:"minecraft:stone",count:1}}` carries: the law names
/// a body by its item; the count is read beside it (`summon_body`).
fn nbt_stack(nbt: &str) -> Option<&'static str> {
    let id = nbt_field(nbt_field(nbt, "Item")?, "id")?.trim_matches('"');
    id.starts_with("minecraft:").then(|| leak(id))
}

/// The levels a scenario can name. The law plays the overworld's; a nether or an end scenario it plays as the
/// box the scenario builds, without the overworld's flat preset under it.
#[derive(Clone, Copy, PartialEq)]
enum Dim {
    Overworld,
    Nether,
    End,
}

/// The jar's flat preset under every scenario: bedrock, two dirt, grass. The margin covers the
/// widest reach a body can put a block read at: an enderman's teleport spans 32 blocks from its
/// position, and the position can sit at the box's edge, so 48 clears 32 + the box's own half.
fn flat(world: &mut SimWorld<'_, BoxWorld>, lo: BlockPos, hi: BlockPos) -> Result<(), String> {
    let layers = [(-64, "minecraft:bedrock"), (-63, "minecraft:dirt"), (-62, "minecraft:dirt"), (-61, "minecraft:grass_block[snowy=false]")];
    for (y, s) in layers {
        let id = state(s)?;
        for x in lo[0] - 48..=hi[0] + 48 {
            for z in lo[2] - 48..=hi[2] + 48 {
                world.set_cell_raw([x, y, z], id);
            }
        }
    }
    Ok(())
}

/// An entity the law holds, by the vector it lives in.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Held {
    Falling(usize),
    Living(usize),
    Boat(usize),
    Pearl(usize),
    Item(usize),
    /// A minecart in `SimWorld::carts` and an arrow in `SimWorld::arrows`.
    Cart(usize),
    Arrow(usize),
    /// A shulker bullet in `SimWorld::bullets`.
    Bullet(usize),
    /// A primed TNT in `SimWorld::tnt`.
    Tnt(usize),
    /// The scenario's one server player: the law's own body in `SimWorld`.
    Player,
}

struct Law<'a> {
    world: SimWorld<'a, BoxWorld>,
    entities: Vec<(&'static str, Held)>,
    /// How far `adopt` has walked each vector the world bears bodies into: falling blocks, items,
    /// TNT, pearls, arrows, mobs, shulker bullets.
    seen: [usize; 7],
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
                self.summon_body(kind, at, motion, (yaw, 0.0), None, false)?;
            }
            // The server command, played as the law ops the jar's command performs.
            "cmd" => self.command(&w[1..])?,
            // A scenario's player and the verbs a client's packets reach: nature places one and
            // plays them; the law's body is the bit-exact one the bot flies with, driven by one
            // input a tick. A verb the law has no entry for is refused by name, never guessed at.
            "player" => self.place_player(w)?,
            "move" => self.move_input(w)?,
            "look" => self.look(w)?,
            "hold" => self.hold(w)?,
            "select" => self.select(w)?,
            // The hands: each verb is `SimWorld`'s own entry, the one the bot's planner calls.
            "use" => self.use_item(w)?,
            "use_on" => self.use_on(w)?,
            "release" => {
                self.player_mut("release")?;
                self.world.release_use();
            }
            "attack" => self.attack(w)?,
            other => return Err(format!("op {other}: the judge cannot play it on the law yet")),
        }
        Ok(())
    }

    /// `player x y z [yaw pitch]`: the scenario's one server player, the law's own body, at
    /// nature's position and seed. The first one is the login (`PlayerList.placeNewPlayer`
    /// constructs the body at the origin and registers that chunk) followed by the op's `snapTo`;
    /// a second `player` is the `snapTo` alone — it moves the body, not the registration.
    fn place_player(&mut self, w: &[String]) -> Result<(), String> {
        let f = |i: usize, d: f64| match w.get(i) {
            Some(v) => v.parse::<f64>().map_err(|e| format!("{v}: {e}")),
            None => Ok(d),
        };
        let at = Vec3::new(f(1, 0.0)? + self.ox as f64, f(2, 0.0)?, f(3, 0.0)? + self.oz as f64);
        let (yaw, pitch) = (f(4, 0.0)? as f32, f(5, 0.0)? as f32);
        if self.world.player.is_some() {
            self.world.snap_player(at, yaw, pitch);
        } else {
            // The law installs the player (its login takes an entity id, like every body), constructed
            // at the origin as `login()` constructs it, then snapped to the op's position.
            self.world.place_player(Vec3::new(0.0, 0.0, 0.0), 0.0, 0.0);
            self.world.snap_player(at, yaw, pitch);
            self.push("player", Held::Player);
        }
        Ok(())
    }

    /// `move fwd strafe jump sneak sprint`: `ServerboundPlayerInputPacket` reaches
    /// `setLastClientInput` and `setShiftKeyDown`, a sprint change is its own packet reaching
    /// `setSprinting`, and the law's one [`law::Input`] carries all of it — the same field the
    /// bot's planner writes. `fwd` and `strafe` are -1, 0 or 1; the rest 0 or 1.
    fn move_input(&mut self, w: &[String]) -> Result<(), String> {
        let n = |i: usize| match w.get(i) {
            Some(v) => v.parse::<i32>().map_err(|e| format!("{v}: {e}")),
            None => Ok(0),
        };
        let (fwd, strafe) = (n(1)?, n(2)?);
        let (jump, sneak, sprint) = (n(3)? != 0, n(4)? != 0, n(5)? != 0);
        let p = self.player_mut(w[0].as_str())?;
        p.input.forward = fwd > 0;
        p.input.back = fwd < 0;
        p.input.left = strafe < 0;
        p.input.right = strafe > 0;
        p.input.jump = jump;
        p.input.sneak = sneak;
        p.input.sprint = sprint;
        Ok(())
    }

    /// `look yaw pitch`: `absSnapRotationTo` writes the body's rotation, and the input's too — the
    /// tick's first cause is the input's rotation, so a look that did not reach the input would be
    /// undone by the next tick.
    fn look(&mut self, w: &[String]) -> Result<(), String> {
        let (yaw, pitch) = (w[1].parse::<f32>().map_err(|e| e.to_string())?, w[2].parse::<f32>().map_err(|e| e.to_string())?);
        let p = self.player_mut(w[0].as_str())?;
        p.state.yaw = yaw;
        p.state.pitch = pitch;
        p.input.yaw = yaw;
        p.input.pitch = pitch;
        Ok(())
    }

    /// `hold slot item [count]`: `Inventory.setItem(slot, new ItemStack(item, count))` — the stack a
    /// client puts in a slot, which is the only way a player's inventory changes in a scenario.
    fn hold(&mut self, w: &[String]) -> Result<(), String> {
        let slot = w[1].parse::<usize>().map_err(|e| format!("{}: {e}", w[1]))?;
        let item = leak(&if w[2].contains(':') { w[2].clone() } else { format!("minecraft:{}", w[2]) });
        let count = match w.get(3) {
            Some(v) => v.parse::<i32>().map_err(|e| format!("{v}: {e}"))?,
            None => 1,
        };
        let p = self.player_mut(w[0].as_str())?;
        if count > 0 {
            p.slots.insert(slot, law::sim::Stack { item, count });
        } else {
            p.slots.remove(&slot);
        }
        Ok(())
    }

    /// `select slot`: `ServerboundSetCarriedItemPacket` — a new selection stops the main hand's use
    /// and moves the held slot. The law writes the selection; the stop is not played, and a scenario
    /// that selects during a use is where the game names it.
    fn select(&mut self, w: &[String]) -> Result<(), String> {
        let slot = w[1].parse::<usize>().map_err(|e| format!("{}: {e}", w[1]))?;
        let p = self.player_mut(w[0].as_str())?;
        p.selected = slot;
        Ok(())
    }

    /// `use hand`: `ServerboundUseItemPacket` reaching `ServerPlayerGameMode.useItem` —
    /// [`SimWorld::use_item`], the item's own `use` and the hold it starts.
    fn use_item(&mut self, w: &[String]) -> Result<(), String> {
        let hand = hand(w.get(1))?;
        self.player_mut("use")?;
        self.world.use_item(hand);
        Ok(())
    }

    /// `use_on x y z face hand`: `ServerboundUseItemOnPacket` reaching
    /// `ServerPlayerGameMode.useItemOn` — [`SimWorld::use_item_on`]. A lever's pull is
    /// [`SimWorld::pull_lever`]; a bed the hand passes on is `BedBlock.useWithoutItem`
    /// ([`SimWorld::explode_bed`], which answers only where the level's rule explodes it). A family the
    /// law has no row for, and a button's press, are refused by name.
    fn use_on(&mut self, w: &[String]) -> Result<(), String> {
        let n = |i: usize| {
            w.get(i).ok_or_else(|| format!("use_on: no word {i}"))?.parse::<i32>().map_err(|e| format!("use_on: {e}"))
        };
        let pos = [n(1)? + self.ox, n(2)?, n(3)? + self.oz];
        let face_name = w.get(4).map(String::as_str).unwrap_or("");
        let face = law::neighbor::Direction::ALL
            .into_iter()
            .find(|d| law::basis::cell::DIRECTION[*d as usize] == face_name)
            .ok_or_else(|| format!("use_on: face {face_name} the judge cannot read"))?;
        let hand = hand(w.get(5))?;
        self.player_mut("use_on")?;
        use law::interact::HandUse;
        match self.world.use_item_on(pos, face, hand) {
            None => return Err(format!("use_on: {} is a family the law's hand has no row for", self.world.cell(pos).describe())),
            Some(HandUse::Pull) => {
                self.world.pull_lever(pos);
            }
            Some(HandUse::Press) => {
                return Err("use_on: a button's press is world_hooks' trigger pulse, which the hand does not land".into())
            }
            Some(HandUse::Pass) => {
                self.world.explode_bed(pos);
            }
            Some(_) => {}
        }
        Ok(())
    }

    /// `attack n`: `ServerboundInteractPacket`'s attack on the scenario's body `n` —
    /// [`SimWorld::attack`], `Player.attack` and the hurt chain behind it.
    fn attack(&mut self, w: &[String]) -> Result<(), String> {
        let n = w.get(1).ok_or("attack: no target")?.parse::<usize>().map_err(|e| format!("attack: {e}"))?;
        self.player_mut("attack")?;
        match self.entities.get(n) {
            Some((_, Held::Living(i))) => {
                self.world.attack(*i);
                Ok(())
            }
            Some((kind, _)) => Err(format!("attack: body {n} ({kind}) is not a living body the law's swing reaches")),
            None => Err(format!("attack: no body {n}")),
        }
    }

    /// The scenario's player, named by the op that asked for it when there is none: every verb
    /// needs the body the `player` op places, exactly as nature's ops do.
    fn player_mut(&mut self, op: &str) -> Result<&mut law::sim::SimPlayer, String> {
        self.world.player.as_mut().ok_or_else(|| format!("{op}: no player (a scenario's `player` comes first)"))
    }

    /// `summon <kind>`: the law's body for that kind, placed and moving as the command or the op
    /// names it. A mob is its [`law::mob::Row`]'s box and eye (`SimLivingEntity::of_kind`, which
    /// carries the kind, so a mob's tick reads its row from the body); a kind the law has no body for
    /// is refused, naming it. `nbt` is the command's tag compound, empty for the op; the turn is the
    /// body's yaw and pitch. `finalize` is whether the jar runs `Mob.finalizeSpawn` over the body
    /// after it is made and snapped: the command's no-tag forms do, its tag form and the op do not.
    fn summon_body(
        &mut self,
        kind: &str,
        at: Vec3,
        motion: Vec3,
        (yaw, pitch): (f32, f32),
        nbt: Option<&str>,
        finalize: bool,
    ) -> Result<usize, String> {
        if kind.ends_with("_boat") || kind.ends_with("_raft") {
            let i = self.world.spawn_boat(at, yaw);
            self.world.set_boat_vel(i, motion);
            return Ok(self.push(kind, Held::Boat(i)));
        }
        // The bodies `SimWorld` summons by their own entries: a cart `law::rail_wire` runs, an arrow
        // `law::projectiles` flies, a crystal `law::crystal` holds still.
        if let Some(cart) = law::sim::cart_kind_of(kind) {
            let i = self.world.summon_minecart(cart, at, motion, yaw);
            return Ok(self.push(kind, Held::Cart(i)));
        }
        // A spectral arrow and a thrown trident are `AbstractArrow`s: the flight, the stick and the
        // hit are that class's `tick`, which is the law's arrow body. What is the kind's own — the
        // trident's water drag (`0.99`, not `0.6`) and loyalty, the spectral arrow's `Glowing` — the
        // law's body does not carry, and the game names it where it acts.
        if matches!(kind, "arrow" | "spectral_arrow" | "trident") {
            let i = self.world.summon_arrow(at, motion, yaw, pitch);
            return Ok(self.push(kind, Held::Arrow(i)));
        }
        if kind == "shulker_bullet" {
            let i = self.world.summon_shulker_bullet(at, motion, yaw);
            return Ok(self.push(kind, Held::Bullet(i)));
        }
        if kind == "tnt" {
            let i = self.world.summon_tnt(at, motion);
            return Ok(self.push(kind, Held::Tnt(i)));
        }
        if kind == "end_crystal" {
            let i = self.world.summon_end_crystal(at, motion);
            self.world.set_living_yaw(i, yaw);
            return Ok(self.push(kind, Held::Living(i)));
        }
        // A thrown item body (a pearl, a snowball, an egg) is the one `ThrowableProjectile` body.
        if let Some(thrown) = law::sim::Thrown::of_item(&format!("minecraft:{kind}")) {
            let state = law::pearl::PearlState::new(at, motion).snapped_to(yaw);
            // `Entity`'s constructor creates the body's own random: one unseeded source, whose seed the
            // trace names at first sight and `adopt` sets.
            let random = law::math::JavaRandom::new(self.world.unseeded_seed());
            let i = self.world.spawn_pearl(law::sim::SimPearl { state, owner_idx: None, removed: false, random, kind: thrown });
            return Ok(self.push(kind, Held::Pearl(i)));
        }
        if kind == "item" {
            // The stack is the `Item` tag's, which is what the law names a body by: a command that
            // summons an item without one has nothing for the law to carry.
            let stack = nbt.and_then(|n| nbt_stack(n)).ok_or_else(|| {
                format!("summon {kind}: no Item tag to name the law's body by")
            })?;
            let i = self.world.spawn_item_loaded(at, stack, Some(motion), Some(yaw));
            // `ItemStack.CODEC`'s `count`, one when the tag names none.
            let count = nbt.and_then(|n| nbt_field(nbt_field(n, "Item")?, "count")).and_then(nbt_number);
            self.world.set_item_count(i, count.map_or(1, |c| c as i32));
            return Ok(self.push(kind, Held::Item(i)));
        }
        let mut e = law::sim::SimLivingEntity::of_kind(kind)
            .ok_or_else(|| format!("summon {kind}: no law body"))?;
        e.position = at;
        e.velocity = motion;
        e.yaw = yaw;
        let idx = self.world.spawn_living(e);
        // `SummonCommand.createEntity` runs `Mob.finalizeSpawn` after the body is made and snapped
        // and before it is added; the op never does, and neither does the command's tag form.
        if finalize {
            self.world.finalize_spawn(kind);
        }
        Ok(self.push(kind, Held::Living(idx)))
    }

    fn push(&mut self, kind: &str, held: Held) -> usize {
        self.entities.push((leak(kind), held));
        self.entities.len() - 1
    }

    /// A scenario's `at T cmd ...`: the server command, played as the law op the jar's command
    /// performs. `~x` and `~z` are the origin, substituted before the server parses the line, exactly
    /// as nature substitutes them.
    ///
    /// Every verb the corpus and the frontier's families use is played; a verb the judge cannot play
    /// is refused, naming it. A command whose effect the law has no field for is still played — the
    /// law ignores it and the game judges what that cost: the path the game changed is the verdict's
    /// unjudged list, never a silent pass.
    fn command(&mut self, words: &[String]) -> Result<(), String> {
        let text = words.join(" ").replace("~x", &self.ox.to_string()).replace("~z", &self.oz.to_string());
        let w: Vec<&str> = text.split_whitespace().collect();
        let Some(verb) = w.first().copied() else {
            return Err("cmd: no verb".to_owned());
        };
        let arg = |i: usize| w.get(i).copied().unwrap_or("");
        let n = |i: usize| arg(i).parse::<i32>().map_err(|e| format!("cmd {verb}: {}: {e}", arg(i)));
        let d = |i: usize| arg(i).parse::<f64>().map_err(|e| format!("cmd {verb}: {}: {e}", arg(i)));
        match verb {
            "setblock" => {
                if w.len() > 5 {
                    return Err(format!("cmd setblock: mode {} the judge cannot play", arg(5)));
                }
                let id = state(arg(4))?;
                self.put([n(1)?, n(2)?, n(3)?], id, CMD_FLAGS);
            }
            "fill" => {
                if w.len() > 8 {
                    return Err(format!("cmd fill: mode {} the judge cannot play", arg(8)));
                }
                let id = state(arg(7))?;
                for x in n(1)?..=n(4)? {
                    for y in n(2)?..=n(5)? {
                        for z in n(3)?..=n(6)? {
                            self.put([x, y, z], id, CMD_FLAGS);
                        }
                    }
                }
            }
            // `SummonCommand`: the body's constructor draws, then `Entity.load`'s tags over it, then
            // `snapTo` the command's position — `Vec3Argument`'s center-corrected one, so a whole
            // number lands in the middle of its block in x and z and at the height it names — with
            // the rotation the tags carry, or the zero the game's load leaves when they carry none.
            // The no-tag forms then run `Mob.finalizeSpawn` over a mob — the kind's row script, drawn
            // from the level's random — while the tag form passes false and the scenario's `summon`
            // op never runs it; a kind whose chain is not ported still parts, and the verdict names
            // it, at the level's random, on the body's first tick.
            "summon" => {
                let kind = arg(1).trim_start_matches("minecraft:");
                let at = Vec3::new(d(2)?.floor() + 0.5, d(3)?, d(4)?.floor() + 0.5);
                let nbt = w.get(5).copied().filter(|t| t.starts_with('{'));
                let motion = nbt.and_then(|t| nbt_vec(t, "Motion")).unwrap_or_default();
                let turn = nbt.and_then(|t| nbt_vec(t, "Rotation")).map_or((0.0, 0.0), |r| (r.x as f32, r.y as f32));
                self.summon_body(kind, at, motion, turn, nbt, nbt.is_none())?;
            }
            "kill" => {
                for i in self.targets(verb, w.get(1).copied())? {
                    self.discard(i)?;
                }
            }
            // `DamageCommand`: `damage <targets> <amount> [type]`, `generic` when no type is named, and
            // the body's own `hurtServer`. The types played are the ones with no source position and in
            // `#no_knockback`, so no knockback is owed; any other is refused by name.
            "damage" => {
                let amount = d(2)? as f32;
                let attacker = match arg(3).trim_start_matches("minecraft:") {
                    "" | "generic" => law::dragon::Attacker::Other,
                    "explosion" | "player_explosion" => law::dragon::Attacker::Explosion,
                    other => return Err(format!("cmd damage: type {other} the judge cannot play (knockback or a source)")),
                };
                if w.len() > 4 {
                    return Err(format!("cmd damage: {} (a source entity) the judge cannot play", arg(4)));
                }
                for i in self.targets(verb, w.get(1).copied())? {
                    self.hurt(i, amount, attacker, verb)?;
                }
            }
            // `data merge block x y z {…}` writes a block entity's tags (a furnace's slots): the law
            // holds no block entity, so the command is played, the law holds nothing, and the game
            // judges what the tags did — the cells they light are the parting, as `effect` on a mob is.
            "data" if arg(1) == "merge" && arg(2) == "block" => {
                n(3)?;
                n(4)?;
                n(5)?;
                if !arg(6).starts_with('{') {
                    return Err(format!("cmd data merge block: {} is no tag compound", arg(6)));
                }
            }
            "data" => {
                if arg(1) != "merge" || arg(2) != "entity" {
                    return Err(format!("cmd data {}: the judge plays `data merge entity` and `data merge block` only", arg(1)));
                }
                let nbt = arg(4);
                for i in self.targets(verb, w.get(3).copied())? {
                    self.merge(i, nbt);
                }
            }
            // `EffectCommands.giveEffect`: `effect give <targets> <effect> [seconds] [amplifier]
            // [hideParticles]`. The seconds are ticks × 20, except an instantaneous effect's, which
            // are its ticks; `infinite` is -1; none given is 1 tick for an instantaneous effect and
            // 600 for the rest. The player's book is the law's (`PlayerState.add_effect`, which is
            // `LivingEntity.addEffect`); a mob's body holds no book yet, so on a mob the command is
            // played, the law holds nothing, and the game judges it (`active_effects[…]` unjudged).
            "effect" => {
                if arg(1) != "give" {
                    return Err(format!("cmd effect {}: the judge plays `effect give` only", arg(1)));
                }
                let targets = self.targets(verb, w.get(2).copied())?;
                let players = targets.iter().any(|&i| matches!(self.entities[i].1, Held::Player));
                if players {
                    let kind = law::EffectKind::by_name(arg(3))
                        .ok_or_else(|| format!("cmd effect give: {} is no row of the law's effect book", arg(3)))?;
                    let instant = kind.row().tick == law::effects::TickRule::Instant;
                    let duration = match arg(4) {
                        "" => if instant { 1 } else { 600 },
                        "infinite" => -1,
                        s => {
                            let seconds = s.parse::<i32>().map_err(|e| format!("cmd effect give: {s}: {e}"))?;
                            if instant { seconds } else { seconds * 20 }
                        }
                    };
                    let amplifier = if arg(5).is_empty() { 0 } else { n(5)? };
                    for &i in &targets {
                        if let Held::Player = self.entities[i].1 {
                            let p = self.world.player.as_mut().expect("a placed player");
                            p.state.add_effect(kind, duration, amplifier);
                        }
                    }
                }
            }
            // A body's equipment is no field of the law's either: played, judged by the game.
            "item" => {
                if arg(1) != "replace" || arg(2) != "entity" {
                    return Err(format!("cmd item {}: the judge plays `item replace entity` only", arg(1)));
                }
                self.targets(verb, w.get(3).copied())?;
            }
            // `time set`: a marker moves the day clock forward to its next turn
            // (`SimWorld::move_to_time_marker`), a number writes it (`SimWorld::set_day_time`); the
            // sky reads it, and a daylight detector is the cell the trace prints it through.
            "time" => {
                if arg(1) != "set" {
                    return Err(format!("cmd time {}: the judge plays `time set` only", arg(1)));
                }
                match arg(2).parse::<i64>() {
                    Ok(ticks) => {
                        self.world.set_day_time(ticks);
                    }
                    Err(_) => {
                        self.world
                            .move_to_time_marker(arg(2))
                            .ok_or_else(|| format!("cmd time set: {} the judge cannot read as a time", arg(2)))?;
                    }
                }
            }
            // `WeatherCommand` → `MinecraftServer.setWeatherParameters` → the sky's five numbers
            // ([`SimWorld::weather_command`]); the levels ramp toward the switches in the tick.
            "weather" => {
                let verb = match arg(1) {
                    "clear" => law::weather::WeatherVerb::Clear,
                    "rain" => law::weather::WeatherVerb::Rain,
                    "thunder" => law::weather::WeatherVerb::Thunder,
                    other => return Err(format!("cmd weather: {other} the judge cannot read as weather")),
                };
                let duration = match arg(2) {
                    "" => None,
                    d => Some(d.parse::<i32>().map_err(|_| format!("cmd weather: duration {d} the judge cannot read"))?),
                };
                self.world.weather_command(verb, duration);
            }
            other => return Err(format!("cmd {other}: the judge cannot play it")),
        }
        Ok(())
    }

    /// The bodies a command's target names, by the list the judge holds: `@e` with an optional
    /// `type=` and `limit=`, and `@p`/`@a` for the scenario's one player — the law holds it as a
    /// body, so it is no longer a selector with nothing behind it. `@p` sorts by distance, which the
    /// law does not compute: one match is no sort, more than one is refused by name. `@r`, `@n`,
    /// `@s` and a name name no body: refused by name too.
    fn targets(&self, verb: &str, selector: Option<&str>) -> Result<Vec<usize>, String> {
        let Some(selector) = selector else {
            return Err(format!("cmd {verb}: no target the law can read"));
        };
        let (base, args) = match selector.split_once('[') {
            Some((b, rest)) => (b, rest.trim_end_matches(']')),
            None => (selector, ""),
        };
        if !matches!(base, "@e" | "@p" | "@a") {
            return Err(format!("cmd {verb}: {selector} names no body the law holds (no distance sort, no name lookup)"));
        }
        let mut kind: Option<&str> = None;
        let mut limit: Option<usize> = None;
        for a in args.split(',').filter(|a| !a.is_empty()) {
            let Some((key, value)) = a.split_once('=') else {
                return Err(format!("cmd {verb}: selector {a}: the judge cannot read it"));
            };
            match key {
                "type" => kind = Some(value.trim_start_matches("minecraft:")),
                "limit" => limit = value.parse().ok(),
                other => return Err(format!("cmd {verb}: selector {other} the judge cannot read")),
            }
        }
        // A player selector names the players and nothing else; `@e` names every body the law holds,
        // players included, which is what the jar's own `@e` does.
        let kind = match base {
            "@e" => kind,
            _ => Some("player"),
        };
        let found: Vec<usize> = self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, (k, _))| kind.map_or(true, |want| *k == want))
            .map(|(i, _)| i)
            .collect();
        if let Some(limit) = limit {
            if found.len() > limit {
                return Err(format!(
                    "cmd {verb}: {selector} names {} bodies, and the law cannot sort them by distance",
                    found.len()
                ));
            }
        }
        if base == "@p" && found.len() > 1 {
            return Err(format!("cmd {verb}: {selector} names {} players, and the law cannot sort them by distance", found.len()));
        }
        Ok(found)
    }

    /// `KillCommand` for one body: a living body dies (`Entity.kill` is `hurt(genericKill,
    /// Float.MAX_VALUE)`, so its health is spent), and a plain entity is discarded
    /// (`Entity.kill` is `remove(KILLED)`). The game keeps listing a dying body for its death ticks,
    /// which is why the law's death and its removal are two fields.
    fn discard(&mut self, i: usize) -> Result<(), String> {
        match self.entities[i].1 {
            Held::Falling(i) => self.world.set_falling_removed(i, true),
            Held::Living(i) => {
                self.world.set_living_health(i, 0.0);
                self.world.set_living_alive(i, false);
            }
            Held::Boat(i) => self.world.set_boat_removed(i, true),
            Held::Pearl(i) => self.world.set_pearl_removed(i, true),
            Held::Item(i) => self.world.set_item_removed(i, true),
            Held::Cart(i) => self.world.set_cart_removed(i, true),
            Held::Arrow(i) => self.world.set_arrow_removed(i, true),
            Held::Tnt(i) => self.world.set_tnt_removed(i, true),
            Held::Bullet(i) => self.world.set_bullet_removed(i, true),
            // `Entity.kill` on a player is `hurt(genericKill, Float.MAX_VALUE)`: the health is spent
            // and the body stays listed for its death ticks, as a mob's does.
            Held::Player => {
                if let Some(p) = self.world.player.as_mut() { p.state.health = 0.0; }
            }
        }
        Ok(())
    }

    /// `DamageCommand`: the body's own `hurtServer(level, source, amount)`. A living body takes
    /// [`law::sim::SimWorld::hurt_living`] — the hold, the health, the hurt sound's two draws, and the
    /// dragon's own gate in front of them; a crystal its own rule. The player's chain (armour,
    /// effects, the totem) is another module's row, so on the player the judge writes the amount.
    fn hurt(&mut self, i: usize, amount: f32, attacker: law::dragon::Attacker, verb: &str) -> Result<(), String> {
        match self.entities[i].1 {
            // `EndCrystal.hurtServer`: the crystal's own rule, the blow and the burst.
            Held::Living(body) if self.entities[i].0 == "end_crystal" => {
                self.world.hurt_end_crystal(body, false);
            }
            Held::Living(body) => {
                self.world.hurt_living(body, amount, attacker);
            }
            Held::Player => {
                let p = self.world.player.as_mut().expect("a placed player");
                p.state.health = (p.state.health - amount).max(0.0);
            }
            _ => return Err(format!("cmd {verb}: {} is not a living body", self.entities[i].0)),
        }
        Ok(())
    }

    /// `data merge entity <target> <nbt>`: the tags the law's body has a field for are written —
    /// `Motion` and `Pos` on any body, `Health` on a living one. The law holds no NBT, so a tag it has
    /// no field for is dropped and the game names what it did.
    fn merge(&mut self, i: usize, nbt: &str) {
        let motion = nbt_vec(nbt, "Motion");
        let pos = nbt_vec(nbt, "Pos");
        let health = nbt_field(nbt, "Health").and_then(|v| nbt_number(v));
        match self.entities[i].1 {
            Held::Falling(b) => {
                if let Some(m) = motion { self.world.set_falling_vel(b, m); }
                if let Some(p) = pos { self.world.set_falling_pos(b, p); }
            }
            Held::Living(b) => {
                if let Some(m) = motion { self.world.set_living_vel(b, m); }
                if let Some(p) = pos { self.world.set_living_pos(b, p); }
                if let Some(h) = health {
                    let h = h as f32;
                    self.world.set_living_health(b, h);
                    self.world.set_living_alive(b, h > 0.0);
                }
            }
            Held::Boat(b) => {
                if let Some(m) = motion { self.world.set_boat_vel(b, m); }
                if let Some(p) = pos { self.world.set_boat_pos(b, p); }
            }
            Held::Pearl(b) => {
                if let Some(m) = motion { self.world.set_pearl_vel(b, m); }
                if let Some(p) = pos { self.world.set_pearl_pos(b, p); }
            }
            Held::Item(b) => {
                if let Some(m) = motion { self.world.set_item_vel(b, m); }
                if let Some(p) = pos { self.world.set_item_pos(b, p); }
            }
            Held::Cart(b) => {
                if let Some(m) = motion { self.world.set_cart_vel(b, m); }
                if let Some(p) = pos { self.world.set_cart_pos(b, p); }
            }
            Held::Arrow(b) => {
                if let Some(m) = motion { self.world.set_arrow_vel(b, m); }
                if let Some(p) = pos { self.world.set_arrow_pos(b, p); }
            }
            Held::Tnt(b) => {
                if let Some(m) = motion { self.world.set_tnt_vel(b, m); }
                if let Some(p) = pos { self.world.set_tnt_pos(b, p); }
            }
            Held::Bullet(b) => {
                if let Some(m) = motion { self.world.set_bullet_vel(b, m); }
                if let Some(p) = pos { self.world.set_bullet_pos(b, p); }
            }
            Held::Player => {
                let p = self.world.player.as_mut().expect("a placed player");
                if let Some(m) = motion { p.state.velocity = m; }
                if let Some(pos) = pos { p.state.position = pos; }
                if let Some(h) = health { p.state.health = h as f32; }
            }
        }
    }

    fn put(&mut self, pos: BlockPos, id: StateId, flags: i32) {
        // The same call nature makes: `Level.setBlock(pos, state, flags)`. Even the build's flags
        // (`2|16|32`: no neighbour or shape updates, no drops) still run `onPlace`, so a built sand
        // schedules its fall exactly as the server's does.
        self.world.set_cell_with_flags(pos, id, flags);
    }

    /// New bodies the world made appear in the law's vectors; they join the appearance order at the
    /// tick's end, as nature's do (`Nature.java` numbers a body the first time `getAllEntities`
    /// lists it, and the level lists in id order: `EntityLookup.byId` is insertion-ordered, and an id
    /// is taken at construction). Every vector a body can be born into is walked — a pearl the hand
    /// throws, an arrow a bow looses, TNT a fire lights, a mob the world spawns — and the tick's new
    /// bodies join by `Entity.getId`, so an item dropped by a falling block that landed takes its
    /// number after the falling blocks born before it and before the ones born after it. A body whose
    /// kind holds no id in the law (a pearl, an arrow, a mob) joins first, in its
    /// vector's order: the hands that make them act before the tick's pass, as the packets do. A body
    /// born and discarded inside one tick — concrete powder that falls into water and lands as
    /// concrete in its first tick, a drop merged at once — was never listed by the level, so it takes
    /// no number and moves no later body of its kind. The bodies the scenario summoned are already
    /// held and are skipped.
    fn adopt(&mut self) {
        let held: std::collections::HashSet<Held> = self.entities.iter().map(|(_, h)| *h).collect();
        let w = &self.world;
        let mut born: Vec<(Option<i32>, &'static str, Held)> = vec![];
        let mut walk = |seen: &mut usize, len: usize, body: &dyn Fn(usize) -> Option<(Option<i32>, &'static str, Held)>| {
            for i in *seen..len {
                if let Some(b) = body(i).filter(|b| !held.contains(&b.2)) {
                    born.push(b);
                }
            }
            *seen = len;
        };
        let s = &mut self.seen;
        walk(&mut s[0], w.falling_len(), &|i| {
            (!w.falling_removed(i)).then_some((Some(w.falling_id(i)), "falling_block", Held::Falling(i)))
        });
        walk(&mut s[1], w.item_len(), &|i| {
            (!w.item_removed(i)).then_some((Some(w.item_id(i)), "item", Held::Item(i)))
        });
        walk(&mut s[2], w.tnt_len(), &|i| {
            (!w.tnt_removed(i)).then_some((Some(w.tnt_id(i)), "tnt", Held::Tnt(i)))
        });
        walk(&mut s[3], w.pearl_len(), &|i| (!w.pearl_removed(i)).then_some((None, w.pearl_kind(i).name(), Held::Pearl(i))));
        walk(&mut s[4], w.arrow_len(), &|i| (!w.arrow_removed(i)).then_some((None, "arrow", Held::Arrow(i))));
        walk(&mut s[5], w.living_len(), &|i| {
            (!w.living_removed(i)).then(|| (None, leak(w.living_kind(i).trim_start_matches("minecraft:")), Held::Living(i)))
        });
        walk(&mut s[6], w.bullet_len(), &|i| (!w.bullet_removed(i)).then_some((None, "shulker_bullet", Held::Bullet(i))));
        born.sort_by_key(|b| b.0);
        for (_, kind, h) in born {
            self.entities.push((kind, h));
        }
    }

    fn entity_line(&self, t: i64, n: usize) -> String {
        let (kind, held) = self.entities[n];
        let (p, v, yaw, ground, removed, random) = match held {
            Held::Falling(i) => {
                (
                    self.world.falling_pos(i),
                    self.world.falling_vel(i),
                    self.world.falling_yaw(i),
                    self.world.falling_on_ground(i),
                    self.world.falling_removed(i),
                    format!("{:x}", self.world.falling_random_state(i)),
                )
            }
            Held::Living(i) => {
                (
                    self.world.living_pos(i),
                    self.world.living_vel(i),
                    self.world.living_yaw(i),
                    self.world.living_on_ground(i),
                    self.world.living_removed(i),
                    format!("{:x}", self.world.living_random_state(i)),
                )
            }
            // A boat's `Entity.random` is not a field of the law's body yet, and the game's boat does
            // draw from it (292 LCG steps by the third tick in water, the boat's own water physics):
            // the `-` says so, and the comparison skips the field rather than passing it.
            Held::Boat(i) => {
                let b = self.world.boat_body(i);
                (b.boat.position, b.boat.velocity, b.boat.yaw, b.on_ground, self.world.boat_removed(i), "-".to_owned())
            }
            Held::Pearl(i) => {
                let p = self.world.pearl_state(i);
                (p.pos, p.vel, p.yaw, p.on_ground, self.world.pearl_removed(i), format!("{:x}", self.world.pearl_random_state(i)))
            }
            Held::Item(i) => {
                (
                    self.world.item_pos(i),
                    self.world.item_vel(i),
                    self.world.item_yaw(i),
                    self.world.item_on_ground(i),
                    self.world.item_removed(i),
                    format!("{:x}", self.world.item_random_state(i)),
                )
            }
            Held::Cart(i) => {
                (
                    self.world.cart_pos(i),
                    self.world.cart_vel(i),
                    self.world.cart_facing(i).yaw,
                    self.world.cart_on_ground(i),
                    self.world.cart_removed(i),
                    format!("{:x}", self.world.cart_random_state(i)),
                )
            }
            // `Entity.onGround` is written by `Entity.move` alone, and an arrow's `stepMoveAndHit`
            // places it with `setPos`: stuck in a wall or a floor, it is never on the ground.
            Held::Arrow(i) => {
                let a = self.world.arrow_state(i);
                (a.pos, a.vel, self.world.arrow_yaw(i), false, self.world.arrow_removed(i), format!("{:x}", self.world.arrow_random_state(i)))
            }
            Held::Bullet(i) => {
                let b = self.world.bullet_state(i);
                (b.pos, b.vel, self.world.bullet_yaw(i), false, self.world.bullet_removed(i), format!("{:x}", self.world.bullet_random_state(i)))
            }
            // `PrimedTnt` holds no rotation: its yaw is the constructor's zero.
            Held::Tnt(i) => {
                (
                    self.world.tnt_pos(i),
                    self.world.tnt_vel(i),
                    0.0,
                    self.world.tnt_on_ground(i),
                    self.world.tnt_removed(i),
                    format!("{:x}", self.world.tnt_random_state(i)),
                )
            }
            // The player's own body: `PlayerState` carries the position, velocity, rotation, ground
            // flag and the body's random, and the tick writes them all.
            Held::Player => {
                let p = self.world.player.as_ref().expect("a placed player");
                let s = &p.state;
                (s.position, s.velocity, s.yaw, s.on_ground, p.removed, format!("{:x}", p.random.state()))
            }
        };
        format!(
            "E {t} {n} {kind} {} {} {} {} {} {} {:08x} {} {} {random}",
            hex(p.x), hex(p.y), hex(p.z), hex(v.x), hex(v.y), hex(v.z), yaw.to_bits(), ground as u8, removed as u8
        )
    }

    /// The body's state, beside the `E` row above: the paths the law models and their values, in the
    /// game's spelling, so nature's `N` line of the same path can be held to it. A path a mechanism of
    /// `SimWorld` writes and nothing else is counted as unjudged, and the frontier carries it; a lane
    /// that ports a mechanism adds its path here - never a harness change per field.
    ///
    /// A falling block's own state is [`law::sim::FallingEntity`]'s fields, which the flight already
    /// writes: `Time` (`FallingBlockEntity.time`, the flight's age), `fall_distance` (the `Entity`
    /// field it carries, which the game serializes as a double), the block it carries
    /// (`BlockState.Name`), and the landing's hurt row (`HurtEntities`, `FallHurtAmount`,
    /// `FallHurtMax`) with the two drop flags.
    ///
    /// `JUDGE_MODEL=health` is the negative control, as `JUDGE_NO_SEEDS` is for the seeds: the judge
    /// claims the body's health while the law applies no damage, so the scenarios where the game
    /// damages a body must FAIL naming `Health`. A comparison that can never fail is not a comparison.
    fn state_of(&self, n: usize) -> Vec<(&'static str, String)> {
        let held = self.entities[n].1;
        // The level lists a body until the tick it is removed, and a body discarded during a tick is
        // gone from the trace at that tick's end: its state is not held to the last one the game
        // printed while it stood there.
        let listed = match held {
            Held::Falling(i) => !self.world.falling_removed(i),
            Held::Living(i) => !self.world.living_removed(i),
            Held::Item(i) => !self.world.item_removed(i),
            Held::Boat(i) => !self.world.boat_removed(i),
            Held::Pearl(i) => !self.world.pearl_removed(i),
            Held::Cart(i) => !self.world.cart_removed(i),
            Held::Arrow(i) => !self.world.arrow_removed(i),
            Held::Tnt(i) => !self.world.tnt_removed(i),
            Held::Bullet(i) => !self.world.bullet_removed(i),
            // The scenario's player is never removed: it is the level's body for the whole run.
            Held::Player => true,
        };
        if !listed {
            return vec![];
        }
        match (std::env::var("JUDGE_MODEL").ok().as_deref(), held) {
            (Some("health"), Held::Living(i)) => vec![("Health", float_text(self.world.living_health(i)))],
            (_, Held::Falling(i)) => {
                let fc = self.world.falling_cold(i);
                let mut paths = vec![
                    ("Time", self.world.falling_time(i).to_string()),
                    ("fall_distance", double_text(self.world.falling_fall_distance(i))),
                    ("BlockState.Name", block_name(fc.cell)),
                    ("HurtEntities", flag_text(fc.hurt_entities)),
                    ("FallHurtAmount", float_text(fc.fall_damage_per_distance)),
                    ("FallHurtMax", fc.fall_damage_max.to_string()),
                    ("CancelDrop", flag_text(fc.cancel_drop)),
                    ("DropItem", flag_text(fc.drop_item)),
                ];
                // The carried state's properties, as the game serializes them beside its name.
                for (property, value) in state_properties(fc.cell) {
                    paths.push((leak(&format!("BlockState.Properties.{property}")), value));
                }
                paths
            }
            (_, Held::Player) => player_state(self.world.player.as_ref().expect("a placed player")),
            _ => vec![],
        }
    }
}

/// The hand a verb names: `main` or `off`, `InteractionHand`'s two.
fn hand(word: Option<&String>) -> Result<law::interact::Hand, String> {
    match word.map(String::as_str) {
        Some("main") | None => Ok(law::interact::Hand::Main),
        Some("off") => Ok(law::interact::Hand::Off),
        Some(other) => Err(format!("hand {other}: the judge reads main or off")),
    }
}

/// Java's `Float.toString` spelling, which is what the game writes into the trace: `20.0`, not `20`.
fn float_text(f: f32) -> String {
    let s = format!("{f:?}");
    if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
}

/// `Double.toString`'s spelling for the paths the game writes as doubles (`fall_distance`): the
/// game's field is a `float` it widens, so the law's value is widened from the `f32` it stores.
fn double_text(d: f64) -> String {
    let s = format!("{d:?}");
    if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
}

/// A tag written from a boolean prints as the game's own `0`/`1`: `HurtEntities 1`, not `true`.
fn flag_text(b: bool) -> String {
    if b { "1".to_owned() } else { "0".to_owned() }
}

/// `BlockState.Name`: the block's registry name, without the properties `describe` appends.
fn block_name(cell: StateId) -> String {
    cell.describe().split('[').next().unwrap_or_default().to_owned()
}

/// The properties `describe` appends, in its own spelling: `facing=north,dusted=false` becomes
/// `("facing", "north")` and `("dusted", "0")` — a boolean property prints as the `0`/`1` the game's
/// writer gives it, a block's other properties by their name.
fn state_properties(cell: StateId) -> Vec<(String, String)> {
    let described = cell.describe();
    let Some((_, rest)) = described.split_once('[') else { return vec![] };
    rest.trim_end_matches(']')
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| {
            let value = match v {
                "true" => "1".to_owned(),
                "false" => "0".to_owned(),
                other => other.to_owned(),
            };
            (k.to_owned(), value)
        })
        .collect()
}

/// The player's state as the game serializes it, for the paths the law's body models: its health,
/// its breath, the food bar `FoodData.tick` keeps, the fall distance it walks off, and the slots a
/// client filled. Every name is the game's own (`saveWithoutId`'s), so the comparison holds the law
/// to what nature printed under the same name.
///
/// `Fire` is not here: the game writes the player's fire grace (`-20`, every server tick) and the
/// law's row for it (`player::apply_effects_fire_tail`) has no caller, so the path is counted as
/// unjudged — the frontier's list — rather than claimed and failed on every player scenario.
fn player_state(p: &law::sim::SimPlayer) -> Vec<(&'static str, String)> {
    let s = &p.state;
    let mut out: Vec<(&'static str, String)> = vec![
        ("Health", float_text(s.health)),
        ("Air", s.air.to_string()),
        ("foodLevel", s.food_level.to_string()),
        ("foodSaturationLevel", float_text(s.saturation)),
        ("foodExhaustionLevel", float_text(s.exhaustion)),
        ("foodTickTimer", s.food_tick_timer.to_string()),
        ("fall_distance", double_text(s.fall_distance)),
        ("SelectedItemSlot", p.selected.to_string()),
    ];
    // `Inventory.save` writes the stacks it holds in slot order, and an index is a position in
    // that list, not a slot number: the slot's own number prints as `Slot`.
    for (i, (slot, stack)) in p.inventory().into_iter().enumerate() {
        out.push((leak(&format!("Inventory[{i}].Slot")), slot.to_string()));
        out.push((leak(&format!("Inventory[{i}].count")), stack.count.to_string()));
        out.push((leak(&format!("Inventory[{i}].id")), stack.item.to_owned()));
    }
    out
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

/// Nature's seeds by `(kind, birth)`, twins in nature's listing order.
type Seeds = HashMap<(String, String), std::collections::VecDeque<i64>>;

/// `String.hashCode` then `Math.floorMod(hash, POOL)` — the region `Nature.Scenario` assigns a
/// scenario by its file name (POOL = 16, STRIDE = 2048).
fn region_of(name: &str) -> i32 {
    let mut h: i32 = 0;
    for c in name.chars() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h.rem_euclid(16)
}

/// The chunk rectangle a scenario's own load forces, as `Nature.Scenario.run` computes it from
/// the traced box and the origin: `(ox + x0 − 16) >> 4 .. (ox + x1 + 16) >> 4`, and the same in z.
fn own_rect(s: &Scenario, ox: i32, oz: i32) -> (i32, i32, i32, i32) {
    (
        (ox + s.box_lo[0] - 16) >> 4,
        (ox + s.box_hi[0] + 16) >> 4,
        (oz + s.box_lo[2] - 16) >> 4,
        (oz + s.box_hi[2] + 16) >> 4,
    )
}

/// Plays the scenario on the law; the trace in nature's format, the paths the law models for each
/// body and tick, or the refusal. `pool` is the batch's region rectangle for a pooled scenario
/// (`None` in single-scenario mode, where the scenario's own rectangle stands in).
fn play(s: &Scenario, start_time: i64, ox: i32, oz: i32, mut seeds: Seeds, pool: Option<(i32, i32, i32, i32)>) -> Result<(Vec<String>, States), String> {
    let dim = match s.dim.as_str() {
        "overworld" | "minecraft:overworld" => Dim::Overworld,
        "the_nether" | "minecraft:the_nether" => Dim::Nether,
        "the_end" | "minecraft:the_end" => Dim::End,
        other => return Err(format!("dim {other}: the law knows the overworld, the nether and the end")),
    };
    let base = BoxWorld::default();
    let mut law = Law { world: SimWorld::new(&base), entities: vec![], seen: [0; 7], ox, oz };
    law.world.game_time = start_time;
    // The level every op plays in: its surface row, and the End's fight a crystal's tick reads.
    law.world.enter_level(&s.dim).ok_or_else(|| format!("dim {}: no level the law knows", s.dim))?;
    // The level's random, seeded as nature seeds it before the build; each body's from its `R` line.
    law.world.set_seed(s.seed);
    // Nature's boot gamerules: `random_tick_speed 0`, `spawn_mobs false` and `advance_weather
    // false` (Nature.java's boot list; time is held too) — the weather rule gates only the sky's
    // timer draws, its levels still ramp.
    law.world.random_tick_speed = 0;
    law.world.spawn_mobs = false;
    law.world.advance_weather = false;
    // The chunks nature loads and ticks. A pooled scenario's region rectangle is the pool's union
    // over the batch (`Nature.Pool`); another level's or the arena's is its own load, the arena's
    // the fight's own 19×19. Every chunk takes FORCED and PLAYER_SIMULATION with radius 2 — both
    // ticket level 31, so one entry each.
    let pooled = !s.arena && (s.dim == "overworld" || s.dim == "minecraft:overworld");
    let rect = if s.arena {
        Some((-9, 9, -9, 9))
    } else if pooled {
        // Single-scenario mode has no batch to union: the scenario's own rectangle (for the one
        // region-0 scenario with a player it is the union entire).
        Some(pool.unwrap_or_else(|| own_rect(s, ox, oz)))
    } else {
        Some(own_rect(s, ox, oz))
    };
    if let Some((cx0, cx1, cz0, cz1)) = rect {
        for cx in cx0..=cx1 {
            for cz in cz0..=cz1 {
                law.world.add_chunk_ticket((cx, cz), 31);
            }
        }
    }
    let mut seeded = 0usize;
    // `freshFight`: the End's fight at `BlockPos.ZERO`, made where nature makes it (after the level's
    // seed, before the build); the dragon is the fight's first tick's, and `adopt` lists it. The
    // island, its spikes' crystals and the arena's player are worldgen and nature's setup, which
    // `setup_end_arena` now makes ([`SimWorld::worldgen_end_arena`]); the player is registered here
    // because `adopt` walks the entity vectors and a server player is not in the level's list.
    if s.arena {
        law.world.setup_end_arena([0, 0, 0]);
        if law.world.player.is_some() {
            law.entities.push(("player", Held::Player));
        }
    }
    // The flat preset is the overworld's: the nether and the end hold what the scenario builds.
    if dim == Dim::Overworld {
        flat(&mut law.world, [s.box_lo[0] + ox, 0, s.box_lo[2] + oz], [s.box_hi[0] + ox, 0, s.box_hi[2] + oz])?;
    }
    for w in &s.build {
        law.op(w, 2 | 16 | 32)?;
    }
    if s.arena {
        // `arenaPlayer(16, 16)`: the login registers the origin chunk, then the teleport stands
        // the body at (16.5, top, 16.5). The island is worldgen the law does not make, so the top
        // is the law's own column read; the chunk tick reads only x and z, and the body itself is
        // nature's setup (the same class of parting as the island).
        let top = (law.world.min_y..=law.world.max_y)
            .rev()
            .find(|&y| !law.world.cell([16, y, 16]).is_air())
            .unwrap_or(law.world.min_y);
        law.world.register_player((0, 0), Vec3::new(16.5, top as f64, 16.5));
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
        // A rule the law's body refused by name: the scenario cannot be played past it, so the
        // verdict names the rule instead of a parting nobody can act on.
        if let Some(rule) = law.world.player.as_ref().and_then(|p| p.refused.clone()) {
            return Err(format!("player: {rule}"));
        }
        law.adopt();
        while seeded < law.entities.len() {
            let (kind, held) = law.entities[seeded];
            let line = law.entity_line(t, seeded);
            let w: Vec<&str> = line.split_whitespace().collect();
            let birth = format!("t{t}@{},{},{}", f64_of(w[4]), f64_of(w[5]), f64_of(w[6]));
            // JUDGE_NO_SEEDS: the negative control, the law with its default seeds; it must part where a roll decides.
            let seed = seeds.get_mut(&(kind.to_owned(), birth)).and_then(|q| q.pop_front());
            if let Some(seed) = seed.filter(|_| std::env::var_os("JUDGE_NO_SEEDS").is_none()) {
                match held {
                    Held::Falling(i) => law.world.set_falling_random_seed(i, seed),
                    Held::Living(i) => law.world.set_living_random_seed(i, seed),
                    Held::Item(i) => law.world.set_item_random_seed(i, seed),
                    Held::Boat(_) => {}
                    Held::Pearl(i) => law.world.set_pearl_random_seed(i, seed),
                    Held::Cart(i) => law.world.set_cart_random_seed(i, seed),
                    Held::Arrow(i) => law.world.set_arrow_random_seed(i, seed),
                    Held::Tnt(i) => law.world.set_tnt_random_seed(i, seed),
                    Held::Bullet(i) => law.world.set_bullet_random_seed(i, seed),
                    Held::Player => {
                        if let Some(p) = law.world.player.as_mut() { p.random.set_seed(seed); }
                    }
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

fn judge_one(scenario: &str, trace: &str, print: bool, pool: &HashMap<String, (i32, i32, i32, i32)>) -> (String, Verdict) {
    let s = parse_scenario(scenario);
    let verdict = |word, reason: String, partings| Verdict { word, reason, partings, unjudged: vec![] };
    let Some((start, ox, oz, nature)) = nature_lines(trace, &s.name) else {
        return (s.name, verdict("NO-NATURE", "the trace holds no run of it".into(), vec![]));
    };
    // An `X` line is nature's own refusal: the server threw playing the scenario, so the run holds
    // nothing to hold the law to, whatever the law does with it.
    if let Some(x) = trace.lines().find(|l| l.starts_with("X ") && l.split_whitespace().nth(1) == Some(s.name.as_str())) {
        let why = x.splitn(3, ' ').nth(2).unwrap_or("").to_owned();
        return (s.name, verdict("NO-NATURE", format!("nature could not play it: {why}"), vec![]));
    }
    let (law, law_state) = match play(&s, start, ox, oz, nature_seeds(&nature), pool.get(&s.name).copied()) {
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
    // The pool's region rectangles, unioned over the batch as `Nature.Pool` unions them over the
    // scenarios one server runs: a pooled scenario forces its region's whole rectangle, so the
    // ticking-chunk set — and the shuffle the level's random feels — is the batch's, not one
    // scenario's.
    let mut pool: HashMap<String, (i32, i32, i32, i32)> = HashMap::new();
    {
        let mut rects: HashMap<i32, (i32, i32, i32, i32)> = HashMap::new();
        let mut regions: Vec<(String, i32)> = Vec::new();
        for (scenario, _) in &work {
            let s = parse_scenario(scenario);
            if s.arena || (s.dim != "overworld" && s.dim != "minecraft:overworld") {
                continue;
            }
            let r = region_of(&s.name);
            let (cx0, cx1, cz0, cz1) = own_rect(&s, 2048 * (r % 16), 2048 * (r / 16));
            let e = rects.entry(r).or_insert((cx0, cx1, cz0, cz1));
            e.0 = e.0.min(cx0);
            e.1 = e.1.max(cx1);
            e.2 = e.2.min(cz0);
            e.3 = e.3.max(cz1);
            regions.push((s.name, r));
        }
        for (name, r) in regions {
            if let Some(&rect) = rects.get(&r) {
                pool.insert(name, rect);
            }
        }
    }
    let results: Vec<std::sync::Mutex<Option<(String, Verdict)>>> = work.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((scenario, trace)) = work.get(i) else { break };
                let trace = std::fs::read_to_string(trace).unwrap_or_default();
                let one = std::panic::catch_unwind(|| judge_one(scenario, &trace, false, &pool)).unwrap_or_else(|p| {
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
    let (name, v) = judge_one(&args[1], &trace, args.iter().any(|a| a == "--print"), &HashMap::new());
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
/// `E` line gives its type and birth, the key the law finds its own body by. Twins — one cow's
/// leather and beef, dropped at one point in one tick — share a key, so each key holds its seeds in
/// nature's listing order and the law's twins take them in its own, which `adopt` makes the same.
fn nature_seeds(nature: &[String]) -> Seeds {
    let mut seed_of: HashMap<String, i64> = HashMap::new();
    let mut out = Seeds::new();
    for l in nature {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.first() {
            Some(&"R") => {
                seed_of.insert(w[2].to_owned(), u64::from_str_radix(w[3], 16).expect("a seed") as i64);
            }
            Some(&"E") => {
                if let Some(seed) = seed_of.remove(w[2]) {
                    let birth = format!("t{}@{},{},{}", w[1], f64_of(w[4]), f64_of(w[5]), f64_of(w[6]));
                    out.entry((w[3].to_owned(), birth)).or_default().push_back(seed);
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
