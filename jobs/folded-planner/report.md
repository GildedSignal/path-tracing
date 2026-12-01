# Takeoff join and Spiral checkpoint 1

The starting point is local `main` at `ee0a4a6e`. The takeoff join runs between known-word proposals and the old defect search. It takes exact approach states, uses the law at each contact, and supplies a witnessed candidate to the existing route certifier. It looks for one jump and its optional rebound. Its sampled points do not certify an interval. A floor touch and a settled arrival have different predicates. A brake can finish the latter.

| Witness | Result |
|---|---|
| Isolated model of a run-up, slime contact, rebound and stone landing | 39 T for a top-face touch, 41 T to settle. Exact state bits agree at each word end. The joint work is 12,941 and 13,151 law ticks respectively. Both avoid route-wide learning. |
| Copied Spiral, top-face target | 85 proposed moves, all positions accepted exactly by the server packet handler. The checkpoint plate stayed off. |
| Copied Spiral, settled target | 87 proposed moves, all positions accepted exactly by the server packet handler. Plate powered at move 86 and respawn moved to checkpoint 1. The local join supplied no witness for this multi-joint stage. The existing search supplied the sentence in 10,290 learn ticks. |
| Native control run on copied Spiral | Leaves the start, replans on a motion packet and stops short with the checkpoint off. The cause of the packet and the first state divergence remain open. |

The packet witness feeds positions to the server. The native control run is the movement gate. Its client is closed. Raw evidence is under `D:/path-tracing-evidence/folded-planner` in `packet-witness`, `settled-packet-witness` and `rig/clients/bot/no-jit.log`. The settled control script for the witness is in `settled-stage/settled.tsv`. Build the Rust planner with `PATHTRACING_MC_VERSION=26.3` and use the upgraded fixture for the existing track suites.

## Normal controls on the inactive desktop

The runner distinguishes a velocity change from a packet that leaves the velocity identical. The 26.3 jar applies the motion at the existing `Entity.lerpMotion` hook. Hop capture records both sides of a real change. The bot builds on 26.2 and 26.3.

- **Slime fixture.** On the copied world, the bot starts at `[398.5, 101, 0.5]` and executes 40 control inputs in the accepted plan for a settled goal on `[409, 100, 0]`. The server sees it settle on the far platform at `[409.21458843499494, 101, 0.5]`, on the ground with 20 health and zero horizontal velocity. A placement at x = 500 hits the map's 1,000-block world border. The fixture is placed inside the border for this flight.
- **Spiral checkpoint.** The native bot still stops short. The first captured motion packet during the active plan follows 48 applied inputs, at approximately `(-8.55167, 57.17676, -47.71743)`. It changes velocity from `(-0.29604, -0.15234, -0.05133)` to `(-0.04279, -0.37392, -0.01874)`. A health update precedes it. The observed client hurt cooldown is 19 and the projected last raw hit is 1. A later stream at rest changes only Y from `-0.0784000015258789` to `-0.0783739241897089`. Treat these as distinct observations. The damage source and server-side origin of the larger velocity change remain open.

The input desktop stays unchanged during both runs. The isolated client and server are stopped at the end. Raw evidence is `private-rebound-result.txt`, `private-flight.log` and `private-flight/hops-bot-34804.tsv` under the same evidence directory.

## Spiral lava approaches

The isolated 26.3 rig starts on the powder at `(-20.459855608613214, 90, -36.564619576337286)`. This position comes from a control flight from the preceding sand block. It reconstructs a start consistent with the play-session log. The log from play supplies the two clicked faces and the deaths.

