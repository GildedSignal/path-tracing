use crate::basis::scale::{chain, Step};

/// A block at a position. The adapter changes the identity on replacement,
/// including replacement by the same block state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MiningTarget {
    pub position: [i32; 3],
    pub identity: u64,
}

/// A single `Tool.Rule` entry evaluated against a target block (`matches` comes
/// from the block's tag/id membership in the block table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolRule {
    pub matches: bool,
    pub speed: Option<f32>,
    pub correct_for_drops: Option<bool>,
}

/// Evaluates `Tool.getMiningSpeed` (`@0-71`) and `Tool.isCorrectForDrops` (`@0-68`)
/// as two independent first-match scans over `rules`.
pub fn evaluate_tool_rules(rules: &[ToolRule], default_mining_speed: f32) -> (f32, bool) {
    let speed = rules
        .iter()
        .find(|rule| rule.matches && rule.speed.is_some())
        .and_then(|rule| rule.speed)
        .unwrap_or(default_mining_speed);
    let correct_for_drops = rules
        .iter()
        .find(|rule| rule.matches && rule.correct_for_drops.is_some())
        .and_then(|rule| rule.correct_for_drops)
        .unwrap_or(false);
    (speed, correct_for_drops)
}

/// `Player.hasCorrectToolForDrops` (`@0-26`): blocks that do not require a
/// correct tool always drop; otherwise the selected tool's rule scan decides.
pub fn has_correct_tool_for_drops(
    requires_correct_tool_for_drops: bool,
    tool_correct_for_drops: bool,
) -> bool {
    !requires_correct_tool_for_drops || tool_correct_for_drops
}

/// `MobEffectInstance` constructor amplifier clamp (`Mth.clamp(amp, 0, 255)`).
pub fn mob_effect_amplifier(raw_amplifier: i32) -> i32 {
    raw_amplifier.clamp(0, 255)
}

/// `MobEffectUtil.getDigSpeedAmplification` (`@0-51`): max amplifier over present
/// `HASTE` and `CONDUIT_POWER` effects, or `None` when neither is active.
pub fn dig_speed_amplification(haste_amp: Option<i32>, conduit_amp: Option<i32>) -> Option<i32> {
    match (haste_amp, conduit_amp) {
        (None, None) => None,
        (Some(h), None) => Some(mob_effect_amplifier(h).max(0)),
        (None, Some(c)) => Some(mob_effect_amplifier(c).max(0)),
        (Some(h), Some(c)) => Some(mob_effect_amplifier(h).max(mob_effect_amplifier(c)).max(0)),
    }
}

/// Inputs to `Player.getDestroySpeed` (`@0-175`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiningModifiers {
    pub tool_base_speed: f32,
    pub mining_efficiency: f64,
    pub haste_or_conduit_amp: Option<i32>,
    pub fatigue_amp: Option<i32>,
    pub block_break_speed: f64,
    pub eye_in_water: bool,
    pub submerged_mining_speed: f64,
    pub on_ground: bool,
}

impl Default for MiningModifiers {
    fn default() -> Self {
        Self {
            tool_base_speed: 1.0,
            mining_efficiency: 0.0,
            haste_or_conduit_amp: None,
            fatigue_amp: None,
            block_break_speed: 1.0,
            eye_in_water: false,
            submerged_mining_speed: 0.2,
            on_ground: true,
        }
    }
}

/// `Player.getDestroySpeed` (`@0-175`) in Mojang's exact `f32` operation order: one chain of
/// gated factors, the efficiency gate reading the value the chain has reached.
pub fn player_destroy_speed(modifiers: MiningModifiers) -> f32 {
    let haste = modifiers.haste_or_conduit_amp.map_or(1.0f32, |amp| 1.0f32 + ((amp + 1) as f32) * 0.2f32);
    let fatigue = match modifiers.fatigue_amp {
        None => 1.0f32,
        Some(0) => 0.3f32,
        Some(1) => 0.09f32,
        Some(2) => 0.0027f32,
        Some(_) => 8.1e-4f32,
    };
    let submerged = if modifiers.eye_in_water { modifiers.submerged_mining_speed as f32 } else { 1.0 };
    let grounded = if modifiers.on_ground { 1.0 } else { 5.0 };
    chain(modifiers.tool_base_speed, &[
        Step::AddIfAbove { threshold: 1.0, amount: modifiers.mining_efficiency as f32 },
        Step::Mul(haste),
        Step::Mul(fatigue),
        Step::Mul(modifiers.block_break_speed as f32),
        Step::Mul(submerged),
        Step::Div(grounded),
    ])
}

