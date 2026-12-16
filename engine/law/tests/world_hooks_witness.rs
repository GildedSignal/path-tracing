//! Rows 6–9 of `world_hooks`: the beacon, the conduit, the bell and the command block.
//!
//! The rows live in this file, not in `data/world_hooks.tsv`, and that is the one shape this table
//! has: the counted table's total is protected (`tests/jar.rs` pins its 294 rows, executes every one
//! by kind, and refuses a row of a kind it does not know) and `scripts/witnesses.floor` may not
//! rise, so a lane may add a row there only by deleting one. A new family of rows is a new table
//! until the integrator moves the floor.
//!
//! Format, space-separated, the walker's own (`tests/support/walk.rs`); `0`/`1` are booleans and `-`
//! is no effect at all:
//!
//! ```text
//! BEACON_TIER   <power> <levels it needs>                                     getRequiredLevelsFor
//! BEACON_DOSE   <levels> <primary> <secondary|-> <duration> <amplifier> <second power|->   applyEffects
//! BEACON_VALID  <levels> <primary|-> <secondary|-> <valid 0|1>                validateEffects
//! BEACON_BASE   <minY> <y> <full layers, ring 1 first> <levels>              updateBase
//! BEACON_TURN   <gameTime> <beam committed> <levels> <rereads> <lands>        tick's % 80
//! BEACON_SCAN   <lastCheckY> <y> <from> <restart>                            the beam's cursor
//! BEACON_CELLS  <cursor y> <top> <cells this tick>                           BLOCKS_CHECK_PER_TICK
//! BEACON_BOX    <pos x y z> <range> <height> <min x y z> <max x y z>          the reach, in blocks
//! CONDUIT_FRAME <x> <y> <z> <frame 0|1>
//! CONDUIT_FRAME_ALL <cells>                                                  the whole 5x5x5 shell
//! CONDUIT_SIZE  <blocks> <active> <hunting> <effect range>
//! CONDUIT_TURN  <gameTime> <active> <next ambient> <frame> <ambient> <short>
//! CONDUIT_AMBIENT <gameTime> <nextInt(40)> <next ambient>
//! CONDUIT_TARGET <hunting> <present> <alive> <distance squared> <kept>
//! BELL_TICK     <shaking> <ticks> <resonating> <resonation> <raiders> <shaking'> <ticks'>
//!               <resonating'> <resonation'> <ring: none|resonate|action>
//! BELL_HIT      <shaking> <ticks> <shaking'> <ticks'>
//! BELL_EVENT    <shaking> <ticks> <resonating> <resonation> <resonation'>
//! BELL_SEARCH   <gameTime> <lastRing> <has list> <rebuild>
//! COMMAND_TICK  <mode> <condition> <powered> <automatic> <conditional> <mark> <executes>
//!               <zero success> <reschedules> <condition after>
//! COMMAND_MARK  <conditional> <behind: none|zero|some> <condition after>
//! COMMAND_POWER <mode> <automatic> <was powered> <powered> <schedules the tick>
//! COMMAND_CHAIN <chain> <sequence> <powered> <automatic> <conditional> <condition> <performed>
//!               <step: stops|continues|breaks>
//! COMMAND_DELAY <the tick's delay> <max_command_sequence_length>
//! ```
//!
//! Every number is the jar's, read from `server-26.2` with `javap -p -c -constants`:
//! `BeaconBlockEntity` (`tick@18-449`, `updateBase@0-129`, `applyEffects@0-216`,
//! `getRequiredLevelsFor@0-56`, `validateEffects@0-66`, `<clinit>@0-77`), `ConduitBlockEntity`
//! (`serverTick@0-210`, `updateShape@0-295`, `updateHunting@0-20`, `applyEffects@0-183`,
//! `updateDestroyTarget@0-54`, `selectNewTarget@0-42`), `BellBlockEntity` (`tick@0-128`,
//! `triggerEvent@0-33`, `onHit@0-50`, `updateEntities@0-164`) and `CommandBlock`
//! (`neighborChanged@0-40`, `setPoweredAndUpdate@0-55`, `tick@0-181`, `executeChain@0-225`) with
//! `CommandBlockEntity` (`markConditionMet@0-112`, `getMode@0-50`, `scheduleTick@0-33`).
//!
//! Two rows state a shape rather than a number, and they are the ones a re-reading can flip: the
//! beacon re-reads its pyramid only once a beam list is committed (`@388` jumps past the read when
//! the list is empty — the dossier's `§2.1` line has that test the other way round), and the level
//! a turn reads never feeds the effects of the same turn (`@406` reads `levels` before `@402`
//! writes it).
#[path = "support/walk.rs"]
mod walk;