- **`(-24,89,-26) up`** is a powder platform next to lava. The live bot lands at `(-24.1241215154781, 90, -25.59279480315247)` with 20 health and no fire. The native packet's replay gives that exact position at input 47. The old settle accepts input 48 with residual horizontal velocity `(-0.0601169049, 0.0373786666)`. The replay with released controls loses support at input 51 and enters lava at 52. The server follows it below the platform and records lava death. The causal error is ending the sentence before the drift is spent.
- **`(-23,88,-25) up`** is red sand with lava in the cell above. The law already predicts lava contact along a proposed sentence. Tightening the brake alone still leaves a 75-input proposal terminating in lava. The isolated rig flies that proposal, replans on motion after 39 applied controls and dies.
- **Brake in the law.** The same horizontal snap comparison decides when the law clears residual motion, the end of the brake, and geometric settlement. The stationary-contact check uses one released-controls law step at a candidate arrival. It clears the hurt window for the probe so a repeated hit cannot hide under cooldown. Prior damage and residual burn stay in the actual arrival state. Route caching distinguishes goal face and settlement intent. The client can record a native flight during playback.
- **A second deviation before input 1.** In the powder flight with the brake and stationary contact changes, the native plan sends movement that is visible in `powder-hold.jsonl` starting at recording row 12. For 26 rows the body stays exactly at the starting position and `LocalPlayer` never runs movement. The 26.3 jar's `LocalPlayer.tick` returns when `hasClientLoaded` is false. The runner waits on that same boundary before planning or spending controls.
- **Final powder flight.** The server sees `(-24.298834533267282, 90, -25.484123876065393)`, grounded, 20 health, without fire. The bot applies 55 inputs, then holds that position with no movement keys. The earlier 53-input proposal is discarded before playback as the observed support changes. On the lava-covered goal, it refuses with `NeedsJoints` and spends no controls. The bot remains at the starting position and full health.

Raw evidence is in `D:/path-tracing-evidence/folded-planner/lava-20261130T160512Z`. `baseline-server.txt`, `changed-server.txt` and `loaded-flight.txt` contain server observations. The matching captures have client PIDs 33164, 37612, 4620 and 32952. The baseline law replays use the same terrain with vanilla-only metadata to isolate movement and contact, so health past lava entry does not reproduce the map's datapack resource timeline. The final control traces are `powder-loaded.jsonl` and `buried-loaded.jsonl` in the bot's recordings. Both bot jars build. The 26.3 planner and resident library suites pass all 18 tests.

## Checkpoint 1 follow-up

The load fix lets the recorder capture a fresh flight from settled at `(0.5,52,-48.5)` on the copied map. The accepted sentence has 94 inputs. A motion packet arrives after 67 applied inputs. The first observed damage is a loss of one health at `(-11.264428756290469, 58.9375, -42.90965456395655)`. The bot replans and stops at `(-11.354614394139364,58.9375,-42.92206308434144)` with 19 health. No second sentence runs within the trial, and the server respawn remains at the start. The checkpoint plate is off at the final sample. The source of the health and motion change is open.

The evidence is in the same rig under `checkpoint-flight.txt`, `capture/hops-bot-33016.tsv` and `clients/bot/pathtracing/recordings/checkpoint-settled.jsonl`. The isolated client and server are stopped after the capture.

## What breaks the checkpoint sentence

The earlier client control recording matches the law's position and velocity through applied input 67, when `core::step` requests cactus contact. The game debits one health point at that event. A separate 26.3 flight with Fabric's server damage callbacks confirms `cactus` and shows identical server velocity immediately before and after the hit. The jar includes cactus in `no_knockback`. It can still mark the player for a velocity update on an accepted hit.

The runner's cancellation callback used to clear the active goal while attempting to resubmit it. Keeping the goal makes replanning issue a new request. An answer overtaken by a new observation is resubmitted from the latest state. A plate flight with the old six-interruption limit executes recoveries up to the last cactus and then stops. The runner now continues at a new interrupted state. It stops on a repeat of the same event, body state, world law revision and inventory revision within the command. The terminal contact probe applies the law's emitted damage request before calling a place settled.

With the goal retained, three repeat commands from the successive resting states complete the passage at 20 health. The map sets respawn to `[-17,59,-39]`. One command with separate playback retries reaches the checkpoint's support block at `(-16.857909524456765,59,-39.264644574206635)` with 20 health. The body overlaps the block face and misses the inset plate volume. Respawn stays at the start. Clicking the plate now requests its activation set using the same volume and signal evaluator as the law.

