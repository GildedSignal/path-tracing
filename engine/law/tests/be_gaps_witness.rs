//! The three block entities the meter still calls absent — the beacon's beam, the conduit's frame,
//! the command block's run — read as rows, and each one walked as a whole.
//!
//! The rows live in this file, not in `tests/data/`: `scripts/witnesses.floor` may not rise, so a
//! lane may add rows to a counted table only by deleting one, and a new family is a new table until
//! the integrator moves the floor (the same reason `world_hooks_witness.rs` holds its own rows).
//!
//! Format, space-separated, the walker's own (`tests/support/walk.rs`); `0`/`1` are booleans, `-`
//! is an empty beam list or no entity reference, colours are the jar's ARGB as eight hex digits, and
//! a beam section is `<colour>:<height>`:
//!
//! ```text
//! ARG_AVERAGE    <colour> <colour> <average>                                       ARGB.average
//! BEAM_CELL      <sections> <cell> <sections after> <scan continues>               tick@147-357
//! BEACON_COMMIT  <lastCheckY> <top> <levels before> <levels after> <client> <commits> <activates> <deactivates>
//! BEACON_RISE    <gameTime> <beam committed> <levels before> <levels after> <scan finished> <lands effects> <activates>
//! BEACON_CREST   <x y z> <min x y z> <max x y z>                                   tick@530-566
//! CONDUIT_SHAPE  <inner flooded> <frame blocks> <size> <active> <hunting>          updateShape
//! CONDUIT_POWER  <range> <distance squared> <in water or rain> <powers>            applyEffects@135-155
//! CONDUIT_STRIKE <before: -|id> <after: -|id> <damage> <announces>                 updateAndAttackTarget
//! CONDUIT_HUNT   <enemy> <in water or rain> <huntable>                             selectNewTarget
//! COMMAND_RUN    <lastOutput> <success> <lastExecution> <gameTime> <track> <enabled> <text> <reported>
//!                <ran> <success after> <lastExecution after> <lastOutput after>    BaseCommandBlock.performCommand
//! COMMAND_AUTO   <was automatic> <automatic> <powered> <mode> <schedules>          setAutomatic@10-46
//! COMMAND_SWITCH <mode> <powered> <automatic> <schedules>                          onModeSwitch@5-33
//! COMMAND_WALK   <rule> <steps> <warned>                                           executeChain@184-224
//! ```
//!
//! Every number is the jar's, read from `server-26.2` with `javap -p -c -constants`:
//! `BeaconBlockEntity` (`tick@18-637`), `BeaconBeamOwner$Section` (`<init>@0-14`,
//! `increaseHeight@0-10`), `ARGB.average@0-47`, `ConduitBlockEntity` (`serverTick@0-210`,
//! `updateShape@8-295`, `applyEffects@7-183`, `updateAndAttackTarget@0-97`,
//! `updateDestroyTarget@0-54`, `selectNewTarget@0-42` with `lambda$selectNewTarget$0@0-19`),
//! `CommandBlock` (`tick@0-181`, `executeChain@0-225`, `setPoweredAndUpdate@0-55`) and
//! `BaseCommandBlock.performCommand@0-233`.
//!
//! Two rows state where a reading beats the dossier: the beacon's scan restarts on the beacon's own
//! cell (`tick@27-45` loads `pos`, not `pos.below()`), and the effects read the level the same
//! turn's re-read wrote (`@405` loads what `@402` stored), so a pyramid that rises on a turn lands
//! its effects on that turn — `BEACON_RISE` is that composition.
#[path = "support/walk.rs"]
mod walk;

use law::world_hooks::*;

