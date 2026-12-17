//! The hand witness: what one right click on a block answers and writes (26.2).
//!
//! Every row is a reading of one method body in `server-26.2.jar`, named `jar:<Class.method@a-b>`
//! in its second field, with `a-b` the bytecode offsets `javap -p -c -constants` prints for it.
//! The rows are the click's whole share of the families a hand can meet — lever, button, door,
//! trapdoor, fence gate, bed, respawn anchor, and the stone that answers nothing — and the code
//! here only replays them. The world-visible writes were also watched on the real server: a
//! `use_on` of a stone button writes `powered=true` and releases itself twenty ticks later, a wooden
//! door writes both halves and an iron one nothing, a trapdoor's waterlogged cell owes its water
//! tick, a repeater's `DELAY` cycles `4 -> 1`, a comparator's `MODE` cycles both ways, and a
//! glowstone click raises a respawn anchor `0 -> 1`.
//!
//! A bed and a respawn anchor are not `CellState` families, so `use_without_item` answers `PASS` for
//! them and the rows say so; their own rows are `law::interact::bed_use` and the anchor's
//! `anchor_use_item_on`, which hands the empty-hand click to `player::death::respawn_anchor_use`.

#[path = "support/walk.rs"]
mod walk;

use law::basis::cell::StateId;
use law::interact::*;
use law::BlockPos;

/// A state as the jar's registry spells it: `minecraft:oak_door[facing=north,open=false]`, the
/// properties a row does not name left at the block's default values.
fn state(text: &str) -> StateId {
    let (name, properties) = match text.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']')),
        None => (text, ""),
    };
    let pairs: Vec<(&str, &str)> = properties
        .split(',')
        .filter(|pair| !pair.is_empty())
        .map(|pair| pair.split_once('=').expect("property=value"))
        .collect();
    StateId::parse(name, |want| pairs.iter().find(|(property, _)| *property == want).map(|(_, value)| *value))
        .expect("a registry state")
}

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

fn flag(token: &str) -> bool {
    token == "1"
}

/// A count the row states, or `-1` where the click owes none.
fn absent(token: &str) -> i64 {
    if token == "-" { -1 } else { token.parse().unwrap() }
}

/// A cell as a row spells it: `9 1 8`.
fn pos(text: &str) -> BlockPos {
    let values: Vec<i32> = text.split(' ').map(|value| value.parse().expect("a coordinate")).collect();
    [values[0], values[1], values[2]]
}

fn pos_token(pos: BlockPos) -> String {
    format!("{} {} {}", pos[0], pos[1], pos[2])
}

/// The one write a click makes, as a row spells it: `WROTE:open=true:10:-:1` is the property the
/// click sets, the `setBlock` flags, the water tick it owes (`-` for none) and whether its sound
/// spends one `nextFloat` of the level's random.
fn wrote(cell: StateId, answer: HandUse) -> String {
    match answer {
        HandUse::Pass => "PASS".to_string(),
        HandUse::Answered => "ANSWERED".to_string(),
        HandUse::Pull => "PULL".to_string(),
        HandUse::Press => "PRESS".to_string(),
        HandUse::Wrote { state: written, flags, water_tick, draws } => {
            let changed: Vec<String> = ["facing", "open", "powered"]
                .iter()
                .filter(|name| written.get(name) != cell.get(name))
                .map(|name| format!("{name}={}", written.get(name).expect("the property")))
                .collect();
            format!(
                "WROTE:{}:{flags}:{}:{}",
                if changed.is_empty() { "-".to_string() } else { changed.join(",") },
                water_tick.map(|tick| tick.to_string()).unwrap_or_else(|| "-".to_string()),
                draws as u8,
            )
        }
    }
}