Evidence in `D:/path-tracing-evidence/folded-planner/checkpoint-20261201T104201Z` includes `server-prior.out`, `retry-flight.txt`, `single-flight.txt` and the matching control recordings in `clients/bot/pathtracing/recordings`. The damage probe is a diagnostic mod on the isolated server. The game map runs its original datapacks.

With the pressure-plate goal and state-based restart, one `goto -17 59 -39 up` from the first-passage start applies 92 controls at 20 health. The bot finishes at `(-16.464528181952225,59,-38.861199688179305)`. The plate powers and the map sets respawn to `[-17,59,-39]`. The preceding 91-input proposal never plays because its start observation changes. The accepted sentence needs no motion replan in this run.

A separate request to settle on the cactus from the original resting position returns `NeedsJoints`. The server still observes cactus contacts at that spot. The request ceases to count an already damaging position as arrival. A recovery word from that position stays open.

The final witnesses are `effect-recovery-flight.txt`, `terminal-contact-flight.txt`, `capture/hops-bot-9724.tsv` and the `effect-recovery-checkpoint` and `cactus-terminal` control recordings in the same rig. The 26.3 native build passes the 23 existing planner, resident, face and far-field checks. The Java mod builds on 26.2 and 26.3. The rig shuts down after saving the witnesses.

## Witnessed joints and a live edit

The normal solve entry can rejoin an edit-free certified sentence at a word boundary. It uses the body state, kit, rules and remaining world reads. Invalidation retains the part after the last word that used a changed answer. A different body at the same position can reuse the generator arguments after a new certification. Sentences with world writes keep restoration obligations across the whole sentence.

On the copied Spiral terrain, replaying the checkpoint request from the baseline's captured body produced 12 words and 93 inputs. Removing the starting support invalidated the whole opening. Starting at the sixth word's exact outgoing body, the same planner reused the remaining six words and 47 inputs with zero certification ticks. Rebasing the start tick left the ending body unchanged. Reducing the incoming health by one point gave the same 47-input suffix after 55 law ticks of certification, including the damage probe. Removing the suffix's landing support then invalidated the cached witness.

On the private 26.3 server, the unedited checkpoint request reached the acknowledged respawn `[-17,59,-39]` at 20 health with 148 applied controls and seven motion replans. The first control arrived 8.59 s after the command reached the client and the native worker spent 9.90 s across the returned sentences. A repeat command with a stone added behind the moving bot at `[0,53,-49]` recorded one terrain-triggered replan, nine motion replans, 157 applied controls and the same respawn at 20 health. Its first control arrived after 0.64 s and its returned sentences spent 1.91 s in the worker. The second flight shares the process and differs in terrain and the observed body. The two flights measure the pass and interrupt behavior. That timing difference has several causes.

The two clients run on separate inactive desktops in sequence. The raw traces are in `D:/path-tracing-evidence/folded-planner/relation-flights`. The joint witness is `checkpoint-relations.txt` with its Rust driver. The live edit is in `checkpoint-edit-flight.txt`. The hop trace `capture/hops-bot-7944.tsv` contains both command runs and timing markers. Live replans can start between recorded joints. The replay verifies exact suffix reuse independently of the live completions.

## Supersession and retarget

A flat-strip command exposed a world change while the native worker was still planning. Before the retry change it returned a refusal and the bot stayed at its start. The worker now reports supersession separately and stops obsolete work when the solve yields. The runner issues the same goal from a fresh observation. On a copied flat strip an edit at `[420,125,2]` produced one superseded answer and the bot then moved toward its original target. Retargeting reversed the motion. One run uses a stone-face target whose final server position is near the edge. A second retarget uses a pressure-plate effect as its judge. That flight travels east, accepts a westward retarget during playback, lands on the requested plate and powers it while holding zero horizontal velocity.