use law::world_hooks::*;

const ROWS: &str = r#"# source: jar 26.2 BeaconBlockEntity, ConduitBlockEntity, BellBlockEntity, CommandBlock, CommandBlockEntity
BEACON_TIER speed 1
BEACON_TIER haste 1
BEACON_TIER resistance 2
BEACON_TIER jump_boost 2
BEACON_TIER strength 3
BEACON_TIER regeneration 4
BEACON_DOSE 1 haste - 220 0 -
BEACON_DOSE 2 haste speed 260 0 -
BEACON_DOSE 3 strength - 300 0 -
BEACON_DOSE 4 haste haste 340 1 -
BEACON_DOSE 4 haste speed 340 0 speed
BEACON_DOSE 4 regeneration speed 340 0 speed
BEACON_VALID 0 speed - 0
BEACON_VALID 1 speed - 1
BEACON_VALID 3 regeneration - 0
BEACON_VALID 4 regeneration - 0
BEACON_VALID 4 strength - 1
BEACON_VALID 3 speed resistance 0
BEACON_VALID 4 speed resistance 1
BEACON_VALID 4 haste haste 0
BEACON_VALID 4 speed regeneration 1
BEACON_BASE -64 100 1111 4
BEACON_BASE -64 100 1110 3
BEACON_BASE -64 100 1101 2
BEACON_BASE -64 100 0111 0
BEACON_BASE -64 100 0000 0
BEACON_BASE -64 -62 1111 2
BEACON_TURN 0 1 1 1 1
BEACON_TURN 40 1 1 0 0
BEACON_TURN 79 1 1 0 0
BEACON_TURN 80 0 1 0 0
BEACON_TURN 160 1 0 1 0
BEACON_SCAN -65 100 100 1
BEACON_SCAN 100 100 101 0
BEACON_SCAN 120 100 121 0
BEACON_CELLS 100 120 10
BEACON_CELLS 118 120 3
BEACON_CELLS 121 120 0
BEACON_BOX 0 64 0 20 320 -20 44 -20 21 405 21
BEACON_BOX 0 64 0 50 0 -50 14 -50 51 115 51
CONDUIT_FRAME 0 0 0 0
CONDUIT_FRAME 2 0 0 1
CONDUIT_FRAME 2 1 0 1
CONDUIT_FRAME 1 0 2 1
CONDUIT_FRAME 2 2 0 1
CONDUIT_FRAME 0 2 2 1
CONDUIT_FRAME 2 2 2 0
CONDUIT_FRAME 1 1 1 0
CONDUIT_FRAME 3 0 0 0
CONDUIT_FRAME_ALL 42
CONDUIT_SIZE 7 0 0 16
CONDUIT_SIZE 15 0 0 32
CONDUIT_SIZE 16 1 0 32
CONDUIT_SIZE 41 1 0 80
CONDUIT_SIZE 42 1 1 96
CONDUIT_TURN 0 0 0 1 0 0
CONDUIT_TURN 40 1 0 1 0 1
CONDUIT_TURN 80 1 0 1 1 1
CONDUIT_TURN 80 0 0 1 0 0
CONDUIT_TURN 81 1 81 0 0 0
CONDUIT_AMBIENT 100 0 160
CONDUIT_AMBIENT 100 39 199
CONDUIT_TARGET 0 1 1 1 0
CONDUIT_TARGET 1 0 1 1 0
CONDUIT_TARGET 1 1 0 1 0
CONDUIT_TARGET 1 1 1 63.99 1
CONDUIT_TARGET 1 1 1 64 0
BELL_TICK 0 0 0 0 0 0 0 0 0 none
BELL_TICK 1 0 0 0 0 1 1 0 0 none
BELL_TICK 1 4 0 0 1 1 5 1 1 resonate
BELL_TICK 1 4 0 0 0 1 5 0 0 none
BELL_TICK 1 49 0 0 0 0 0 0 0 none
BELL_TICK 1 10 1 40 1 1 11 0 40 action
BELL_TICK 1 10 1 39 0 1 11 1 40 none
BELL_HIT 1 30 1 0
BELL_HIT 0 0 1 0
BELL_EVENT 1 30 1 40 0
BELL_EVENT 0 0 0 12 0
BELL_SEARCH 61 0 1 1
BELL_SEARCH 60 0 1 0
BELL_SEARCH 60 0 0 1
BELL_SEARCH 100 40 1 0
COMMAND_TICK auto 1 1 0 0 1 1 0 1 1
COMMAND_TICK auto 0 1 0 1 0 0 1 1 0
COMMAND_TICK auto 1 0 1 1 1 1 0 1 1
COMMAND_TICK auto 0 0 1 0 1 0 0 1 1
COMMAND_TICK redstone 1 1 0 0 1 1 0 0 1
COMMAND_TICK redstone 0 1 0 1 0 0 1 0 0
COMMAND_TICK redstone 0 1 0 0 0 0 0 0 0
COMMAND_TICK sequence 1 1 0 0 1 0 0 0 1
COMMAND_MARK 0 none 1
COMMAND_MARK 1 none 0
COMMAND_MARK 1 zero 0
COMMAND_MARK 1 some 1
COMMAND_POWER redstone 0 0 1 1
COMMAND_POWER redstone 0 1 0 1
COMMAND_POWER redstone 0 1 1 0
COMMAND_POWER auto 1 0 1 0
COMMAND_POWER sequence 0 0 1 0
COMMAND_CHAIN 0 0 1 0 0 1 1 stops
COMMAND_CHAIN 1 0 1 0 0 1 1 stops
COMMAND_CHAIN 1 1 0 0 0 1 1 continues
COMMAND_CHAIN 1 1 0 1 0 1 1 continues
COMMAND_CHAIN 1 1 1 0 0 1 1 continues
COMMAND_CHAIN 1 1 1 0 0 1 0 breaks
COMMAND_CHAIN 1 1 1 0 0 0 1 continues
COMMAND_CHAIN 1 1 1 0 1 0 1 continues
COMMAND_DELAY 1 65536
"#;

