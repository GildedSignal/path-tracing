//! Rows 6–9 of `world_hooks` (the beacon, the conduit, the bell, the command block) and rows 10–12
//! (the wither, the warden, the iron golem).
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
//! The three entity rows are the same shape, and their numbers come from the same place:
//! `javap -p -c -constants` over `server-26.2` — `WitherBoss` (`aiStep@0-814`,
//! `customServerAiStep@0-742`, `hurtServer@0-157`, `makeInvulnerable@0-27`, `checkDespawn@0-33`,
//! `isPowered@0-19`, `canDestroy@0-22`, `getHeadX/Y/Z`, `rotlerp@0-34`, `performRangedAttack`),
//! `Warden` (`customServerAiStep@0-94`, `increaseAngerAt@0-88`, `hurtServer@0-103`,
//! `canTargetEntity@0-99`, `doPush@0-54`, the gates at `@232-1200`), `AngerLevel` (`byAnger@0-37`),
//! `AngerManagement` (`increaseAnger@0-89`, `tick@0-293`), `SonicBoom` (`tick@0-110`,
//! `lambda$tick$2@0-198`, `setCooldown@0-15`) and `IronGolem` (`doHurtTarget@0-144`,
//! `hurtServer@0-38`, `mobInteract@0-93`, `offerFlower@0-39`, `canAttack@0-36`, `aiStep@0-60`,
//! `getCrackiness@0-15`) with `Crackiness.byFraction@0-43`.
//!
//! ```text
//! WITHER_PHASE  <invulnerable ticks> <tickCount> <ticks left|-> <bursts> <heals>
//! WITHER_PHASE_BAR <phase ticks in> <progress>                    1 - ticks / 220
//! WITHER_SPAWN  <maxHealth> <ticks> <health> <progress>            makeInvulnerable
//! WITHER_BAR    <health> <maxHealth> <progress>                   tick@726-739
//! WITHER_POWERED <health> <maxHealth> <powered>
//! WITHER_BLOW   <immune> <byWither> <spawn phase> <bypass> <powered> <arrow|wind> <friend> <accepted>
//! WITHER_HURRY  <counter> <idle a b c> <counter'> <idle a' b' c'>
//! WITHER_FLIGHT <vx vy vz> <px py pz> <powered> <yRot> <vx' vy' vz'> <yRot'>
//! WITHER_CHASE  <vx vy vz> <px py pz> <mx my mz> <powered> <yRot> <vx' vy' vz'> <yRot'>
//! WITHER_HEAD_XYZ <head> <bodyRot> <scale> <x> <z> <y>            getHeadX/Y/Z
//! WITHER_HEAD_AIM <hx hy hz> <ex ey ez> <xRot> <yRot> <xRot'> <yRot'>
//! WITHER_HEAD_REST <xRot> <yRot> <bodyRot> <xRot'> <yRot'>
//! WITHER_HEAD_PLAN <due> <idle> <darts allowed> <has mark> <mark holds> <replans> <darts>
//!                  <drops> <fires> <scans>
//! WITHER_PLAN_DUE <tickCount> <nextInt(10)> <next>
//! WITHER_KEEP_DUE <tickCount> <nextInt(20)> <next>
//! WITHER_KEEPS  <present> <attackable> <distance sqr> <sight> <kept>
//! WITHER_DART   <centre x y z> <nextDouble x y z> <dart x y z>
//! WITHER_SKULL  <head> <nextFloat> <dangerous>
//! WITHER_BREAK  <counter> <width> <height> <mob griefing> <counter'> <breaks> <across> <up>
//! WITHER_DESTROY <air> <immune> <destroys>
//! WITHER_DESPAWN <peaceful> <allowed in peaceful> <discards>
//! WITHER_HEAL   <tickCount> <heals>
//! ANGER_LEVEL   <anger> <calm|agitated|angry>
//! ANGER_INCREASE <row: -|n> <carried: -|n> <amount> <after>
//! ANGER_CONVERT <delay> <delay'> <converts>
//! ANGER_DECAY   <anger> <after: -|n>
//! ANGER_ROW     <anger> <keeps> <removal: none|dimension|chunk|player> <anger': -|n> <carried: -|n>
//! ANGER_AT      <touch|blow> <anger>
//! WARDEN_LISTENS <gated> <is player> <was player> <anger> <sound> <angers> <digs> <erases> <hears>
//! WARDEN_TICK   <tickCount> <id> <darkness> <anger>
//! WARDEN_PUSH   <no AI> <touch cooldown> <feels>
//! WARDEN_TARGET <living> <same level> <no creative> <not allied> <not armor stand> <not warden>
//!               <not invulnerable> <not dead> <in border> <targets>
//! WARDEN_DIGGING <digging> <emerging> <ignores explosion> <pushable> <height>
//! WARDEN_INVULN <digging or emerging> <bypasses> <invulnerable>
//! WARDEN_STEP   <moveDist> <next>
//! WARDEN_BLOW   <has mark> <direct> <within five> <sets the mark>
//! SONIC_RANGE   <dx> <dy> <dz> <in range>
//! SONIC_TICK    <age> <sound cooldown> <in reach> <arms> <boom>
//! SONIC_RAYS    <chest x y z> <eye x y z> <dir x y z> <rays>
//! SONIC_PUSH    <dir x y z> <knockback resistance> <push x y z>
//! GOLEM_DAMAGE  <attack damage> <nextInt> <damage>
//! GOLEM_LIFT    <knockback resistance> <lift>
//! GOLEM_CRACK   <health fraction> <none|low|medium|high>
//! GOLEM_CRACKS  <before> <after> <damage sound>
//! GOLEM_SHOVE   <enemy> <creeper> <nextInt(20)> <takes the mark>
//! GOLEM_SPRINT  <horizontal speed sqr> <nextInt(5)> <sprints>
//! GOLEM_FLOWER  <offering> <tick> <event>
//! GOLEM_ANIMATION <attack tick> <offer tick> <attack'> <offer'>
//! GOLEM_CAN_ATTACK <player created> <mark is player> <mark is creeper> <attacks>
//! GOLEM_REPAIR  <health> <maxHealth> <nextFloat a> <nextFloat b> <health'> <volume: -|n>
//! GOLEM_ANGER   <nextInt(381)> <ticks>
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