const ROWS: &str = r#"# source: jar 26.2 BeaconBlockEntity tick 18-637, ConduitBlockEntity 0-295, CommandBlock executeChain 0-225
ARG_AVERAGE ffffffff 00000000 7f7f7f7f
ARG_AVERAGE ffffffff 00ff00ff 7fff7fff
ARG_AVERAGE 00000000 00000000 00000000
ARG_AVERAGE 80000000 ff000000 bf000000
BEAM_CELL - beam=ffffffff ffffffff:1 1
BEAM_CELL ffffffff:1 beam=ffffffff ffffffff:1,ffffffff:1 1
BEAM_CELL ffffffff:2,ffffffff:1 beam=ffffffff ffffffff:2,ffffffff:2 1
BEAM_CELL ffffffff:2,ffffffff:1 beam=00ff00ff ffffffff:2,ffffffff:1,7fff7fff:1 1
BEAM_CELL ffffffff:2 clear ffffffff:3 1
BEAM_CELL ffffffff:1 clear ffffffff:2 1
BEAM_CELL - clear - 0
BEAM_CELL ffffffff:2,ffffffff:1 blocked - 0
BEAM_CELL - blocked - 0
BEACON_COMMIT 120 120 0 4 0 1 1 0
BEACON_COMMIT 120 120 4 0 0 1 0 1
BEACON_COMMIT 120 120 2 3 0 1 0 0
BEACON_COMMIT 119 120 0 4 0 0 0 0
BEACON_COMMIT 120 120 0 4 1 1 0 0
BEACON_COMMIT 120 120 4 0 1 1 0 0
BEACON_RISE 80 1 0 4 1 1 1
BEACON_RISE 80 1 3 3 1 1 0
BEACON_RISE 81 1 0 4 1 0 1
BEACON_RISE 160 0 4 4 1 0 0
BEACON_CREST 0 64 0 -10 55 -10 10 69 10
BEACON_CREST 10 -60 -10 0 -69 -20 20 -55 0
CONDUIT_SHAPE 1 42 42 1 1
CONDUIT_SHAPE 1 16 16 1 0
CONDUIT_SHAPE 1 15 15 0 0
CONDUIT_SHAPE 0 42 0 0 0
CONDUIT_SHAPE 0 0 0 0 0
CONDUIT_POWER 16 0 1 1
CONDUIT_POWER 32 1023 1 1
CONDUIT_POWER 32 1024 1 0
CONDUIT_POWER 32 1 0 0
CONDUIT_POWER 96 9215 1 1
CONDUIT_POWER 96 9216 1 0
CONDUIT_STRIKE 7 7 4 0
CONDUIT_STRIKE - 7 4 1
CONDUIT_STRIKE 7 - 0 1
CONDUIT_STRIKE - - 0 0
CONDUIT_HUNT 1 1 1
CONDUIT_HUNT 1 0 0
CONDUIT_HUNT 0 1 0
COMMAND_RUN - 0 -1 100 1 1 plain 5 1 5 100 -
COMMAND_RUN - 5 100 100 1 1 plain 7 0 5 100 -
COMMAND_RUN - 5 100 101 1 1 plain 7 1 7 101 -
COMMAND_RUN - 0 -1 100 1 0 plain 5 1 0 100 -
COMMAND_RUN - 0 -1 100 1 1 empty 5 1 0 100 -
COMMAND_RUN - 0 -1 100 1 1 searge 5 1 1 -1 #itzlipofutzli
COMMAND_RUN - 5 -1 100 0 1 plain 7 1 7 -1 -
COMMAND_RUN #itzlipofutzli 4 -1 100 0 0 empty 9 1 0 -1 #itzlipofutzli
COMMAND_AUTO 0 1 0 redstone 1
COMMAND_AUTO 1 1 0 redstone 0
COMMAND_AUTO 0 1 1 redstone 0
COMMAND_AUTO 0 0 0 redstone 0
COMMAND_AUTO 0 1 0 auto 1
COMMAND_AUTO 0 1 0 sequence 0
COMMAND_SWITCH auto 1 0 1
COMMAND_SWITCH auto 0 1 1
COMMAND_SWITCH auto 0 0 0
COMMAND_SWITCH redstone 1 1 0
COMMAND_SWITCH sequence 1 1 0
COMMAND_WALK 65536 3 0
COMMAND_WALK 65536 65536 1
COMMAND_WALK 3 2 0
COMMAND_WALK 1 1 1
COMMAND_WALK 2 1 0
COMMAND_WALK 2 2 1
COMMAND_WALK 0 0 1
"#;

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

fn hex(text: &str) -> u32 {
    match u32::from_str_radix(text, 16) {
        Ok(value) => value,
        Err(why) => panic!("{text} is not an ARGB colour: {why}"),
    }
}

fn sections(text: &str) -> Vec<BeamSection> {
    if text == "-" {
        return Vec::new();
    }
    text.split(',')
        .map(|section| {
            let (color, height) = section.split_once(':').unwrap_or_else(|| panic!("{section} is not <colour>:<height>"));
            BeamSection { color: hex(color), height: num::<i32>(height) }
        })
        .collect()
}

fn shown(sections: &[BeamSection]) -> String {
    if sections.is_empty() {
        return "-".to_owned();
    }
    sections
        .iter()
        .map(|section| format!("{:08x}:{}", section.color, section.height))
        .collect::<Vec<_>>()
        .join(",")
}