fn power(text: &str) -> Option<BeaconPower> {
    match text {
        "-" => None,
        "speed" => Some(BeaconPower::Speed),
        "haste" => Some(BeaconPower::Haste),
        "resistance" => Some(BeaconPower::Resistance),
        "jump_boost" => Some(BeaconPower::JumpBoost),
        "strength" => Some(BeaconPower::Strength),
        "regeneration" => Some(BeaconPower::Regeneration),
        other => panic!("unknown beacon power {other}"),
    }
}

fn mode(text: &str) -> CommandMode {
    match text {
        "redstone" => CommandMode::Redstone,
        "auto" => CommandMode::Auto,
        "sequence" => CommandMode::Sequence,
        other => panic!("unknown command mode {other}"),
    }
}

fn mark(text: &str) -> Option<bool> {
    match text {
        "none" => None,
        "zero" => Some(false),
        "some" => Some(true),
        other => panic!("unknown neighbour {other}"),
    }
}

fn ring(text: &str) -> BellRing {
    match text {
        "none" => BellRing::Nothing,
        "resonate" => BellRing::Resonate,
        "action" => BellRing::EndAction,
        other => panic!("unknown ring {other}"),
    }
}

fn step(text: &str) -> ChainStep {
    match text {
        "stops" => ChainStep::Stops,
        "continues" => ChainStep::Continues,
        "breaks" => ChainStep::Breaks,
        other => panic!("unknown chain step {other}"),
    }
}

fn on(text: &str) -> bool {
    match text {
        "1" => true,
        "0" => false,
        other => panic!("{other} is not a boolean"),
    }
}

fn num<T: std::str::FromStr>(text: &str) -> T
where
    T::Err: std::fmt::Display,
{
    match text.parse() {
        Ok(value) => value,
        Err(why) => panic!("{text} is not a number: {why}"),
    }
}