The final build returns to Spiral checkpoint 1 in 92 applied controls with 20 health, no motion replan and the map's respawn acknowledgement. It takes 8.45 s to the first applied input and 8.33 s inside the worker for the two returned sentences. The traces are `current-retarget-flight.txt`, `current-retarget-plate.txt`, `release-checkpoint-flight.txt` and `capture/hops-bot-26100.tsv`. The isolated client and server shut down after capture. The 23 release checks for the planner, resident, face and far field pass on the 26.3 build.

The generated flat checks use the same Rust solve entry. The 800-block line uses three counted words, 2,248 T and 248.40 µs with 15 ticks of gait preparation. The million-block line on that store uses three counted words, 2,806,325 T and 11.00 µs with zero preparation ticks. Tick replay matches the word ends and first goal touch on both. These are planner measurements on generated terrain. Resident input expansion and world ingestion are outside that measurement. The release timing suite passes with 60 queries per series and medians of 11.95 µs for new standing goals, 12.40 µs for new moving goals and 4.90 µs for repeated goals. The traces are `straight-scale.txt` and `real-time.txt`.

## Joining successive contacts

The takeoff producer carries each complete law state from contact to contact. It can reuse a bearing across consecutive landings. When an immediate takeoff fails to advance the passage, it varies the next run-up phase while the current support holds. Each trial at that joint keeps the preceding witness. One natural launch can open a new bearing without branching at every landing. A remaining open joint goes through the existing planner. The full planner uses its existing far field for active targets when needed.

The cold replay series grows a strip of pads beyond a slime rebound. Each row also runs with a translated 90° rotation and with wider terrain including irrelevant stone. All 15 runs are represented. The main table uses the narrow, unrotated strip. The counter includes planning and certification law ticks and excludes ingestion and playback. The reference is `f32679d0`.

| Pads | Reference result and law ticks | Contact passage result and law ticks |
|---:|---|---|
| 1 | 47 T, 13,798 | 47 T, 19,009 |
| 2 | Open, 21,859 | 59 T, 21,082 |
| 4 | Open, 21,853 | Open, 49,814 |
| 8 | Open, 21,855 | Open, 47,801 |
| 16 | Open, 21,850 | 217 T, 51,593 |

The successful rows use zero Phase B learning ticks. All three variants in each row agree on completion, T when complete, and joint-generator law ticks. The wider and rotated failures differ in Phase B work by up to 13 ticks. For 16 pads, the wider snapshot takes 2.16 ms to ingest instead of 0.40 ms, with identical planner law work. The sixteen-pad witness has 19 words and uses a far field. The first-move bound on the existing alternating long parkour still passes. The four- and eight-pad targets remain open even though the same geometry admits a longer passage. The phase variation solves some next contacts and leaves arrivals requiring an earlier phase or another bearing unresolved.

The replay driver and traces are `contact-scale.rs`, `contact-scale.txt` and `contact-scale-baseline.txt` under `D:/path-tracing-evidence/folded-planner/joint-flights`. The inputs are replayed through the law to the first accepted arrival. The copied 26.3 server additionally judges the isolated courses with a powered finish plate and a settled body.

The two-pad strip and its rotated copy each power the finish plate. The final build also powers the sixteen-pad plate in Survival with 20 health, zero horizontal velocity and 217 applied controls. Its first input comes after 5.80 s in this run. The server and bot run on a private rig and an inactive desktop. The private server permits flight to avoid a disconnect while the interpreted client loads a distant test spawn. The bot uses ordinary movement controls. Initial fixture commands issued before the bot landed or its support refreshed are recorded separately from the settled-start witnesses.

The copied Spiral acknowledges checkpoint 1 in 92 controls at full health. The map then has the bot in Survival with an empty inventory. The movement producer is now available with that kit, and the kit's other verbs can compete under a movement witness's upper T. The next settled-face target at `[-32,62,-38]` remains open. Live work goes from zero join ticks with the kit gate to 370 join ticks with the producer available, followed by 303,614 Phase B ticks. The bot spends no controls on that request and remains on the checkpoint. Replay from the captured body also returns an open joint. The raw traces are `live-courses-landed.txt`, `live-spiral-final.txt`, `live-survival-final.txt`, `spiral-survival.txt` and `capture/hops-bot-34160.tsv`. The 23 Java 26.3 release checks and the nine Java 26.2 transfer and kit checks pass. The private rig shuts down after capture.