fn cell(text: &str) -> BeamCell {
    match text.split_once('=') {
        Some(("beam", color)) => BeamCell::Beam(hex(color)),
        _ => match text {
            "clear" => BeamCell::Clear,
            "blocked" => BeamCell::Blocked,
            other => panic!("{other} is not a beam cell"),
        },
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

fn text_word(text: &str) -> CommandText {
    match text {
        "empty" => CommandText::Empty,
        "searge" => CommandText::Searge,
        "plain" => CommandText::Plain,
        other => panic!("unknown command text {other}"),
    }
}

fn reference(text: &str) -> Option<u32> {
    if text == "-" {
        None
    } else {
        Some(num::<u32>(text))
    }
}

/// The command's output as `performCommand` leaves it: nothing, or the one the jar answers itself.
fn output(text: &str) -> Option<&'static str> {
    match text {
        "-" => None,
        COMMAND_SEARGE_OUTPUT => Some(COMMAND_SEARGE_OUTPUT),
        other => panic!("{other} is not a command output"),
    }
}

#[test]
fn the_three_gaps_answer_the_jars_rows() {
    let mut rows = 0;
    for row in walk::Table::ragged("be_gaps_witness.rs", ROWS) {
        rows += 1;
        let f = row.fields();
        match f[0] {
            "ARG_AVERAGE" => assert_eq!(
                argb_average(hex(f[1]), hex(f[2])),
                hex(f[3]),
                "{row}: each channel halved on its own"
            ),
            "BEAM_CELL" => {
                let mut list = sections(f[1]);
                let continued = beacon_beam_cell(&mut list, cell(f[2]));
                assert_eq!(shown(&list), f[3], "{row}: the sections the scan holds");
                assert_eq!(continued, on(f[4]), "{row}: whether the scan reads on");
            }
            "BEACON_COMMIT" => {
                let commit = beacon_commit(num::<i32>(f[1]), num::<i32>(f[2]), num::<i32>(f[3]), num::<i32>(f[4]), on(f[5]));
                assert_eq!(
                    (commit.commits, commit.activates, commit.deactivates),
                    (on(f[6]), on(f[7]), on(f[8])),
                    "{row}: the commit and the level's edge"
                );
            }
            "BEACON_RISE" => {
                let turn = num::<u64>(f[1]);
                let levels_after = num::<i32>(f[4]);
                let lands = beacon_turn(turn, on(f[2]), levels_after).lands_effects;
                // The scan reached the surface this tick, or it did not: the commit's own edge, on
                // the server, and the sound is not gated by the eighty-tick turn.
                let finished = if on(f[5]) { 0 } else { -1 };
                let commit = beacon_commit(finished, 0, num::<i32>(f[3]), levels_after, false);
                assert_eq!((lands, commit.activates), (on(f[6]), on(f[7])), "{row}: one turn of a rising pyramid");
            }
            "BEACON_CREST" => {
                let pos = [num::<i32>(f[1]), num::<i32>(f[2]), num::<i32>(f[3])];
                let box_ = beacon_construct_box(pos);
                let want = [f[4], f[5], f[6], f[7], f[8], f[9]].map(|t| num::<f64>(t));
                let got = [box_.min.x, box_.min.y, box_.min.z, box_.max.x, box_.max.y, box_.max.z];
                assert_eq!(got, want, "{row}: the box CONSTRUCT_BEACON is triggered in");
            }
            "CONDUIT_SHAPE" => {
                let size = conduit_frame_size(on(f[1]), num::<usize>(f[2]));
                assert_eq!(size, num::<usize>(f[3]), "{row}: the frame's count");
                assert_eq!(
                    (conduit_active(size), conduit_hunting(size)),
                    (on(f[4]), on(f[5])),
                    "{row}: what that count makes of the conduit"
                );
            }
            "CONDUIT_POWER" => assert_eq!(
                conduit_powers_player(num::<i32>(f[1]), num::<f64>(f[2]), on(f[3])),
                on(f[4]),
                "{row}: the reach and the wet test"
            ),
            "CONDUIT_STRIKE" => {
                let strike = conduit_strike(reference(f[1]), reference(f[2]));
                assert_eq!(
                    (strike.damage, strike.announces),
                    (num::<f32>(f[3]), on(f[4])),
                    "{row}: the blow and the client update"
                );
            }
            "CONDUIT_HUNT" => assert_eq!(
                conduit_huntable(on(f[1]), on(f[2])),
                on(f[3]),
                "{row}: whom a hunting conduit may take"
            ),
            "COMMAND_RUN" => {
                let book = CommandBook {
                    success: num::<i32>(f[2]),
                    last_execution: num::<i64>(f[3]),
                    last_output: output(f[1]),
                };
                let ran = command_run(book, num::<i64>(f[4]), on(f[5]), on(f[6]), text_word(f[7]), num::<i32>(f[8]));
                let want = if on(f[9]) {
                    Some(CommandBook { success: num::<i32>(f[10]), last_execution: num::<i64>(f[11]), last_output: output(f[12]) })
                } else {
                    None
                };
                assert_eq!(ran, want, "{row}: one performCommand");
            }
            "COMMAND_AUTO" => assert_eq!(
                command_auto_schedules(on(f[1]), on(f[2]), on(f[3]), mode(f[4])),
                on(f[5]),
                "{row}: the tick setAutomatic banks"
            ),
            "COMMAND_SWITCH" => assert_eq!(
                command_mode_switch_schedules(mode(f[1]), on(f[2]), on(f[3])),
                on(f[4]),
                "{row}: the tick a mode switch banks"
            ),
            "COMMAND_WALK" => {
                let walk = command_chain_walk(num::<i32>(f[1]), num::<i32>(f[2]));
                assert_eq!((walk.steps, walk.warned), (num::<i32>(f[2]), on(f[3])), "{row}: the chain's budget");
            }
            other => panic!("{row}: unexpected block-entity row kind {other}"),
        }
    }
    assert_eq!(rows, 69, "every row of the three gaps ran");
}

/// The beacon's scan as the jar reads a column: the first two beams are two sections, glass and
/// bedrock grow the last one, and one solid cell throws the whole list away and parks the cursor on
/// the surface — which is how a beacon whose beam is blocked goes dark without its pyramid moving.
#[test]
fn a_blocked_beam_column_empties_the_scan() {
    let column = [BeamCell::Beam(0xffffffff), BeamCell::Beam(0xffffffff), BeamCell::Clear, BeamCell::Clear];
    let mut sections = Vec::new();
    for (cell, want_height) in column.iter().zip([1, 1, 2, 3]) {
        assert!(beacon_beam_cell(&mut sections, *cell), "a beam column never stops the scan");
        assert_eq!(sections.last().map(|s| s.height), Some(want_height), "the last section's height");
    }
    assert_eq!(sections.len(), 2, "the first two beams are two sections, not one grown twice");

    let mut blocked = sections.clone();
    assert!(!beacon_beam_cell(&mut blocked, BeamCell::Blocked), "a solid cell stops the scan");
    assert!(blocked.is_empty(), "and throws the list away, so the commit keeps no beam");

    // Levels do not change across the commit — the pyramid is still whole — but the effects need a
    // committed list, so the beacon's power stops while the level stays.
    let levels = 4;
    assert!(beacon_turn(80, true, levels).lands_effects);
    assert!(!beacon_turn(80, !blocked.is_empty(), levels).lands_effects);

    // A clear cell before any beam is the same stop: nothing to grow.
    let mut dry = Vec::new();
    assert!(!beacon_beam_cell(&mut dry, BeamCell::Clear));
    assert!(dry.is_empty());
}

/// One conduit refresh, from the water gate to the blow: the interior decides the frame, the count
/// decides the reach, the reach and the wet test decide who is powered, and only a full frame hurts.
#[test]
fn a_full_conduit_frame_powers_and_hunts() {
    // The same 42 frame blocks, dry inside: no frame at all.
    let dry = conduit_frame_size(false, 42);
    assert_eq!(dry, 0, "one dry cell inside the shell and the frame is nothing");
    assert!(!conduit_active(dry));
    assert!(!conduit_powers_player(conduit_effect_range(dry), 0.0, true));

    let flooded = conduit_frame_size(true, 42);
    assert_eq!(flooded, CONDUIT_MIN_KILL_SIZE);
    let reach = conduit_effect_range(flooded);
    assert_eq!(reach, 96, "42 / 7 * 16");
    assert!(conduit_hunting(flooded));
    assert!(conduit_powers_player(reach, 9215.0, true), "inside the reach, in the rain");
    assert!(!conduit_powers_player(reach, 9216.0, true), "the reach's own corner is out");
    assert!(!conduit_powers_player(reach, 0.0, false), "a dry player is never powered");

    // The hunt: a target is taken from the enemies in the water, hurt once, and announced once.
    assert!(conduit_huntable(true, true));
    assert!(!conduit_huntable(true, false));
    let taken = conduit_strike(None, Some(9));
    assert_eq!((taken.damage, taken.announces), (CONDUIT_ATTACK_DAMAGE, true));
    let again = conduit_strike(Some(9), Some(9));
    assert_eq!((again.damage, again.announces), (CONDUIT_ATTACK_DAMAGE, false), "the same body is not re-announced");
    // The frame loses a block: hunting stops, the reference is dropped and the clients are told.
    let reparsed = conduit_frame_size(true, 41);
    assert!(!conduit_hunting(reparsed));
    let dropped = conduit_strike(Some(9), None);
    assert_eq!((dropped.damage, dropped.announces), (0.0, true));
    assert!(!conduit_keeps_target(false, true, true, 0.0), "kept only where the frame still hunts");
}

/// A repeating command block's life: switching it to automatic banks the first tick, the tick runs
/// the command and re-books itself, and the same game time never runs the same cell twice.
#[test]
fn a_command_block_runs_once_a_tick() {
    // A block placed unpowered and automatic: `setAutomatic` banks a delay-1 tick.
    assert!(command_auto_schedules(false, true, false, CommandMode::Auto));
    assert!(!command_auto_schedules(false, true, false, CommandMode::Sequence), "a chain block is only walked");
    // The booked tick: the condition stands, the command runs, and AUTO re-books the next one.
    let tick = command_block_tick(CommandMode::Auto, true, false, true, false, true);
    assert!(tick.executes && tick.reschedules && !tick.zero_success, "an automatic block keeps running");

    let mut book = CommandBook { success: 0, last_execution: -1, last_output: None };
    book = command_run(book, 100, true, true, CommandText::Plain, 3).expect("the first run is not guarded");
    assert_eq!((book.success, book.last_execution), (3, 100));
    assert_eq!(book.success, 3, "the analog signal is the count");
    // The comparator asks again in the same tick: the guard refuses, and the chain stops there.
    assert_eq!(command_run(book, 100, true, true, CommandText::Plain, 7), None);
    // The next tick runs again.
    book = command_run(book, 101, true, true, CommandText::Plain, 7).expect("the next game time runs");
    assert_eq!((book.success, book.last_execution), (7, 101));

    // `Searge` answers before the stamp is written, so it runs again in the same game time.
    let searge = CommandBook { success: 0, last_execution: -1, last_output: Some("kept") };
    let first = command_run(searge, 200, true, true, CommandText::Searge, 0).expect("Searge runs");
    assert_eq!(first.success, 1);
    assert_eq!(first.last_execution, -1, "no stamp, so the guard cannot trip");
    assert_eq!(first.last_output, Some("#itzlipofutzli"), "the output the jar answers itself");
    assert!(command_run(first, 200, true, true, CommandText::Searge, 0).is_some());

    // An untracked block stamps `-1` and so never guards itself either.
    let untracked = command_run(searge, 300, false, true, CommandText::Plain, 2).expect("untracked runs");
    assert_eq!(untracked.last_execution, -1);
    assert!(command_run(untracked, 300, false, true, CommandText::Plain, 2).is_some());

    // A redstone block runs on the edge that scheduled it and books nothing of its own.
    assert!(command_set_powered(CommandMode::Redstone, false, false, true));
    let edge = command_block_tick(CommandMode::Redstone, true, true, false, false, true);
    assert!(edge.executes && !edge.reschedules, "the edge runs once and stops");
    // Switched to AUTO while powered, it banks a tick straight away.
    assert!(command_mode_switch_schedules(CommandMode::Auto, true, false));
}

/// The chain's budget is `while (n-- > 0)`: the counter is tested before it drops, so the warning
/// fires on a chain that filled its budget and on one that ended exactly on its last cell — and a
/// rule of one warns on the first cell it reads.
#[test]
fn the_chain_budget_warns_on_its_own_last_cell() {
    assert!(!command_chain_walk(COMMAND_SEQUENCE_LENGTH, 1).warned);
    assert!(command_chain_walk(COMMAND_SEQUENCE_LENGTH, COMMAND_SEQUENCE_LENGTH).warned);
    assert!(!command_chain_walk(COMMAND_SEQUENCE_LENGTH, COMMAND_SEQUENCE_LENGTH - 1).warned);
    assert!(command_chain_walk(1, 1).warned, "the last allowed cell warns as it ends the walk");
    assert!(command_chain_walk(0, 0).warned, "a rule of zero warns before the first cell");

    // A walk that ends because the next cell is not a chain block, with budget to spare.
    let cell = ChainCell { chain: false, sequence: true, powered: true, automatic: false, conditional: false, condition_met: true, performed: true };
    assert_eq!(command_chain_step(cell), ChainStep::Stops);
    assert!(!command_chain_walk(COMMAND_SEQUENCE_LENGTH, 2).warned);
}