#[test]
fn the_four_block_entities_answer_the_jars_rows() {
    let mut rows = 0;
    for row in walk::Table::ragged("world_hooks_witness.rs", ROWS) {
        rows += 1;
        let f = row.fields();
        match f[0] {
            "BEACON_TIER" => assert_eq!(
                beacon_required_levels(power(f[1])),
                num::<i32>(f[2]),
                "{row}: the pyramid level a power needs"
            ),
            "BEACON_DOSE" => {
                let levels = num::<i32>(f[1]);
                let doses = beacon_doses(levels, power(f[2]), power(f[3]));
                let duration = num::<i32>(f[4]);
                let primary = power(f[2]).expect("a dose row names its primary");
                assert_eq!(
                    doses[0].map(|d| (d.power, d.duration, d.amplifier)),
                    Some((primary, duration, num::<i32>(f[5]))),
                    "{row}: the primary dose"
                );
                assert_eq!(
                    doses[1].map(|d| (d.power, d.duration, d.amplifier)),
                    power(f[6]).map(|second| (second, duration, 0)),
                    "{row}: the secondary dose"
                );
                assert_eq!(duration, beacon_duration(levels), "{row}: (9 + levels * 2) * 20");
                assert_eq!(beacon_range(levels), levels as f64 * 10.0 + 10.0, "{row}: levels * 10 + 10");
            }
            "BEACON_VALID" => assert_eq!(
                beacon_validate_effects(power(f[2]), power(f[3]), num::<i32>(f[1])),
                on(f[4]),
                "{row}: what the menu refuses"
            ),
            "BEACON_BASE" => {
                let layers = f[3];
                let levels = beacon_base_levels(num::<i32>(f[1]), num::<i32>(f[2]), |ring| {
                    layers.as_bytes()[(ring - 1) as usize] == b'1'
                });
                assert_eq!(levels, num::<i32>(f[4]), "{row}: the pyramid's level");
            }
            "BEACON_TURN" => {
                let turn = beacon_turn(num::<u64>(f[1]), on(f[2]), num::<i32>(f[3]));
                assert_eq!(
                    (turn.rereads_base, turn.lands_effects),
                    (on(f[4]), on(f[5])),
                    "{row}: the 80-tick turn"
                );
            }
            "BEACON_SCAN" => {
                let scan = beacon_scan_start(num::<i32>(f[1]), num::<i32>(f[2]));
                assert_eq!(
                    (scan.from, scan.restart),
                    (num::<i32>(f[3]), on(f[4])),
                    "{row}: where the beam's cursor starts"
                );
            }
            "BEACON_CELLS" => assert_eq!(
                beacon_scan_cells(num::<i32>(f[1]), num::<i32>(f[2])),
                num::<i32>(f[3]),
                "{row}: the ten cells a tick, cut by the surface"
            ),
            "BEACON_BOX" => {
                let pos = [num::<i32>(f[1]), num::<i32>(f[2]), num::<i32>(f[3])];
                let box_ = block_reach_box(pos, num::<f64>(f[4]), num::<i32>(f[5]));
                let want = [f[6], f[7], f[8], f[9], f[10], f[11]].map(|t| num::<f64>(t));
                let got = [box_.min.x, box_.min.y, box_.min.z, box_.max.x, box_.max.y, box_.max.z];
                assert_eq!(got.map(f64::to_bits), want.map(f64::to_bits), "{row}: the reach's box");
            }
            "CONDUIT_FRAME" => assert_eq!(
                conduit_is_frame([num::<i32>(f[1]), num::<i32>(f[2]), num::<i32>(f[3])]),
                on(f[4]),
                "{row}: a cell of the 5x5x5 shell"
            ),
            "CONDUIT_FRAME_ALL" => {
                let mut frame = 0;
                for x in -2..=2 {
                    for y in -2..=2 {
                        for z in -2..=2 {
                            frame += conduit_is_frame([x, y, z]) as i32;
                        }
                    }
                }
                assert_eq!(frame, num::<i32>(f[1]), "{row}: the frame the jar walks");
                assert_eq!(frame as usize, CONDUIT_MIN_KILL_SIZE, "{row}: and the size it hunts at");
            }
            "CONDUIT_SIZE" => {
                let size = num::<usize>(f[1]);
                assert_eq!(
                    (conduit_active(size), conduit_hunting(size), conduit_effect_range(size)),
                    (on(f[2]), on(f[3]), num::<i32>(f[4])),
                    "{row}: active, hunting, and size / 7 * 16"
                );
            }
            "CONDUIT_TURN" => {
                let turn = conduit_turn(num::<u64>(f[1]), on(f[2]), num::<u64>(f[3]));
                assert_eq!(
                    (turn.rereads_frame, turn.ambient, turn.short_ambient),
                    (on(f[4]), on(f[5]), on(f[6])),
                    "{row}: the conduit's two clocks"
                );
            }
            "CONDUIT_AMBIENT" => assert_eq!(
                conduit_next_ambient(num::<u64>(f[1]), num::<u32>(f[2])),
                num::<u64>(f[3]),
                "{row}: gameTime + 60 + the draw"
            ),
            "CONDUIT_TARGET" => assert_eq!(
                conduit_keeps_target(on(f[1]), on(f[2]), on(f[3]), num::<f64>(f[4])),
                on(f[5]),
                "{row}: the hunted body is kept"
            ),
            "BELL_TICK" => {
                let before = BellState {
                    shaking: on(f[1]),
                    ticks: num::<u32>(f[2]),
                    resonating: on(f[3]),
                    resonation_ticks: num::<u32>(f[4]),
                };
                let (after, rang) = bell_tick(before, on(f[5]));
                assert_eq!(
                    (after.shaking, after.ticks, after.resonating, after.resonation_ticks, rang),
                    (on(f[6]), num::<u32>(f[7]), on(f[8]), num::<u32>(f[9]), ring(f[10])),
                    "{row}: one bell tick"
                );
            }
            "BELL_HIT" => {
                let before = BellState { shaking: on(f[1]), ticks: num::<u32>(f[2]), ..BellState::default() };
                let after = bell_hit(before);
                assert_eq!((after.shaking, after.ticks), (on(f[3]), num::<u32>(f[4])), "{row}: a hit");
            }
            "BELL_EVENT" => {
                let before = BellState {
                    shaking: on(f[1]),
                    ticks: num::<u32>(f[2]),
                    resonating: on(f[3]),
                    resonation_ticks: num::<u32>(f[4]),
                };
                let after = bell_ring_event(before);
                assert_eq!(
                    (after.shaking, after.ticks, after.resonating, after.resonation_ticks),
                    (true, 0, before.resonating, num::<u32>(f[5])),
                    "{row}: the block event rewinds the resonation and the ring"
                );
            }
            "BELL_SEARCH" => assert_eq!(
                bell_search_due(num::<u64>(f[1]), num::<u64>(f[2]), on(f[3])),
                on(f[4]),
                "{row}: the nearby list's sixty ticks"
            ),
            "COMMAND_TICK" => {
                let tick = command_block_tick(mode(f[1]), on(f[2]), on(f[3]), on(f[4]), on(f[5]), on(f[6]));
                assert_eq!(
                    (tick.executes, tick.zero_success, tick.reschedules, tick.condition_met),
                    (on(f[7]), on(f[8]), on(f[9]), on(f[10])),
                    "{row}: one scheduled tick"
                );
            }
            "COMMAND_MARK" => assert_eq!(
                command_mark_condition(on(f[1]), mark(f[2])),
                on(f[3]),
                "{row}: the condition a turn leaves"
            ),
            "COMMAND_POWER" => assert_eq!(
                command_set_powered(mode(f[1]), on(f[2]), on(f[3]), on(f[4])),
                on(f[5]),
                "{row}: the delay-1 booking"
            ),
            "COMMAND_CHAIN" => {
                let cell = ChainCell {
                    chain: on(f[1]),
                    sequence: on(f[2]),
                    powered: on(f[3]),
                    automatic: on(f[4]),
                    conditional: on(f[5]),
                    condition_met: on(f[6]),
                    performed: on(f[7]),
                };
                assert_eq!(command_chain_step(cell), step(f[8]), "{row}: one cell of the chain");
            }
            "COMMAND_DELAY" => assert_eq!(
                (COMMAND_BLOCK_DELAY, COMMAND_SEQUENCE_LENGTH),
                (num::<i32>(f[1]), num::<i32>(f[2])),
                "{row}: the delay, and the rule's default"
            ),
            other => panic!("{row}: unexpected block-entity row kind {other}"),
        }
    }
    assert_eq!(rows, 108, "every row of the four block entities ran");
}