## Capability boundary

Neon's [handoff](../../archive/turns/2026-12-01-neon-handoff.md) supplies the recipe, resource, source and risk side through `engine/hyper`. Its spatial boundary takes `KitSummary` and returns `DollBracket` with lower T, p50, p95, ruin veto, log survival and structured fragility. Planner citations of observed source availability must include remaining uses when a trade supplies an effect. Covered movement witnesses supply evidence for the spatial bracket. Unresolved geometry or unsampled risk stays open. The handoff's planner work starts at the word's identity and causal premises. The fixed terrain signature is still in the atomic identity, and compounds still keep their ordered children and click context. The crate exists in the primary checkout and is outside this branch's Git history.

## Reference speed and the range problem

The matched comparison pins `f32679d0` and `6ae9dfc7`, uses the same saved Java 26.2 terrain, the track clock after departure, a fresh store per route and the bare movement entry point. The tick export replays through the law. Thirteen tracks complete in both builds. Ten tie and the following three improve.

| Track | Before | Contact build | Julien |
|---|---:|---:|---:|
| `butoonpressureplates` | 74 | 72 | 71 |
| `carpetwater` | 109 | 90 | 85 |
| `mangrovejumpeasy` | 57 | 43 | 45 |

Four tracks return open joints in both builds. The saved world is missing required chunks for `birchparkourmedium`, the three straight tracks and `hardtrack`. The table leaves those unscored. Planning wall times come from a single pass on each build. The backed claim is on movement ticks. The driver and per-track exports are in `D:/path-tracing-evidence/folded-planner/reference-comparison`.

The play client log shows two cactus-area attempts with ten and eight motion interruptions. The first ends with a missing continuation. The log lacks aligned before-and-after body states for each contact. The earlier damage callback witness constrains the damage event. Collision can separately clip velocity, so the first disagreeing contact still needs a paired body trace. The live lily-pad slowdown likewise needs matched flights. The `carpetwater` tick improvement is for its own saved track.

The longer live request toward `[-30,72,37]` opens Phase B inside received terrain, consumes 97,805 search ticks and finds no sentence. This is separate from the resident's range gate for an unobserved destination. The observation path removes the entry rejection. The same goal survives a witnessed moving prefix with a safe stop. A receipt for the demanded section resumes from the actual body. Other terrain receipts leave the observation need alone.

On the isolated Java 26.3 strip, one command starts at `[70.5,141,0.5]` and targets the pressure plate at `[400,141,0]`, beyond the bot's initial view. The first attempt applies 428 controls and stops near x = 219 with its next section received. The request at rest has the standing pose and released shift, with the old crouch flag still set. That flag formerly suppressed the next counted word. The law computes crouching from the shift flag and clearance before movement. The entry guard uses the observed pose and shift flag, and the worldtube and stopped end still require witnesses.

The final flight retains one command across two observation stops. The demands name `[224,141,0]` and `[368,141,0]`. The bot powers the originally requested plate and holds at `[399.8963417529819,141,0.3445315370313094]` with 20 health and zero horizontal velocity. First input is 55 ms after command receipt, and the bot applies 963 controls. The server samples span 1,049 game ticks through the second settled observation. The flight judge is the powered plate. The traces `live-far.txt`, `live-far-final.txt`, `capture/hops-bot-40384.tsv` and `capture/hops-bot-41684.tsv` are under `D:/path-tracing-evidence/folded-planner/far-flights`. The rig uses a copied world and shuts down after capture.

The covered approach and brake still replay for certification and control expansion. Already observed complex routes still use the fixed-window far field and Phase B. New sections still invalidate the existing far field cache globally. The distant strip isolates observation and resumption. It leaves the scale of site composition on complex terrain open.

The 24 Java 26.3 native, planner, face and far-field release checks pass. The native range check uses the standing body with the stale crouch flag captured at the handoff.
