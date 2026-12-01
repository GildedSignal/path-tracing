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