/// The observations: one row per reading, the provenance second.
const ROWS: &str = r##"
# PROVENANCE, second field: `jar:<Class.method@a-b>`, read with `javap -p -c -constants` from
# D:/path-tracing-lab/server/versions/26.2/server-26.2.jar; `derived:<file:line>` for a rule already
# in this crate. A direction is `N`, `S`, `E`, `W`, `UP`, `DOWN`; `-` is nothing; a flag is `1`/`0`.
#
# HAND prov cell look answer
#     one click on `cell` by a player looking `look` (server side, may build, main hand). The answer
#     is `PASS`, `ANSWERED`, `PULL`, `PRESS`, or `WROTE:<prop=value,...>:<flags>:<water tick>:<draws>`
#     — the properties the click changes on its own state, the `setBlock` flags, the water tick it
#     owes and whether the class's sound spends one `nextFloat` of the level's random.
# OPENABLE prov block want     can the hand open this material at all (`BlockSetType.canOpenByHand`)
# BED prov part facing occupied other bed_rule villager answer
#     `BedBlock.useWithoutItem`: a click at (9,1,9); `other` is whether the half the facing names is
#     the same bed, `bed_rule` the level's own row (`DARK` = `CAN_SLEEP_WHEN_DARK`, `EXPLODES`), and
#     `villager` the sleeper in the head. The answer is `NOTHING`, `EXPLODES:<head>:<foot>:<power>`,
#     `OCCUPIED:<kicked>` or `SLEEP:<head>`.
# FUEL prov item want                   `isRespawnFuel`: glowstone and nothing else
# ANCHOR_ITEM prov held off charges hand answer
#     `useItemOn`: fuel / off-hand fuel / the empty-hand click. The charge band is
#     `player::death::respawn_anchor_charge`'s row and the empty-hand answer is
#     `player::death::respawn_anchor_use`'s, so neither is spelled again here.
# HOLD prov seconds ticks               `Consumable.consumeTicks` over the item's own seconds.
# USE prov hold has_food always_eat swappable blocks kinetic food invulnerable answer
#     a right click in the air. `hold` is the consumable's own seconds (`-` for none), the three
#     flags are `FOOD`, `FoodProperties.canAlwaysEat` and `EQUIPPABLE.swappable`, `blocks`/`kinetic`
#     are the two components that hold for `Item.getUseDuration`'s 72000, `food` is the bar the
#     click is gated on and `invulnerable` a creative player's ability. The answer is `REFUSED`,
#     `HOLD:<ticks>`, `CONSUMED`, `EQUIPPED` or `PASS`.
# EAT prov food saturation nutrition baked want_food want_sat
#     the finish, `FoodData.add`: the bar and the saturation before, the two amounts the item gives,
#     and the pair after.
#
# The rows below, family by family.

# A lever pulls for any hand and spends nothing; the pull itself is `lever_events`.
HAND	jar:LeverBlock.useWithoutItem@0-58	minecraft:lever[face=wall,facing=north,powered=false]	N	PULL
HAND	jar:LeverBlock.useWithoutItem@0-58	minecraft:lever[face=floor,facing=north,powered=true]	N	PULL

# A button refuses while it is pressed and presses when it is idle (the pulse is `world_hooks`'s).
HAND	jar:ButtonBlock.useWithoutItem@0-32	minecraft:stone_button[face=wall,facing=north,powered=false]	N	PRESS
HAND	jar:ButtonBlock.useWithoutItem@0-32	minecraft:stone_button[face=wall,facing=north,powered=true]	N	ANSWERED
HAND	jar:ButtonBlock.useWithoutItem@0-32	minecraft:oak_button[face=ceiling,facing=east,powered=false]	N	PRESS

# A door toggles `OPEN` with flags 10 and a pitched click; the iron door never reaches its toggle.
HAND	jar:DoorBlock.useWithoutItem@0-82	minecraft:oak_door[facing=north,half=lower,open=false]	N	WROTE:open=true:10:-:1
HAND	jar:DoorBlock.useWithoutItem@0-82	minecraft:oak_door[facing=north,half=upper,open=true]	N	WROTE:open=false:10:-:1
HAND	jar:DoorBlock.useWithoutItem@0-82	minecraft:copper_door[facing=north,half=lower,open=false]	N	WROTE:open=true:10:-:1
HAND	jar:DoorBlock.useWithoutItem@0-82	minecraft:iron_door[facing=north,half=lower,open=false]	N	PASS