use law::interact::BlockId;
use law::world_hooks::*;
use law::Aabb;
use law::Vec3;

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

/// Rows 10–12: the wither, the warden and the iron golem. The wither's progress columns are written
/// where the division is exact — 0, a quarter, a half, three quarters and one — because a bar's
/// fraction of 219/220 is a float's own business and not a number a reading can flip.
const ENTITY_ROWS: &str = r#"# source: jar 26.2 WitherBoss, Warden, AngerLevel, AngerManagement, SonicBoom, IronGolem, Crackiness
WITHER_PHASE 0 0 - 0 0
WITHER_PHASE 220 0 219 0 1
WITHER_PHASE 220 1 219 0 0
WITHER_PHASE 220 10 219 0 1
WITHER_PHASE 1 5 0 1 0
WITHER_PHASE 2 20 1 0 1
WITHER_PHASE_BAR 1 1
WITHER_PHASE_BAR 56 0.75
WITHER_PHASE_BAR 111 0.5
WITHER_PHASE_BAR 166 0.25
WITHER_PHASE_BAR 221 0
WITHER_SPAWN 300 220 100 0
WITHER_SPAWN 150 220 50 0
WITHER_BAR 300 300 1
WITHER_BAR 150 300 0.5
WITHER_BAR 0 300 0
WITHER_POWERED 300 300 0
WITHER_POWERED 151 300 0
WITHER_POWERED 150 300 1
WITHER_POWERED 1 300 1
WITHER_BLOW 0 0 0 0 0 0 0 1
WITHER_BLOW 1 0 0 0 0 0 0 0
WITHER_BLOW 0 1 0 0 0 0 0 0
WITHER_BLOW 0 0 1 0 0 0 0 0
WITHER_BLOW 0 0 1 1 0 0 0 1
WITHER_BLOW 0 0 0 0 1 1 0 0
WITHER_BLOW 0 0 0 0 1 0 0 1
WITHER_BLOW 0 0 0 0 0 1 0 1
WITHER_BLOW 0 0 0 0 0 0 1 0
WITHER_HURRY 0 0 0 0 20 3 3 3
WITHER_HURRY 7 1 2 3 7 4 5 6
WITHER_HURRY 20 15 15 15 20 18 18 18
WITHER_FLIGHT 0 0 0 0 64 0 0 0 0 0 0 0
WITHER_FLIGHT 0.5 1 0 0 64 0 0 0 0.5 0.6 0 -90
WITHER_CHASE 0 0 0 0 64 0 10 64 0 0 0 0.3 0.3 0 -90
WITHER_CHASE 0 0 0 0 64 0 2 64 0 0 0 0 0.3 0 0
WITHER_CHASE 0 0 0 0 80 0 0 80 0 1 0 0 0 0 0
WITHER_CHASE 0 0 0 0 64 0 0 69 0 1 0 0 0.3 0 0
WITHER_CHASE 0 -1 0 0 64 0 0 64 0 0 0 0 0.3 0 0
WITHER_HEAD_XYZ 0 90 1 0 0 3
WITHER_HEAD_XYZ 1 0 1 1.3 0 2.2
WITHER_HEAD_XYZ 1 0 2 2.6 0 4.4
WITHER_HEAD_XYZ 0 0 2 0 0 6
WITHER_HEAD_AIM 0 0 0 3 0 0 0 0 0 -10
WITHER_HEAD_REST 0 0 0 0 0
WITHER_HEAD_REST 0 0 180 0 -10
WITHER_HEAD_REST 350 350 10 350 360
WITHER_HEAD_PLAN 0 20 1 1 1 0 0 0 1 0
WITHER_HEAD_PLAN 1 20 1 1 1 1 1 0 1 0
WITHER_HEAD_PLAN 1 15 1 1 1 1 0 0 1 0
WITHER_HEAD_PLAN 1 16 1 1 1 1 1 0 1 0
WITHER_HEAD_PLAN 1 16 0 1 1 1 0 0 1 0
WITHER_HEAD_PLAN 1 0 1 0 0 1 0 0 0 1
WITHER_HEAD_PLAN 1 0 1 1 0 1 0 1 0 0
WITHER_PLAN_DUE 100 0 110
WITHER_PLAN_DUE 100 9 119
WITHER_KEEP_DUE 100 0 140
WITHER_KEEP_DUE 100 19 159
WITHER_KEEPS 1 1 900 1 1
WITHER_KEEPS 1 1 900.01 1 0
WITHER_KEEPS 0 1 1 1 0
WITHER_KEEPS 1 0 1 1 0
WITHER_KEEPS 1 1 1 0 0
WITHER_DART 0 0 0 0 0 0 -10 -5 -10
WITHER_DART 0 0 0 0.5 0.5 0.5 0 0 0
WITHER_DART 5 70 -5 0 1 1 -5 75 5
WITHER_SKULL 0 0 1
WITHER_SKULL 0 0.001 0
WITHER_SKULL 1 0 0
WITHER_BREAK 20 0.9 3.5 1 19 0 1 3
WITHER_BREAK 1 0.9 3.5 1 0 1 1 3
WITHER_BREAK 1 0.9 3.5 0 0 0 1 3
WITHER_BREAK 0 0.9 3.5 1 0 0 1 3
WITHER_BREAK 5 3 7.9 1 4 0 2 7
WITHER_DESTROY 1 0 0
WITHER_DESTROY 0 1 0
WITHER_DESTROY 0 0 1
WITHER_DESTROY 1 1 0
WITHER_DESPAWN 1 0 1
WITHER_DESPAWN 1 1 0
WITHER_DESPAWN 0 0 0
WITHER_HEAL 0 1
WITHER_HEAL 19 0
WITHER_HEAL 20 1
ANGER_LEVEL 0 calm
ANGER_LEVEL 39 calm
ANGER_LEVEL 40 agitated
ANGER_LEVEL 79 agitated
ANGER_LEVEL 80 angry
ANGER_LEVEL 150 angry
ANGER_INCREASE - - 35 35
ANGER_INCREASE 30 - 35 65
ANGER_INCREASE 140 - 35 150
ANGER_INCREASE - 90 35 90
ANGER_INCREASE 100 40 35 135
ANGER_INCREASE 10 90 35 45
ANGER_CONVERT 2 1 0
ANGER_CONVERT 1 2 1
ANGER_CONVERT 0 2 1
ANGER_CONVERT 5 4 0
ANGER_DECAY 1 -
ANGER_DECAY 0 -
ANGER_DECAY 2 1
ANGER_DECAY 150 149
ANGER_ROW 5 1 none 4 -
ANGER_ROW 1 1 none - -
ANGER_ROW 5 0 none - -
ANGER_ROW 5 1 chunk - 4
ANGER_ROW 1 1 chunk - -
ANGER_ROW 5 0 dimension - 4
ANGER_ROW 150 1 player - 149
ANGER_AT touch 35
ANGER_AT blow 100
WARDEN_LISTENS 1 1 1 80 1 1 1 1 1
WARDEN_LISTENS 1 1 1 79 1 1 1 0 1
WARDEN_LISTENS 1 1 0 80 1 1 1 0 1
WARDEN_LISTENS 1 0 1 80 1 1 1 0 1
WARDEN_LISTENS 0 1 1 80 1 0 0 0 0
WARDEN_LISTENS 1 0 0 80 0 1 1 0 0
WARDEN_TICK 0 0 1 1
WARDEN_TICK 100 20 1 1
WARDEN_TICK 100 19 0 1
WARDEN_TICK 1 0 0 0
WARDEN_TICK 20 0 0 1
WARDEN_TICK 120 120 1 1
WARDEN_PUSH 0 0 1
WARDEN_PUSH 0 1 0
WARDEN_PUSH 1 0 0
WARDEN_TARGET 1 1 1 1 1 1 1 1 1 1
WARDEN_TARGET 0 1 1 1 1 1 1 1 1 0
WARDEN_TARGET 1 0 1 1 1 1 1 1 1 0
WARDEN_TARGET 1 1 0 1 1 1 1 1 1 0
WARDEN_TARGET 1 1 1 0 1 1 1 1 1 0
WARDEN_TARGET 1 1 1 1 0 1 1 1 1 0
WARDEN_TARGET 1 1 1 1 1 0 1 1 1 0
WARDEN_TARGET 1 1 1 1 1 1 0 1 1 0
WARDEN_TARGET 1 1 1 1 1 1 1 0 1 0
WARDEN_TARGET 1 1 1 1 1 1 1 1 0 0
WARDEN_DIGGING 0 0 0 1 2.9
WARDEN_DIGGING 1 0 1 0 1
WARDEN_DIGGING 0 1 1 0 1
WARDEN_INVULN 1 0 1
WARDEN_INVULN 1 1 0
WARDEN_INVULN 0 0 0
WARDEN_INVULN 0 1 0
WARDEN_STEP 0 0.55
WARDEN_STEP -1 -0.45
WARDEN_BLOW 0 1 0 1
WARDEN_BLOW 0 0 1 1
WARDEN_BLOW 0 0 0 0
WARDEN_BLOW 1 1 1 0
SONIC_RANGE 0 0 0 1
SONIC_RANGE 15 0 0 0
SONIC_RANGE 14.99 0 0 1
SONIC_RANGE 0 20 0 0
SONIC_RANGE 0 19.9 0 1
SONIC_RANGE 10 19 10 1
SONIC_RANGE 0 0 15 0
SONIC_TICK 0 0 1 0 0
SONIC_TICK 33 0 1 0 0
SONIC_TICK 34 0 1 1 1
SONIC_TICK 34 1 1 0 0
SONIC_TICK 40 0 0 1 0
SONIC_TICK 59 0 1 1 1
SONIC_RAYS 0 1.6 0 3 1.6 0 1 0 0 10
SONIC_RAYS 0 1.6 0 0 1.6 4 0 0 1 11
SONIC_RAYS 0 1.6 0 0 1.6 0 0 0 0 7
SONIC_PUSH 1 0 0 0 2.5 0 0
SONIC_PUSH 1 0 0 1 0 0 0
SONIC_PUSH 0 1 0 0 0 0.5 0
SONIC_PUSH 0.5 0 0.5 0 1.25 0 1.25
SONIC_PUSH 1 0 0 0.5 1.25 0 0
GOLEM_DAMAGE 15 0 7.5
GOLEM_DAMAGE 15 14 21.5
GOLEM_DAMAGE 0 5 0
GOLEM_DAMAGE 0.5 3 0.5
GOLEM_LIFT 0 0.4000000059604645
GOLEM_LIFT 1 0
GOLEM_LIFT 0.5 0.20000000298023224
GOLEM_CRACK 0 high
GOLEM_CRACK 0.2499 high
GOLEM_CRACK 0.25 medium
GOLEM_CRACK 0.4999 medium
GOLEM_CRACK 0.5 low
GOLEM_CRACK 0.75 none
GOLEM_CRACK 1 none
GOLEM_CRACKS none high 1
GOLEM_CRACKS high high 0
GOLEM_SHOVE 1 0 0 1
GOLEM_SHOVE 1 0 1 0
GOLEM_SHOVE 0 0 0 0
GOLEM_SHOVE 1 1 0 0
GOLEM_SPRINT 1 0 1
GOLEM_SPRINT 1 1 0
GOLEM_SPRINT 0.0000002 0 0
GOLEM_SPRINT 0.0000003 0 1
GOLEM_FLOWER 1 400 11
GOLEM_FLOWER 0 0 34
GOLEM_ANIMATION 10 0 9 0
GOLEM_ANIMATION 0 400 0 399
GOLEM_ANIMATION 0 0 0 0
GOLEM_ANIMATION 1 1 0 0
GOLEM_CAN_ATTACK 1 1 0 0
GOLEM_CAN_ATTACK 1 0 0 1
GOLEM_CAN_ATTACK 0 1 0 1
GOLEM_CAN_ATTACK 0 0 1 0
GOLEM_REPAIR 50 100 0 0 75 1
GOLEM_REPAIR 90 100 0 0 100 1
GOLEM_REPAIR 100 100 0 0 100 -
GOLEM_REPAIR 50 100 1 0 75 1.2
GOLEM_REPAIR 50 100 0.5 0.5 75 1
GOLEM_REPAIR 0 100 0 0 0 -
GOLEM_ANGER 0 400
GOLEM_ANGER 380 780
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

