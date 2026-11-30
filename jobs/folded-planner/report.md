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