# A trapdoor toggles with flags 2 — no announcement, the shape carries the half — and a waterlogged
# one owes the water tick its delay names.
HAND	jar:TrapDoorBlock.useWithoutItem@0-26	minecraft:oak_trapdoor[facing=north,open=false]	N	WROTE:open=true:2:-:1
HAND	jar:TrapDoorBlock.toggle@0-75	minecraft:oak_trapdoor[facing=north,half=top,open=true,waterlogged=true]	N	WROTE:open=false:2:5:1
HAND	jar:TrapDoorBlock.useWithoutItem@0-26	minecraft:copper_trapdoor[facing=north,open=false]	N	WROTE:open=true:2:-:1
HAND	jar:TrapDoorBlock.useWithoutItem@0-26	minecraft:iron_trapdoor[facing=north,open=false]	N	PASS

# A gate never refuses: it closes, or it turns to the player and opens. It turns only when it faces
# away from them, which is `FACING == look.getOpposite()`.
HAND	jar:FenceGateBlock.useWithoutItem@0-186	minecraft:oak_fence_gate[facing=north,open=true]	N	WROTE:open=false:10:-:1
HAND	jar:FenceGateBlock.useWithoutItem@0-186	minecraft:oak_fence_gate[facing=north,open=false]	N	WROTE:open=true:10:-:1
HAND	jar:FenceGateBlock.useWithoutItem@0-186	minecraft:oak_fence_gate[facing=north,open=false]	S	WROTE:facing=south,open=true:10:-:1
HAND	jar:FenceGateBlock.useWithoutItem@0-186	minecraft:oak_fence_gate[facing=east,open=false]	E	WROTE:open=true:10:-:1
HAND	jar:FenceGateBlock.useWithoutItem@0-186	minecraft:oak_fence_gate[facing=east,open=false]	W	WROTE:facing=west,open=true:10:-:1

# Everything the hand table does not decode answers `PASS`: a bed and an anchor have their own rows
# below, and the two diodes have theirs in `redstone::repeater::delay_cycle` and
# `redstone::comparator::cycle_mode`.
HAND	jar:BlockBehaviour.useWithoutItem@0-1	minecraft:stone	N	PASS
HAND	jar:BlockBehaviour.useWithoutItem@0-1	minecraft:red_bed[facing=north,part=foot]	N	PASS
HAND	jar:BlockBehaviour.useWithoutItem@0-1	minecraft:respawn_anchor[charges=0]	N	PASS
HAND	jar:BlockBehaviour.useWithoutItem@0-1	minecraft:repeater[facing=north,delay=1]	N	PASS

# The material column: IRON is the one set type whose doors and trapdoors the hand cannot open.
OPENABLE	jar:BlockSetType.IRON@34-79	iron_door	0
OPENABLE	jar:BlockSetType.IRON@34-79	iron_trapdoor	0
OPENABLE	jar:BlockSetType.COPPER@82-127	copper_door	1
OPENABLE	jar:BlockSetType.COPPER@82-127	copper_trapdoor	1
OPENABLE	jar:BlockSetType.OAK@130-175	oak_door	1
OPENABLE	jar:BlockSetType.OAK@130-175	oak_trapdoor	1

# The bed: the click folds to the head, then the level's bed rule, then `OCCUPIED`, then the sleep.
BED	jar:BedBlock.useWithoutItem@0-240	FOOT	N	0	1	DARK	0	SLEEP:9 1 8
BED	jar:BedBlock.useWithoutItem@0-240	FOOT	N	0	0	DARK	0	NOTHING
BED	jar:BedBlock.useWithoutItem@0-240	FOOT	N	0	1	EXPLODES	0	EXPLODES:9 1 8:9 1 9:5
BED	jar:BedBlock.useWithoutItem@0-240	FOOT	N	1	1	DARK	0	OCCUPIED:0
BED	jar:BedBlock.useWithoutItem@0-240	FOOT	N	1	1	DARK	1	OCCUPIED:1
BED	jar:BedBlock.useWithoutItem@0-240	FOOT	W	0	1	DARK	0	SLEEP:8 1 9
BED	jar:BedBlock.useWithoutItem@0-240	HEAD	W	1	0	DARK	0	OCCUPIED:0
BED	jar:BedBlock.useWithoutItem@0-240	HEAD	N	0	1	DARK	0	SLEEP:9 1 9
BED	jar:BedBlock.useWithoutItem@0-240	HEAD	N	0	1	EXPLODES	0	EXPLODES:9 1 9:9 1 10:5