impl MiningModifiers {
    pub fn destroy_speed(self) -> f32 {
        player_destroy_speed(self)
    }

    pub fn into_sample(self, target: MiningTarget, hardness: f32, correct_tool: bool) -> MiningSample {
        MiningSample {
            target,
            destroy_speed: self.destroy_speed(),
            hardness,
            correct_tool,
        }
    }
}

/// The current non-air block and evaluated inputs to vanilla's default block
/// destroy-progress law.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiningSample {
    pub target: MiningTarget,
    pub destroy_speed: f32,
    pub hardness: f32,
    pub correct_tool: bool,
}

impl MiningSample {
    pub fn progress(self) -> f32 {
        if self.hardness == -1.0 {
            return 0.0;
        }
        let divisor = if self.correct_tool { 30.0 } else { 100.0 };
        self.destroy_speed / self.hardness / divisor
    }

    /// First tick count `n >= 1` where `self.progress() * (n as f32) >= 1.0`
    /// (the same expression as `MiningWork::progress`).
    pub fn break_ticks(self) -> Option<u64> {
        let p = self.progress();
        first_tick(|n| p * n, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MiningWork {
    pub target: MiningTarget,
    pub start_tick: i32,
}

fn progress_at(per_tick: f32, start: i32, now: i32) -> f32 {
    per_tick * now.wrapping_sub(start).wrapping_add(1) as f32
}

/// The first `n >= 1` whose value `next(n)` reaches `at`: the closed form bisected, never summed.
/// `p * n` and `n` additions of `p` are different `f32` functions — they disagree on 95.8 % of
/// 5,160 sampled progress values, and `obsidian-hand-ground` breaks one tick later once summed.
pub fn first_tick(next: impl Fn(f32) -> f32, at: f32) -> Option<u64> {
    if !(next(1.0) > next(0.0)) || !(next(u64::MAX as f32) >= at) { return None; }
    let (mut lo, mut hi) = (1u64, u64::MAX);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if next(mid as f32) >= at { hi = mid } else { lo = mid + 1 }
    }
    Some(lo)
}

#[cfg(test)]
impl MiningWork {
    fn progress(self, game_ticks: i32, sample: MiningSample) -> f32 {
        progress_at(sample.progress(), self.start_tick, game_ticks)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameModeKind {
    Survival,
    Creative,
    Adventure,
    Spectator,
}

impl GameModeKind {
    pub const fn is_block_placing_restricted(self) -> bool {
        matches!(self, Self::Adventure | Self::Spectator)
    }
}

/// `Player.blockActionRestricted(Level, BlockPos, GameType)` (`player-full.txt:181-216`).
pub fn block_action_restricted(
    mode: GameModeKind,
    may_build: bool,
    main_hand_empty: bool,
    can_break_in_adventure: bool,
) -> bool {
    if !mode.is_block_placing_restricted() {
        return false;
    }
    if mode == GameModeKind::Spectator {
        return true;
    }
    if may_build {
        return false;
    }
    main_hand_empty || !can_break_in_adventure
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakPacketAction {
    Start,
    Stop,
    Abort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BreakPacketClock {
    pub game_ticks: i32,
    pub is_destroying_block: bool,
    pub destroy_pos: [i32; 3],
    pub destroy_progress_start: i32,
    pub has_delayed_destroy: bool,
    pub delayed_destroy_pos: [i32; 3],
    pub delayed_tick_start: i32,
    pub last_sent_state: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakGateInput {
    pub action: BreakPacketAction,
    pub pos: [i32; 3],
    pub eye_pos: [f64; 3],
    pub block_interaction_range: f64,
    pub max_y: i32,
    pub under_spawn_protection: bool,
    pub may_interact: bool,
    pub instabuild: bool,
    pub action_restricted: bool,
    pub target_is_air: bool,
    /// `BlockBehaviour.getDestroyProgress` when `target_is_air == false`.
    pub destroy_progress: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakPacketOutcome {
    RefusedTooFar,
    RefusedTooHighSendBlockUpdate([i32; 3]),
    RefusedSpawnProtection([i32; 3]),
    RefusedMayNotInteractSendBlockUpdate([i32; 3]),
    RefusedActionRestrictedSendBlockUpdate([i32; 3]),
    CreativeDestroyAndAck([i32; 3]),
    SurvivalStartArmed {
        pos: [i32; 3],
        stage: i32,
        reset_old_pos: Option<[i32; 3]>,
    },
    SurvivalStartInstaDestroy([i32; 3]),
    StopNoopOtherPos,
    StopNoopDelayedPending {
        world_read: bool,
    },
    StopDestroyed([i32; 3]),
    StopHandedOffToDelayed([i32; 3]),
    Aborted {
        pos: [i32; 3],
        mismatched_destroy_pos: Option<[i32; 3]>,
    },
}

/// `ServerPlayerGameMode.handleBlockBreakAction` (`spgm-full.txt` @0-740):
/// reach -> `pos[1] > max_y` -> START/STOP/ABORT dispatch.
pub fn handle_block_break_action(
    clock: &mut BreakPacketClock,
    input: BreakGateInput,
) -> BreakPacketOutcome {
    let [x, y, z] = input.eye_pos;
    if !crate::interact::is_within_block_interaction_range(
        crate::Vec3::new(x, y, z), input.block_interaction_range, input.pos,
        crate::interact::SERVER_INTERACTION_RANGE_TOLERANCE,
    ) {
        return BreakPacketOutcome::RefusedTooFar;
    }
    if input.pos[1] > input.max_y {
        return BreakPacketOutcome::RefusedTooHighSendBlockUpdate(input.pos);
    }
    match input.action {
        BreakPacketAction::Start => {
            if input.under_spawn_protection {
                return BreakPacketOutcome::RefusedSpawnProtection(input.pos);
            }
            if !input.may_interact {
                return BreakPacketOutcome::RefusedMayNotInteractSendBlockUpdate(input.pos);
            }
            if input.instabuild {
                return BreakPacketOutcome::CreativeDestroyAndAck(input.pos);
            }
            if input.action_restricted {
                return BreakPacketOutcome::RefusedActionRestrictedSendBlockUpdate(input.pos);
            }
            let f = if input.target_is_air {
                1.0f32
            } else {
                input.destroy_progress
            };
            if !input.target_is_air && f >= 1.0f32 {
                return BreakPacketOutcome::SurvivalStartInstaDestroy(input.pos);
            }
            let reset_old_pos = if clock.is_destroying_block {
                Some(clock.destroy_pos)
            } else {
                None
            };
            clock.destroy_progress_start = clock.game_ticks;
            clock.is_destroying_block = true;
            clock.destroy_pos = input.pos;
            let stage = (f * 10.0f32) as i32;
            clock.last_sent_state = stage;
            BreakPacketOutcome::SurvivalStartArmed {
                pos: input.pos,
                stage,
                reset_old_pos,
            }
        }
        BreakPacketAction::Stop => {
            if input.pos != clock.destroy_pos {
                return BreakPacketOutcome::StopNoopOtherPos;
            }
            if clock.has_delayed_destroy {
                return BreakPacketOutcome::StopNoopDelayedPending { world_read: true };
            }
            let f = if input.target_is_air {
                0.0f32
            } else {
                progress_at(input.destroy_progress, clock.destroy_progress_start, clock.game_ticks)
            };
            if !input.target_is_air && f >= 0.7f32 {
                clock.is_destroying_block = false;
                BreakPacketOutcome::StopDestroyed(input.pos)
            } else {
                clock.is_destroying_block = false;
                clock.has_delayed_destroy = true;
                clock.delayed_destroy_pos = input.pos;
                clock.delayed_tick_start = clock.destroy_progress_start;
                BreakPacketOutcome::StopHandedOffToDelayed(input.pos)
            }
        }
        BreakPacketAction::Abort => {
            clock.is_destroying_block = false;
            let mismatched = (clock.destroy_pos != input.pos).then_some(clock.destroy_pos);
            BreakPacketOutcome::Aborted {
                pos: input.pos,
                mismatched_destroy_pos: mismatched,
            }
        }
    }
}

/// `Block.playerDestroy` exhaustion literal (`0.005f`).
pub const BLOCK_DESTROY_EXHAUSTION: f32 = 0.005f32;
/// `FoodData.addExhaustion` cap (`40.0f`).
pub const FOOD_EXHAUSTION_CAP: f32 = 40.0f32;

/// `FoodData.addExhaustion(float)` (`@0-15`).
pub fn add_exhaustion(current: f32, delta: f32) -> f32 {
    (current + delta).min(FOOD_EXHAUSTION_CAP)
}

/// `Player.causeFoodExhaustion(float)` (`player-full` @3864-29).
pub fn cause_food_exhaustion(
    current: f32,
    delta: f32,
    invulnerable: bool,
    is_client_side: bool,
) -> f32 {
    if invulnerable || is_client_side {
        current
    } else {
        add_exhaustion(current, delta)
    }
}

/// `Item.canDestroyBlock` (`@0-58`): TOOL with `canDestroyBlocksInCreative == false`
/// refuses when `instabuild == true`.
pub fn can_destroy_block(
    tool_can_destroy_in_creative: Option<bool>,
    instabuild: bool,
) -> bool {
    !(instabuild && tool_can_destroy_in_creative == Some(false))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovedReplacement {
    Air,
    WaterSource,
}

/// `Level.removeBlock(BlockPos, boolean isMoving)` (`@0-27`):
/// replaces with `fluid.createLegacyBlock()` (`WaterSource` if waterlogged, else `Air`),
/// `flags = 3 | (if is_moving { 64 } else { 0 })`.
pub const fn remove_block_write(
    has_water_fluid: bool,
    is_moving: bool,
) -> (RemovedReplacement, u8) {
    let replacement = if has_water_fluid {
        RemovedReplacement::WaterSource
    } else {
        RemovedReplacement::Air
    };
    let flags = 3 | if is_moving { 64 } else { 0 };
    (replacement, flags)
}

/// `Item.mineBlock` -> `ItemStack.hurtAndBreak` (`@356-385`, `@6-11`).
pub fn item_mine_block_durability_cost(
    has_tool_component: bool,
    damage_per_block: i32,
    block_destroy_speed: f32,
    is_client_side: bool,
    is_server_level: bool,
) -> i32 {
    if has_tool_component
        && !is_client_side
        && block_destroy_speed != 0.0f32
        && damage_per_block > 0
        && is_server_level
    {
        damage_per_block
    } else {
        0
    }
}

/// Data-driven partner removal rule from the block table (`playerWillDestroy` overriders).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartnerRemovalRule {
    None,
    /// Double-height blocks (`DoublePlantBlock.preventDropFromBottomPart`):
    /// acts only when `is_upper` (UPPER) is broken and cell below matches;
    /// `check_incorrect_tool` is `true` for doors (`preventsBlockDrops || !hasCorrectToolForDrops`)
    /// and `false` for tall plants (`preventsBlockDrops` only).
    BelowPartner {
        is_upper: bool,
        partner_matches: bool,
        partner_has_water: bool,
        check_incorrect_tool: bool,
    },
    /// Foot-to-head partner (`BedBlock.playerWillDestroy`): creative (`preventsBlockDrops`) + `is_foot` only.
    OffsetPartner {
        is_foot: bool,
        partner_offset: [i32; 3],
        partner_matches: bool,
    },
    /// Base destruction (`PistonHeadBlock.playerWillDestroy`): creative + fitting base -> `destroyBlock(base, false)`.
    DestroyPartnerNoDrops {
        partner_offset: [i32; 3],
        partner_matches: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestroySideEffect {
    SendBlockUpdate([i32; 3], u8),
    LevelEvent2001([i32; 3]),
    GameEventBlockDestroy([i32; 3]),
    SetBlock([i32; 3], RemovedReplacement, u8),
    DestroyBlockNoDrops([i32; 3]),
    DamageTool(i32),
    DropResources([i32; 3]),
}

#[derive(Clone, Copy, Debug)]
pub struct DestroyBlockInput {
    pub pos: [i32; 3],
    pub is_client_side: bool,
    pub is_server_level: bool,
    pub tool_can_destroy_in_creative: Option<bool>,
    pub has_tool_component: bool,
    pub tool_damage_per_block: i32,
    pub tool_correct_for_drops: bool,
    pub block_requires_correct_tool: bool,
    pub block_destroy_speed: f32,
    pub is_game_master_block: bool,
    pub can_use_game_master_blocks: bool,
    pub action_restricted: bool,
    pub prevents_block_drops: bool,
    pub invulnerable: bool,
    pub has_water_fluid: bool,
    pub partner_rule: PartnerRemovalRule,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DestroyBlockResult {
    pub succeeded: bool,
    pub exhaustion_added: f32,
    pub effects: Vec<DestroySideEffect>,
}

/// `ServerPlayerGameMode.destroyBlock` (`spgm-destroyBlock.txt` @0-273) mode-unified chain.
pub fn destroy_block(input: DestroyBlockInput) -> DestroyBlockResult {
    let mut effects = Vec::new();
    if !can_destroy_block(input.tool_can_destroy_in_creative, input.prevents_block_drops) {
        return DestroyBlockResult { succeeded: false, exhaustion_added: 0.0, effects };
    }
    if input.is_game_master_block && !input.can_use_game_master_blocks {
        effects.push(DestroySideEffect::SendBlockUpdate(input.pos, 3));
        return DestroyBlockResult { succeeded: false, exhaustion_added: 0.0, effects };
    }
    if input.action_restricted {
        return DestroyBlockResult { succeeded: false, exhaustion_added: 0.0, effects };
    }

    let can_harvest = has_correct_tool_for_drops(
        input.block_requires_correct_tool,
        input.tool_correct_for_drops,
    );

    if !input.is_client_side {
        match input.partner_rule {
            PartnerRemovalRule::None => {}
            PartnerRemovalRule::BelowPartner {
                is_upper,
                partner_matches,
                partner_has_water,
                check_incorrect_tool,
            } => {
                let trigger = input.prevents_block_drops || (check_incorrect_tool && !can_harvest);
                if trigger && is_upper && partner_matches {
                    let partner_pos = [input.pos[0], input.pos[1] - 1, input.pos[2]];
                    let repl = if partner_has_water {
                        RemovedReplacement::WaterSource
                    } else {
                        RemovedReplacement::Air
                    };
                    effects.push(DestroySideEffect::SetBlock(partner_pos, repl, 35));
                    effects.push(DestroySideEffect::LevelEvent2001(partner_pos));
                }
            }
            PartnerRemovalRule::OffsetPartner {
                is_foot,
                partner_offset,
                partner_matches,
            } => {
                if input.prevents_block_drops && is_foot && partner_matches {
                    let partner_pos = [
                        input.pos[0] + partner_offset[0],
                        input.pos[1] + partner_offset[1],
                        input.pos[2] + partner_offset[2],
                    ];
                    effects.push(DestroySideEffect::SetBlock(partner_pos, RemovedReplacement::Air, 35));
                    effects.push(DestroySideEffect::LevelEvent2001(partner_pos));
                }
            }
            PartnerRemovalRule::DestroyPartnerNoDrops {
                partner_offset,
                partner_matches,
            } => {
                if input.prevents_block_drops && partner_matches {
                    let partner_pos = [
                        input.pos[0] + partner_offset[0],
                        input.pos[1] + partner_offset[1],
                        input.pos[2] + partner_offset[2],
                    ];
                    effects.push(DestroySideEffect::DestroyBlockNoDrops(partner_pos));
                }
            }
        }
    }

    // super.playerWillDestroy: particles + gameEvent
    effects.push(DestroySideEffect::LevelEvent2001(input.pos));
    effects.push(DestroySideEffect::GameEventBlockDestroy(input.pos));

    // Level.removeBlock(pos, false)
    let (repl, flags) = remove_block_write(input.has_water_fluid, false);
    effects.push(DestroySideEffect::SetBlock(input.pos, repl, flags));

    if input.prevents_block_drops {
        return DestroyBlockResult { succeeded: true, exhaustion_added: 0.0, effects };
    }

    let dur_cost = item_mine_block_durability_cost(
        input.has_tool_component,
        input.tool_damage_per_block,
        input.block_destroy_speed,
        input.is_client_side,
        input.is_server_level,
    );
    if dur_cost > 0 {
        effects.push(DestroySideEffect::DamageTool(dur_cost));
    }

    let mut exhaustion_added = 0.0f32;
    if can_harvest {
        if !input.invulnerable && !input.is_client_side {
            exhaustion_added = BLOCK_DESTROY_EXHAUSTION;
        }
        if input.is_server_level {
            effects.push(DestroySideEffect::DropResources(input.pos));
        }
    }

    DestroyBlockResult {
        succeeded: true,
        exhaustion_added,
        effects,
    }
}

#[cfg(test)]
mod witnesses {
    use super::*;

    // The two parts of this file that are not rows, and why.

    /// Not a row: `MiningWork::progress` wraps the private `progress_at`, so a row would need a
    /// new `pub` on the law to be read from `tests/jar.rs`. This is the only witness that the
    /// closed form `p * (n as f32)` and `first_tick`'s bisection agree at the 5000th tick, and it
    /// is the reason `first_tick` trisects the closed form instead of summing `p` n times.
    #[test]
    fn obsidian_break_bracket_is_five_thousand_ticks() {
        // Why obsidian-hand-ground is 5000 (not 5001): p = 0x3951_b717 < 0.0002 in f64
        // so ceil(1/p) = 5001, whereas MiningWork::progress evaluates p * (n as f32) >= 1.0
        // and rounds p * 5000.0f32 up to 1.0f32.
        let target = MiningTarget { position: [0, 0, 0], identity: 1 };
        let obsidian_hard = f32::from_bits(0x4248_0000); // checker-output.txt:16 (50.0f)
        let obsidian_hand = MiningModifiers {
            tool_base_speed: f32::from_bits(0x3f80_0000),
            submerged_mining_speed: f32::from_bits(0x3e4c_cccd) as f64, // probe-output.txt:13 (0.2f)
            ..MiningModifiers::default()
        }
        .into_sample(target, obsidian_hard, false);
        let work = MiningWork { target, start_tick: 0 };
        assert!(work.progress(4998, obsidian_hand) < 1.0);
        assert!(work.progress(4999, obsidian_hand) >= 1.0);
        assert_eq!(obsidian_hand.break_ticks(), Some(5000));
    }

    /// Not a row: each case is a sequence of packets against one live `BreakPacketClock`, and the
    /// STOP matrix asserts the clock is byte-for-byte unchanged between two of the steps — that
    /// "no write happened" is a property of a run, not of a row. The reach and
    /// `block_action_restricted` cases that used to live here are `mining_reach.tsv` and
    /// `mining_action_restricted.tsv` now.
    #[test]
    fn break_packet_clock_sequences() {
        // C1a/C1b/C1c maxY gate (check-probe-output.txt:5-28)
        let mut clock = BreakPacketClock {
            game_ticks: 100,
            is_destroying_block: true,
            destroy_pos: [40, 0, 0],
            destroy_progress_start: 90,
            ..BreakPacketClock::default()
        };
        let mk_input = |action: BreakPacketAction, p: [i32; 3], instabuild: bool, air: bool, prog: f32| BreakGateInput {
            action,
            pos: p,
            eye_pos: [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5],
            block_interaction_range: 4.5,
            max_y: 319,
            under_spawn_protection: false,
            may_interact: true,
            instabuild,
            action_restricted: false,
            target_is_air: air,
            destroy_progress: prog,
        };
        assert_eq!(
            handle_block_break_action(&mut clock, mk_input(BreakPacketAction::Stop, [10, 320, 0], false, true, 0.0)),
            BreakPacketOutcome::RefusedTooHighSendBlockUpdate([10, 320, 0])
        );
        assert_eq!(clock.destroy_pos, [40, 0, 0]);
        assert_eq!(
            handle_block_break_action(&mut clock, mk_input(BreakPacketAction::Start, [10, 319, 0], false, true, 0.0)),
            BreakPacketOutcome::SurvivalStartArmed { pos: [10, 319, 0], stage: 10, reset_old_pos: Some([40, 0, 0]) }
        );

        // S2 creative START on bedrock (probe-output.txt:30-40)
        let mut c2 = BreakPacketClock { game_ticks: 100, ..BreakPacketClock::default() };
        assert_eq!(
            handle_block_break_action(&mut c2, mk_input(BreakPacketAction::Start, [20, 0, 0], true, false, 0.0)),
            BreakPacketOutcome::CreativeDestroyAndAck([20, 0, 0])
        );
        assert!(!c2.is_destroying_block);

        // S3 survival START on bedrock -> stage 0 (probe-output.txt:42-50)
        assert_eq!(
            handle_block_break_action(&mut c2, mk_input(BreakPacketAction::Start, [20, 0, 0], false, false, 0.0)),
            BreakPacketOutcome::SurvivalStartArmed { pos: [20, 0, 0], stage: 0, reset_old_pos: None }
        );

        // S4b survival START on air while active (probe-output.txt:62-72)
        let mut c4 = BreakPacketClock {
            game_ticks: 100,
            is_destroying_block: true,
            destroy_pos: [40, 0, 0],
            destroy_progress_start: 90,
            last_sent_state: 3,
            ..BreakPacketClock::default()
        };
        assert_eq!(
            handle_block_break_action(&mut c4, mk_input(BreakPacketAction::Start, [30, 0, 0], false, true, 0.0)),
            BreakPacketOutcome::SurvivalStartArmed { pos: [30, 0, 0], stage: 10, reset_old_pos: Some([40, 0, 0]) }
        );
        assert_eq!(c4.last_sent_state, 10);

        // S5/S6/S7/C4 STOP matrix (probe-output.txt:74-91, check-probe-output.txt:45-50)
        let mut c5 = BreakPacketClock {
            game_ticks: 100,
            is_destroying_block: true,
            destroy_pos: [40, 0, 0],
            destroy_progress_start: 90,
            has_delayed_destroy: true,
            delayed_destroy_pos: [60, 0, 0],
            delayed_tick_start: 80,
            last_sent_state: -999,
        };
        let snap = c5;
        assert_eq!(
            handle_block_break_action(&mut c5, mk_input(BreakPacketAction::Stop, [50, 0, 0], false, false, 0.0)),
            BreakPacketOutcome::StopNoopOtherPos
        );
        assert_eq!(c5, snap);
        assert_eq!(
            handle_block_break_action(&mut c5, mk_input(BreakPacketAction::Stop, [40, 0, 0], false, false, 0.0067)),
            BreakPacketOutcome::StopNoopDelayedPending { world_read: true }
        );
        assert_eq!(c5, snap);
        c5.has_delayed_destroy = false;
        assert_eq!(
            handle_block_break_action(&mut c5, mk_input(BreakPacketAction::Stop, [40, 0, 0], false, false, 0.0067)),
            BreakPacketOutcome::StopHandedOffToDelayed([40, 0, 0])
        );
        assert!(!c5.is_destroying_block && c5.has_delayed_destroy && c5.delayed_destroy_pos == [40, 0, 0]);

        // ABORT clears is_destroying_block and reports mismatched destroy_pos
        let mut c_abort = BreakPacketClock {
            game_ticks: 100,
            is_destroying_block: true,
            destroy_pos: [40, 0, 0],
            ..BreakPacketClock::default()
        };
        assert_eq!(
            handle_block_break_action(&mut c_abort, mk_input(BreakPacketAction::Abort, [41, 0, 0], false, false, 0.0)),
            BreakPacketOutcome::Aborted { pos: [41, 0, 0], mismatched_destroy_pos: Some([40, 0, 0]) }
        );
        assert!(!c_abort.is_destroying_block);
    }
}