/// A `-` field is "no such thing"; anything else is the number the row states.
fn opt<T: std::str::FromStr>(text: &str) -> Option<T>
where
    T::Err: std::fmt::Display,
{
    (text != "-").then(|| num::<T>(text))
}

/// The three fields at `at`, read as a position.
fn point(f: &[&str], at: usize) -> Vec3 {
    Vec3::new(num::<f64>(f[at]), num::<f64>(f[at + 1]), num::<f64>(f[at + 2]))
}

/// Three `f64` columns, compared by bits: a row's number is the jar's, not a value near it.
fn want_points(f: &[&str], at: usize) -> [u64; 3] {
    [num::<f64>(f[at]).to_bits(), num::<f64>(f[at + 1]).to_bits(), num::<f64>(f[at + 2]).to_bits()]
}

fn bits_of(v: Vec3) -> [u64; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

fn rung(text: &str) -> AngerLevel {
    match text {
        "calm" => AngerLevel::Calm,
        "agitated" => AngerLevel::Agitated,
        "angry" => AngerLevel::Angry,
        other => panic!("unknown anger level {other}"),
    }
}

fn removal(text: &str) -> Option<AngerRemoval> {
    match text {
        "none" => None,
        "dimension" => Some(AngerRemoval::ChangedDimension),
        "chunk" => Some(AngerRemoval::UnloadedToChunk),
        "player" => Some(AngerRemoval::UnloadedWithPlayer),
        other => panic!("unknown removal reason {other}"),
    }
}

fn band(text: &str) -> Crackiness {
    match text {
        "none" => Crackiness::None,
        "low" => Crackiness::Low,
        "medium" => Crackiness::Medium,
        "high" => Crackiness::High,
        other => panic!("unknown crackiness band {other}"),
    }
}

#[test]
fn the_three_entities_answer_the_jars_rows() {
    let mut rows = 0;
    for row in walk::Table::ragged("world_hooks_witness.rs", ENTITY_ROWS) {
        rows += 1;
        let f = row.fields();
        match f[0] {
            "WITHER_PHASE" => {
                let phase = wither_spawn_phase(num::<i32>(f[1]), num::<i32>(f[2]));
                match opt::<i32>(f[3]) {
                    None => assert!(phase.is_none(), "{row}: no phase at all"),
                    Some(ticks) => {
                        let phase = phase.expect("a running phase");
                        assert_eq!(phase.ticks, ticks, "{row}: the ticks the phase has left");
                        assert_eq!(
                            (phase.bursts, phase.heals),
                            (on(f[4]), on(f[5])),
                            "{row}: the phase's own tick"
                        );
                    }
                }
            }
            "WITHER_PHASE_BAR" => {
                let phase = wither_spawn_phase(num::<i32>(f[1]), 0).expect("a running phase");
                assert_eq!(phase.progress.to_bits(), num::<f32>(f[2]).to_bits(), "{row}: the bar");
            }
            "WITHER_SPAWN" => {
                let spawn = wither_make_invulnerable(num::<f32>(f[1]));
                assert_eq!(spawn.ticks, num::<i32>(f[2]), "{row}: the count it restarts at");
                assert_eq!(spawn.health.to_bits(), num::<f32>(f[3]).to_bits(), "{row}: a third");
                assert_eq!(spawn.progress.to_bits(), num::<f32>(f[4]).to_bits(), "{row}: the bar rewinds");
            }
            "WITHER_BAR" => assert_eq!(
                wither_health_progress(num::<f32>(f[1]), num::<f32>(f[2])).to_bits(),
                num::<f32>(f[3]).to_bits(),
                "{row}: health over maximum"
            ),
            "WITHER_POWERED" => assert_eq!(
                wither_is_powered(num::<f32>(f[1]), num::<f32>(f[2])),
                on(f[3]),
                "{row}: the shield at half health"
            ),
            "WITHER_BLOW" => {
                let blow = WitherBlow {
                    immune_tag: on(f[1]),
                    by_wither: on(f[2]),
                    spawn_phase: on(f[3]),
                    bypasses_invulnerability: on(f[4]),
                    powered: on(f[5]),
                    by_arrow_or_wind_charge: on(f[6]),
                    by_wither_friend: on(f[7]),
                };
                assert_eq!(wither_accepts_blow(blow), on(f[8]), "{row}: the blow that reaches it");
            }
            "WITHER_HURRY" => {
                let idle = [num::<i32>(f[2]), num::<i32>(f[3]), num::<i32>(f[4])];
                let (tick, hurried) = wither_blow_hurries(num::<i32>(f[1]), idle);
                assert_eq!(tick, num::<i32>(f[5]), "{row}: the break counter");
                assert_eq!(
                    hurried,
                    [num::<i32>(f[6]), num::<i32>(f[7]), num::<i32>(f[8])],
                    "{row}: every head hurried by three"
                );
            }
            "WITHER_FLIGHT" => {
                let flight = wither_flight(point(f, 1), point(f, 4), None, on(f[7]), num::<f32>(f[8]));
                assert_eq!(bits_of(flight.velocity), want_points(f, 9), "{row}: the flight, no mark");
                assert_eq!(flight.y_rot.to_bits(), num::<f32>(f[12]).to_bits(), "{row}: the yaw");
            }
            "WITHER_CHASE" => {
                let flight = wither_flight(
                    point(f, 1),
                    point(f, 4),
                    Some(point(f, 7)),
                    on(f[10]),
                    num::<f32>(f[11]),
                );
                assert_eq!(bits_of(flight.velocity), want_points(f, 12), "{row}: the dive and the chase");
                assert_eq!(flight.y_rot.to_bits(), num::<f32>(f[15]).to_bits(), "{row}: the yaw");
            }
            "WITHER_HEAD_XYZ" => {
                let (head, scale) = (num::<usize>(f[1]), num::<f32>(f[3]));
                let (x, z) = wither_head_offset(head, num::<f32>(f[2]), scale);
                assert_eq!(x.to_bits(), num::<f64>(f[4]).to_bits(), "{row}: the head's x");
                assert_eq!(z.to_bits(), num::<f64>(f[5]).to_bits(), "{row}: the head's z");
                assert_eq!(
                    wither_head_height(head, scale).to_bits(),
                    num::<f32>(f[6]).to_bits(),
                    "{row}: the head's height"
                );
            }
            "WITHER_HEAD_AIM" => {
                let (x, y) = wither_head_angles(
                    point(f, 1),
                    Some(point(f, 4)),
                    num::<f32>(f[7]),
                    num::<f32>(f[8]),
                    0.0,
                );
                assert_eq!(
                    (x.to_bits(), y.to_bits()),
                    (num::<f32>(f[9]).to_bits(), num::<f32>(f[10]).to_bits()),
                    "{row}: the two rotlerps"
                );
            }
            "WITHER_HEAD_REST" => {
                let (x, y) = wither_head_angles(
                    Vec3::default(),
                    None,
                    num::<f32>(f[1]),
                    num::<f32>(f[2]),
                    num::<f32>(f[3]),
                );
                assert_eq!(
                    (x.to_bits(), y.to_bits()),
                    (num::<f32>(f[4]).to_bits(), num::<f32>(f[5]).to_bits()),
                    "{row}: a head with no mark turns to the body, and its pitch stands"
                );
            }
            "WITHER_HEAD_PLAN" => {
                let turn = wither_head_turn(WitherHeadPlan {
                    due: on(f[1]),
                    idle: num::<i32>(f[2]),
                    darts_allowed: on(f[3]),
                    has_mark: on(f[4]),
                    mark_holds: on(f[5]),
                });
                assert_eq!(
                    (turn.replans, turn.darts, turn.drops_mark, turn.fires, turn.scans),
                    (on(f[6]), on(f[7]), on(f[8]), on(f[9]), on(f[10])),
                    "{row}: one head's turn"
                );
            }
            "WITHER_PLAN_DUE" => assert_eq!(
                wither_head_plan_tick(num::<i32>(f[1]), num::<i32>(f[2])),
                num::<i32>(f[3]),
                "{row}: ten ticks out, plus the draw"
            ),
            "WITHER_KEEP_DUE" => assert_eq!(
                wither_head_keep_tick(num::<i32>(f[1]), num::<i32>(f[2])),
                num::<i32>(f[3]),
                "{row}: forty ticks out, plus the draw"
            ),
            "WITHER_KEEPS" => assert_eq!(
                wither_head_keeps_mark(on(f[1]), on(f[2]), num::<f64>(f[3]), on(f[4])),
                on(f[5]),
                "{row}: the mark a head keeps"
            ),
            "WITHER_DART" => {
                let dart = wither_head_dart(
                    point(f, 1),
                    [num::<f64>(f[4]), num::<f64>(f[5]), num::<f64>(f[6])],
                );
                assert_eq!(bits_of(dart), want_points(f, 7), "{row}: the drawn point");
            }
            "WITHER_SKULL" => assert_eq!(
                wither_skull_is_dangerous(num::<usize>(f[1]), num::<f32>(f[2])),
                on(f[3]),
                "{row}: one head rolls for a dangerous skull"
            ),
            "WITHER_BREAK" => {
                let broken = wither_break(num::<i32>(f[1]), num::<f32>(f[2]), num::<f32>(f[3]), on(f[4]));
                assert_eq!(broken.tick, num::<i32>(f[5]), "{row}: the counter, decremented first");
                assert_eq!(broken.breaks, on(f[6]), "{row}: the tick the pass runs on");
                assert_eq!((broken.across, broken.up), (num::<i32>(f[7]), num::<i32>(f[8])), "{row}: the box");
            }
            "WITHER_DESTROY" => assert_eq!(
                wither_can_destroy(on(f[1]), on(f[2])),
                on(f[3]),
                "{row}: what the pass takes"
            ),
            "WITHER_DESPAWN" => assert_eq!(
                wither_despawns(on(f[1]), on(f[2])),
                on(f[3]),
                "{row}: the peaceful world"
            ),
            "WITHER_HEAL" => assert_eq!(wither_heals(num::<i32>(f[1])), on(f[2]), "{row}: the twentieth tick"),
            "ANGER_LEVEL" => assert_eq!(
                anger_level(num::<i32>(f[1])),
                rung(f[2]),
                "{row}: the rung an anger stands at"
            ),
            "ANGER_INCREASE" => assert_eq!(
                anger_increase(opt::<i32>(f[1]), opt::<i32>(f[2]), num::<i32>(f[3])),
                num::<i32>(f[4]),
                "{row}: the capped sum, and the anger a uuid carried"
            ),
            "ANGER_CONVERT" => assert_eq!(
                anger_converts(num::<i32>(f[1])),
                (num::<i32>(f[2]), on(f[3])),
                "{row}: the conversion's delay"
            ),
            "ANGER_DECAY" => assert_eq!(
                anger_decay(num::<i32>(f[1])),
                opt::<i32>(f[2]),
                "{row}: a carried uuid loses one, and leaves at one"
            ),
            "ANGER_ROW" => {
                let after = anger_row(num::<i32>(f[1]), on(f[2]), removal(f[3]));
                assert_eq!(after.anger, opt::<i32>(f[4]), "{row}: the row the tick leaves");
                assert_eq!(after.carried, opt::<i32>(f[5]), "{row}: the anger handed to the uuid");
            }
            "ANGER_AT" => {
                let anger = match f[1] {
                    "touch" => WARDEN_DEFAULT_ANGER,
                    "blow" => warden_blow_anger(),
                    other => panic!("{row}: unknown anger cause {other}"),
                };
                assert_eq!(anger, num::<i32>(f[2]), "{row}: what a cause angers a warden by");
            }
            "WARDEN_LISTENS" => {
                let heard = warden_listens(
                    on(f[1]),
                    on(f[2]),
                    on(f[3]),
                    num::<i32>(f[4]),
                    on(f[5]),
                );
                assert_eq!(
                    (heard.angers, heard.digs, heard.erases_mark, heard.hears),
                    (on(f[6]), on(f[7]), on(f[8]), on(f[9])),
                    "{row}: an angering call"
                );
            }
            "WARDEN_TICK" => {
                let tick = warden_tick(num::<i32>(f[1]), num::<i32>(f[2]));
                assert_eq!(
                    (tick.darkness, tick.anger),
                    (on(f[3]), on(f[4])),
                    "{row}: the darkness and the anger table"
                );
            }
            "WARDEN_PUSH" => assert_eq!(
                warden_feels_push(on(f[1]), on(f[2])),
                on(f[3]),
                "{row}: the shove that is felt"
            ),
            "WARDEN_TARGET" => {
                let target = WardenTarget {
                    living: on(f[1]),
                    same_level: on(f[2]),
                    no_creative_or_spectator: on(f[3]),
                    not_allied: on(f[4]),
                    not_armor_stand: on(f[5]),
                    not_warden: on(f[6]),
                    not_invulnerable: on(f[7]),
                    not_dead_or_dying: on(f[8]),
                    in_world_border: on(f[9]),
                };
                assert_eq!(warden_can_target(target), on(f[10]), "{row}: a warden's enemy");
            }
            "WARDEN_DIGGING" => {
                let digging = warden_digging(on(f[1]), on(f[2]));
                assert_eq!(warden_ignores_explosion(digging), on(f[3]), "{row}: the blast it ignores");
                assert_eq!(warden_pushable(digging), on(f[4]), "{row}: the push it refuses");
                assert_eq!(warden_height(digging).to_bits(), num::<f32>(f[5]).to_bits(), "{row}: its height");
            }
            "WARDEN_INVULN" => assert_eq!(
                warden_invulnerable(on(f[1]), on(f[2])),
                on(f[3]),
                "{row}: the ground's shield"
            ),
            "WARDEN_STEP" => assert_eq!(
                warden_next_step(num::<f32>(f[1])).to_bits(),
                num::<f32>(f[2]).to_bits(),
                "{row}: moveDist plus a stride"
            ),
            "WARDEN_BLOW" => assert_eq!(
                warden_blow_sets_mark(on(f[1]), on(f[2]), on(f[3])),
                on(f[4]),
                "{row}: the mark a blow takes"
            ),
            "SONIC_RANGE" => assert_eq!(
                sonic_boom_in_range(num::<f64>(f[1]), num::<f64>(f[2]), num::<f64>(f[3])),
                on(f[4]),
                "{row}: fifteen wide and twenty tall, both strict"
            ),
            "SONIC_TICK" => {
                let tick = sonic_boom_tick(num::<i32>(f[1]), on(f[2]), on(f[3]));
                assert_eq!(
                    (tick.arms, tick.boom),
                    (on(f[4]), on(f[5])),
                    "{row}: the tick the boom lands on"
                );
            }
            "SONIC_RAYS" => {
                let (direction, rays) = sonic_boom_rays(point(f, 1), point(f, 4));
                assert_eq!(bits_of(direction), want_points(f, 7), "{row}: the ray's direction");
                assert_eq!(rays, num::<i32>(f[10]), "{row}: floor(length) + 7");
            }
            "SONIC_PUSH" => {
                let push = sonic_boom_push(point(f, 1), num::<f64>(f[4]));
                assert_eq!(bits_of(push), want_points(f, 5), "{row}: the push a landed boom gives");
            }
            "GOLEM_DAMAGE" => assert_eq!(
                iron_golem_damage(num::<f32>(f[1]), num::<i32>(f[2])).to_bits(),
                num::<f32>(f[3]).to_bits(),
                "{row}: half the damage plus a whole draw"
            ),
            "GOLEM_LIFT" => assert_eq!(
                iron_golem_lift(num::<f64>(f[1])).to_bits(),
                num::<f64>(f[2]).to_bits(),
                "{row}: the lift a landed blow gives"
            ),
            "GOLEM_CRACK" => assert_eq!(
                iron_golem_crackiness(num::<f32>(f[1])),
                band(f[2]),
                "{row}: the band health over maximum falls in"
            ),
            "GOLEM_CRACKS" => assert_eq!(
                iron_golem_cracks(band(f[1]), band(f[2])),
                on(f[3]),
                "{row}: the damage sound's gate"
            ),
            "GOLEM_SHOVE" => assert_eq!(
                iron_golem_shoves_into_mark(on(f[1]), on(f[2]), num::<i32>(f[3])),
                on(f[4]),
                "{row}: a shove that makes a mark"
            ),
            "GOLEM_SPRINT" => assert_eq!(
                iron_golem_sprints(num::<f64>(f[1]), num::<i32>(f[2])),
                on(f[3]),
                "{row}: the sprint particle's two gates"
            ),
            "GOLEM_FLOWER" => assert_eq!(
                iron_golem_flower(on(f[1])),
                (num::<i32>(f[2]), num::<i32>(f[3])),
                "{row}: the flower offer"
            ),
            "GOLEM_ANIMATION" => assert_eq!(
                iron_golem_animations(num::<i32>(f[1]), num::<i32>(f[2])),
                (num::<i32>(f[3]), num::<i32>(f[4])),
                "{row}: the two counters that fall"
            ),
            "GOLEM_CAN_ATTACK" => assert_eq!(
                iron_golem_can_attack(on(f[1]), on(f[2]), on(f[3])),
                on(f[4]),
                "{row}: what a golem will hit"
            ),
            "GOLEM_REPAIR" => {
                let repair = iron_golem_repair(
                    num::<f32>(f[1]),
                    num::<f32>(f[2]),
                    (num::<f32>(f[3]), num::<f32>(f[4])),
                );
                assert_eq!(repair.health.to_bits(), num::<f32>(f[5]).to_bits(), "{row}: the ingot's health");
                assert_eq!(
                    repair.volume.map(f32::to_bits),
                    opt::<f32>(f[6]).map(f32::to_bits),
                    "{row}: the repair sound, or a pass"
                );
            }
            "GOLEM_ANGER" => assert_eq!(
                iron_golem_anger_ticks(num::<i32>(f[1])),
                num::<i32>(f[2]),
                "{row}: four hundred plus a draw of three hundred and eighty-one"
            ),
            other => panic!("{row}: unexpected entity row kind {other}"),
        }
    }
    assert_eq!(rows, 214, "every row of the three entities ran");
}

// ===================================================================================================
// The plate's certificate: a set edited only on a crossing answers exactly as the poll
// ===================================================================================================

/// A standing body on the plate's own layer, at a box whose low corner is `x, z`.
fn at(x: f64, z: f64) -> TriggerEntity {
    TriggerEntity {
        bbox: Aabb::ordered(x, 64.0, z, x + 0.6, 65.8, z + 0.6),
        is_living: true,
        is_spectator: false,
        is_ignoring_block_triggers: false,
    }
}

/// `BasePressurePlateBlock.getEntityCount`'s count, kept as the set the movement path edits.
///
/// `compute_signal_strength` is the oracle here — it filters every entity, so it cannot be wrong
/// about the rule. The row starts with nobody on the plate, then walks the edits a tick really
/// makes (two bodies step on, a spectator steps on, one flips a flag while standing there, one stops
/// being a mob, one steps off, one spawns inside, one despawns, a section reload) and after **every**
/// step asserts three things: the set's count is the hardcoded number the edit predicts, its signal
/// is that count through the formula, and the poll agrees. The hardcoded count keeps the equality
/// from being vacuous — two empty sets agree for free, and a body at y = 0 misses the quarter-block
/// touch box, so every count would be a free zero.
///
/// Provenance: **ours** — an equality between the law's fast path and the law's own slow path.
/// `world_hooks.tsv` is the Mojang evidence for the *signal formula* (`weighted_or_binary_signal`),
/// not for the occupancy; the two rows answer different questions and neither replaces the other.
#[test]
fn occupancy_signal_equals_the_poll_after_every_edit() {
    let pos = [10, 64, 10];
    let heavy = PressurePlateState { block_id: BlockId::of("heavy_weighted_pressure_plate"), kind: PressurePlateKind::Weighted { max_weight: 150 }, signal: 0 };
    let stone = PressurePlateState { block_id: BlockId::of("stone_pressure_plate"), kind: PressurePlateKind::Binary { mobs_only: true }, signal: 0 };

    // Nobody on the plate yet: two bodies nearby, one far off, one spectator nearby. Each plate
    // gets its own copy, because the edits mutate the world as they go.
    let nobody_on_it = || vec![at(13.4, 10.4), at(13.5, 10.6), at(16.5, 10.5), {
        let mut s = at(13.45, 10.45);
        s.is_spectator = true;
        s
    }];

    // (heavy's count, stone's count) after each edit. The two differ only once a body stops being a
    // mob, which is the whole of `mobs_only`.
    let steps: [(&str, i32, i32); 9] = [
        ("nobody on it", 0, 0),
        ("two walked on", 2, 2),
        ("a spectator walked on", 2, 2),
        ("a flag flipped while standing", 1, 1),
        ("no longer a mob", 2, 1),
        ("one walked off", 1, 0),
        ("spawned on the plate", 2, 1),
        ("gone again", 1, 0),
        ("cleared to one", 1, 0),
    ];
    // The edit that runs before each observation, in order; `None` is the untouched start.
    let edits: [Option<fn(&mut PlateOccupancy, &mut Vec<TriggerEntity>)>; 9] = [
        None,
        Some(|occ, e| { e[0].bbox = at(10.4, 10.4).bbox; e[1].bbox = at(10.5, 10.6).bbox; occ.enter(0); occ.enter(1); }),
        Some(|occ, e| { e[3].bbox = at(10.45, 10.45).bbox; occ.enter(3); }),
        Some(|_, e| e[1].is_ignoring_block_triggers = true),
        Some(|_, e| { e[1].is_ignoring_block_triggers = false; e[1].is_living = false; }),
        Some(|occ, e| { occ.leave(0); e[0].bbox = at(13.0, 13.0).bbox; }),
        Some(|occ, e| { e.push(at(10.2, 10.2)); occ.enter(4); }),
        Some(|occ, e| { e[4].bbox = at(0.0, 0.0).bbox; occ.leave(4); }),
        Some(|occ, _| occ.cleared_to([1])),
    ];

    for (plate, heavy_row) in [(heavy, true), (stone, false)] {
        let mut occ = PlateOccupancy::default();
        let mut entities = nobody_on_it();
        for (k, (step, heavy_count, stone_count)) in steps.iter().enumerate() {
            if let Some(edit) = edits[k] {
                edit(&mut occ, &mut entities);
            }
            let want = if heavy_row { *heavy_count } else { *stone_count };
            assert_eq!(occ.count(plate.kind, pos, &entities), want, "{step}: the set has the wrong number of counted occupants");
            let expected = weighted_or_binary_signal(plate.kind, want);
            assert_eq!(occ.signal(plate.kind, pos, &entities), expected, "{step}: fast path");
            assert_eq!(plate.compute_signal_strength(pos, &entities), expected, "{step}: the poll disagrees with the prediction");
        }
    }
}

/// The write path's job, stated as the diff a move already gives it: the one predicate answers
/// "inside before" and "outside after", so nothing new is needed to drive `enter`/`leave`.
#[test]
fn the_crossing_diff_is_the_write_paths_whole_job() {
    // The plate at `[10, 64, 10]`, its touch box moved to that cell's low corner.
    let touch = PRESSURE_PLATE_TOUCH_AABB.moved(Vec3::new(10.0, 64.0, 10.0));
    let before = at(10.4, 10.4);
    let after = at(10.4, 14.4);
    assert!(counts_on_plate(&before, touch, false));
    assert!(!counts_on_plate(&after, touch, false));
    let mut occ = PlateOccupancy::default();
    occ.enter(0);
    assert_eq!(occ.touching(), &[0]);
    occ.leave(0);
    assert!(occ.touching().is_empty());
}