# The anchor's fuel: glowstone, and nothing else.
FUEL	jar:RespawnAnchorBlock.isRespawnFuel@0-7	minecraft:glowstone	1
FUEL	jar:RespawnAnchorBlock.isRespawnFuel@0-7	minecraft:torch	0
FUEL	jar:RespawnAnchorBlock.isRespawnFuel@0-7	minecraft:glowstone_dust	0

# A fuel click charges while the cell has room; a main hand with no fuel hands the click to the off hand.
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	1	0	0	MAIN	CHARGE:charges=1
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	1	0	3	MAIN	CHARGE:charges=4
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	1	0	4	MAIN	EMPTY
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	0	0	0	MAIN	EMPTY
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	0	1	0	MAIN	OFF_HAND
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	0	1	0	OFF	EMPTY
ANCHOR_ITEM	jar:RespawnAnchorBlock.useItemOn@0-70	0	1	4	MAIN	EMPTY

# The hand in the air. A consumable's countdown is `(int)(seconds * 20.0f)`, the `f2i` truncation, so
# a hundredth of a second under the boundary is nothing at all.
HOLD	jar:Consumable.consumeTicks@0-8	1.6	32
HOLD	jar:Consumable.consumeTicks@0-8	0.8	16
HOLD	jar:Consumable.consumeTicks@0-8	0.02	0

# `Item.use`'s component table, in the jar's order. Bread is `Consumables.DEFAULT_FOOD`'s 1.6 s over
# `Foods.BREAD` (`@99-118`: nutrition 5, saturationModifier 0.6f), so its click starts the 32-tick
# countdown the bread scenario holds from tick 66, and a full belly is the one answer that spends the
# click on nothing. A drink carries no `FOOD` and is never gated by the bar.
USE	jar:Item.use@0-126	1.6	1	0	0	0	0	10	0	HOLD:32
USE	jar:Consumable.canConsume@0-39	1.6	1	0	0	0	0	20	0	REFUSED
USE	jar:Item.use@0-126	1.6	1	0	0	0	0	20	1	HOLD:32
USE	jar:Player.canEat@0-29	1.6	1	1	0	0	0	20	0	HOLD:32
USE	jar:Consumable.canConsume@0-39	1.6	0	0	0	0	0	20	0	HOLD:32
# A shield is `BLOCKS_ATTACKS` and carries no consumable: the raise is `getUseDuration@40-43`'s 72000.
USE	jar:Item.use@70-89	-	0	0	0	1	0	20	0	HOLD:72000
USE	jar:Item.use@90-122	-	0	0	0	0	1	20	0	HOLD:72000
USE	jar:Item.use@35-70	-	0	0	1	0	0	20	0	EQUIPPED
USE	jar:Item.use@123-126	-	0	0	0	0	0	20	0	PASS
USE	jar:Consumable.startConsuming@13-61	0.02	1	0	0	0	0	10	0	CONSUMED

# The finish, `Consumable.onConsume` -> `FoodProperties.onConsume` -> `FoodData.eat(FoodProperties)`:
# the bar moves first and its top is the saturation's, so bread at an empty bar fills the bar to five
# and the saturation to five, not to the six the item names.
EAT	jar:FoodData.add@0-35	10	0.0	5	6.0	15	6.0
EAT	jar:FoodData.add@0-35	0	0.0	5	6.0	5	5.0
EAT	jar:FoodData.add@0-35	19	18.0	5	6.0	20	20.0
"##;

#[test]
fn the_hand_on_a_block_is_one_row_per_family() {
    let mut count = 0usize;
    let table = walk::Table::kinds("interact_witness.rs", ROWS)
        .names(&["kind", "provenance", "a", "b", "c", "d", "e", "f", "g", "h", "i"]);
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
            "HAND" => {
                let cell = state(f[2]);
                let ctx = UseOnContext::server([9, 1, 9], dir(f[3]));
                assert_eq!(wrote(cell, use_without_item(cell, &ctx)), f[4], "{at}: what the click answers");
            }
            "OPENABLE" => {
                assert_eq!(can_open_by_hand(BlockId::of(f[2])), flag(f[3]), "{at}: whether the hand opens it");
            }
            "BED" => {
                let bed = BedState {
                    part: match f[2] {
                        "FOOT" => BedPart::Foot,
                        "HEAD" => BedPart::Head,
                        other => panic!("{at}: bed part {other}"),
                    },
                    facing: dir(f[3]),
                    occupied: flag(f[4]),
                };
                let rule = match f[6] {
                    "DARK" => law::player::death::BedRule::CAN_SLEEP_WHEN_DARK,
                    "EXPLODES" => law::player::death::BedRule::EXPLODES,
                    other => panic!("{at}: bed rule {other}"),
                };
                let level = BedLevel { other_half_is_bed: flag(f[5]), bed_rule: rule, villager_in_bed: flag(f[7]) };
                let ctx = UseOnContext::server([9, 1, 9], Direction::North);
                let answer = match bed_use(bed, level, &ctx) {
                    BedUse::Nothing => "NOTHING".to_string(),
                    BedUse::Explodes { head, foot, power } => {
                        format!("EXPLODES:{}:{}:{power}", pos_token(head), pos_token(foot))
                    }
                    BedUse::Occupied { kicked, .. } => format!("OCCUPIED:{}", kicked as u8),
                    BedUse::Sleep { head } => format!("SLEEP:{}", pos_token(head)),
                };
                assert_eq!(answer, f[8], "{at}: what the bed answers");
            }
            "FUEL" => {
                assert_eq!(anchor_is_fuel(f[2]), flag(f[3]), "{at}: the fuel row");
            }
            "ANCHOR_ITEM" => {
                let hand = if f[5] == "OFF" { Hand::Off } else { Hand::Main };
                let ctx = UseOnContext { hand, ..UseOnContext::server([9, 1, 9], Direction::North) };
                let answer = match anchor_use_item_on(f[4].parse().unwrap(), flag(f[2]), flag(f[3]), &ctx) {
                    AnchorClick::Charge { charges } => format!("CHARGE:charges={charges}"),
                    AnchorClick::OffHandFuel => "OFF_HAND".to_string(),
                    AnchorClick::EmptyHand => "EMPTY".to_string(),
                };
                assert_eq!(answer, f[6], "{at}: what the fuel click answers");
            }
            "HOLD" => {
                let got = law::items::consume_ticks(f[2].parse::<f32>().unwrap());
                assert_eq!(got, f[3].parse::<i32>().unwrap(), "{at}: the countdown the item states");
            }
            "USE" => {
                // The row states the fields the click reads; the amounts the finish writes are the
                // `EAT` rows' business, so the wrapper's own nutrition and saturation stay empty.
                let consumable = (f[2] != "-").then(|| law::items::Consumable {
                    consume_ticks: law::items::consume_ticks(f[2].parse::<f32>().unwrap()),
                    has_food: flag(f[3]),
                    nutrition: 0,
                    saturation: 0.0,
                    can_always_eat: flag(f[4]),
                    use_on_release: false,
                });
                let item = HeldItem {
                    consumable,
                    swappable_equipment: flag(f[5]),
                    blocks_attacks: flag(f[6]),
                    kinetic_weapon: flag(f[7]),
                };
                let answer = match item_use(item, f[8].parse::<i32>().unwrap(), flag(f[9])) {
                    UseStart::Refused => "REFUSED".to_string(),
                    UseStart::Holding { ticks } => format!("HOLD:{ticks}"),
                    UseStart::Consumed => "CONSUMED".to_string(),
                    UseStart::Equipped => "EQUIPPED".to_string(),
                    UseStart::Pass => "PASS".to_string(),
                };
                assert_eq!(answer, f[10], "{at}: what the click starts");
            }
            "EAT" => {
                let (mut food, mut saturation) = (f[2].parse::<i32>().unwrap(), f[3].parse::<f32>().unwrap());
                law::items::eat_food(
                    &mut food,
                    &mut saturation,
                    f[4].parse::<i32>().unwrap(),
                    f[5].parse::<f32>().unwrap(),
                );
                assert_eq!(food, f[6].parse::<i32>().unwrap(), "{at}: the bar the finish leaves");
                assert_eq!(
                    saturation.to_bits(),
                    f[7].parse::<f32>().unwrap().to_bits(),
                    "{at}: the saturation the finish leaves"
                );
            }
            other => panic!("{at}: unknown row kind {other}"),
        }
    }
    assert_eq!(count, 63, "every row of the table is an observation");
}

/// The bed's head is the cell its facing names, and the click's own cell when it lands on the head —
/// the one fold every other bed answer is read after.
#[test]
fn a_bed_click_folds_to_the_head_before_anything_else() {
    let level = BedLevel { other_half_is_bed: true, bed_rule: law::player::death::BedRule::CAN_SLEEP_WHEN_DARK, villager_in_bed: false };
    for (part, facing, clicked, head) in [
        (BedPart::Foot, Direction::North, [9, 1, 9], [9, 1, 8]),
        (BedPart::Foot, Direction::West, [9, 1, 9], [8, 1, 9]),
        (BedPart::Head, Direction::North, [9, 1, 8], [9, 1, 8]),
    ] {
        let bed = BedState { part, facing, occupied: false };
        let ctx = UseOnContext::server(clicked, Direction::North);
        assert_eq!(bed_use(bed, level, &ctx), BedUse::Sleep { head }, "a {part:?} bed facing {facing:?}");
    }
    // A foot whose head is not the bed answers nothing, whatever the level's rule says.
    let foot_alone = BedState { part: BedPart::Foot, facing: Direction::North, occupied: false };
    let ctx = UseOnContext::server([9, 1, 9], Direction::North);
    let no_head = BedLevel { other_half_is_bed: false, ..level };
    assert_eq!(bed_use(foot_alone, no_head, &ctx), BedUse::Nothing);
}

/// A row's cells are one spelling, and the count column reads `-` as nothing.
#[test]
fn a_row_states_its_cells_in_one_spelling() {
    assert_eq!(pos("9 1 8"), [9, 1, 8]);
    assert_eq!(pos_token([9, 1, 8]), "9 1 8");
    assert_eq!(absent("-"), -1);
    assert_eq!(absent("5"), 5);
}

/// The bread scenario's use end to end: `Item.use` starts the countdown, `LivingEntity.updateUsingItem`
/// spends one a tick and completes on the thirty-second, and `Consumable.onConsume` eats the amounts
/// the item states. The bar is the ten the scenario's hunger effect leaves behind.
#[test]
fn a_bread_use_completes_on_its_thirty_second_tick() {
    let bread = law::items::Consumable {
        consume_ticks: law::items::consume_ticks(1.6),
        has_food: true,
        nutrition: 5,
        saturation: law::items::saturation_by_modifier(5, 0.6),
        can_always_eat: false,
        use_on_release: false,
    };
    let item = HeldItem { consumable: Some(bread), swappable_equipment: false, blocks_attacks: false, kinetic_weapon: false };
    let UseStart::Holding { ticks } = item_use(item, 10, false) else { panic!("bread at half a bar is a hold") };
    assert_eq!(ticks, 32, "the countdown `getUseDuration` reads");

    let (mut remaining, mut spent) = (ticks, 0);
    while !law::items::use_item_tick(&mut remaining, false, false) {
        spent += 1;
    }
    assert_eq!(spent, 31, "the eleventh-hour tick is the one that completes");

    let (mut food, mut saturation) = (10, 0.0f32);
    law::items::eat_food(&mut food, &mut saturation, bread.nutrition, bread.saturation);
    assert_eq!(food, 15, "the bar bread raises by five");
    assert_eq!(saturation.to_bits(), 6.0f32.to_bits(), "the saturation it fills");
}
