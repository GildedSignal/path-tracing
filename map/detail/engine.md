# The engine

This file covers what the engine is for, the contract it keeps, and how Emergent Space's engine rules map onto it. It holds current truth only; history lives in git.

## Why there is an engine

"run minecraft literally but 100x faster to predict the future … we don't care about textures … and we don't care about what's outside the light cone." (S6) "i want to rewrite the engine to run faster because it'll be simpler and therefore can could explore it" (X6).

The planner has to know what the bot's inputs will do, far faster than the game's 20 ticks a second, and exactly wherever a decision depends on it. That is all the engine is.

**Speed.** The law costs about 0.6–0.95 µs per player tick on one core of the 7800X3D: median 590–940 ns across walking, sprint-jumping, under a ceiling and bumpy ground (regenerate with `cargo run --release --bin bench` from `engine/`). That's about 5×10⁴ real time, bit-identical, against a Fermi floor of about 0.1–0.3 µs. Choosing what to simulate stays the larger lever.

## The law ([architecture.md](../architecture.md) section 1)

- **Nature and the judge** are the selected Mojang jar and the server. **The law** reproduces them (S46) at three grains: tick, word and medium ([representation.md](representation.md)).
- **The judge is the game itself.** The bot's client runs Mojang's code with no game-logic mods: Lithium and C2ME are removed from it and from the server. The other performance mods stay, because they only render, cache or network.
- **Seal only what can't be corrected (SR-71).** The law may be loose where the server corrects for free (walking across a field; a cow treated as the cone of where it might be). It must be bit-exact, behind frozen gates, where nothing can correct it afterwards (narrow words: a gap at the jump limit, a clutch).

## How the law grows (S46)

The port covers everything the bot can interact with, and everything that can interact with the bot. Rendering, sound and textures are out. Rather than mirroring Mojang's class hierarchy file-by-file, **the law is organized as a small basis of composable, parameterized generators plus data tables and thin Mojang scars**:

1. **The generator basis (`engine/law`):** ~5–6 core kernels in `engine/law/src/basis/` (`body`, `sweep`, `ray`, `clock`, `cell` on a class-major event calendar, `contact`) parameterize almost every entity, item, projectile, fluid, and block tick; true non-affine mechanisms (`elytra` trig/drag, `piston` push graphs, `PortalForcer`) stay clean separate kernels. Each generator exposes two faces: `k = 1` tick (the bit-exact oracle at contacts) and `k = Δt` to the next exit event (the time-skipping **word**).
2. **Data tables & GLM lanes:** `law::basis::cell` holds block properties (the world crate's generated tables plus `rules.tsv`), and `mob::KINDS` holds the mob kinds' numbers as `tests/data/mob_kinds.tsv`, which `ModelTable --mob-kinds` writes from the jar and `mob.rs` reads at compile time; GLM lanes extract **parameter rows, Mojang quirks/scars, `server-26.2.jar` bit-witness TSVs, and short `lab/wiki/` pages** instead of standalone per-class Rust silos. Compression merges and deletions are proven lossless against the full jar witness suite (`tests/jar.rs`), replays, and `bench`.
3. **Deviations.** Inside the server, every prediction of a server-owned outcome is compared with what the server did. Each mismatch becomes an anomaly with a minimal witness, then a law delta and a regression test.
4. **Demand.** A new word or missing flight capability pulls only the parameter row or scar it needs.

Deviations only catch the law's false positives. A law that wrongly says "impossible" never shows up, because the planner never tries it. So the ground layer is checked against the jar directly, and R&D runs candidate words on a sandbox copy of the server.
- **Arithmetic copies Java exactly** (never a fused multiply-add; [architecture.md](../architecture.md) section 1).

Exactness classes:

| Class | What | Judged against |
|---|---|---|
| bit-exact | player movement and collision: position, velocity, on-ground, flags, tick by tick | the bot client's own simulation (recorder) |
| server-exact | health, food, saturation, exhaustion, fall damage, breaking progress | the server (read over RCON) |
| behaviour-exact | fluids, falling blocks, mobs, redstone | replays, at the resolution the decisions need |
| advisory | floats on the GPU, learned estimates, forecasts | nothing: a wrong value may only cost speed, never change T |
| server-driven | state the server computes and the client only receives: speed modifiers by attribute packet (powder-snow frost, effects), `ticksFrozen` decay (freezing runs only in `ServerLevel`); entity data the server echoes to its own player (the sprint flag, pose, the swimming flag: `ServerEntity.sendDirtyEntityData`, applied without the client's setters) | recorded per tick and read by the law as input, never simulated, because the packet's arrival tick is network timing |

There is one known exception. Elytra flight (`LivingEntity.updateFallFlyingMovement`) calls `Math.cos` and `Math.sqrt`. `Math.cos` goes through HotSpot's own implementation, so the port must reproduce it bit for bit or give it a class of its own (Phase 11).

## What it keeps and what it drops

**Keeps:**
- the bot's motion and collisions;
- block shapes and properties;
- the effects of items that change motion or the world;
- fluids, entities and circuits inside the light cone.

**Drops:**
- rendering, sound and textures;
- networking, except the bridge to the bot;
- anything outside the light cone.

## How it computes: a causal chain

The rules come from ES's engine ("compute only surprises"), mapped onto Minecraft. A surprise is an event that breaks a certificate. Cost follows surprises, never time or space: anything that can be derived when it is looked at (a cone bound, a steady speed, an arc) is derived then, not kept up to date.

| ES | Here |
|---|---|
| certificate | a word between two joints, or an entry in a site's portal table: "this crossing takes k ticks from these entry pieces, within width w", valid until a dependency changes. Its worldtube is checked once, when it is made ([vocabulary.md](vocabulary.md) section 2) |
| dependencies | the block footprint the claim read, plus the toolkit it assumed |
| event | a contact (landing, wall, ceiling), an edit (a block placed or broken, by anyone), a command (a new goal), a toolkit change |
| slack | the ticks until the bot's light cone reaches the certificate, minus the work to repair it. Least slack is renewed first |
| unit | one pure, bounded job (a local solve, a table refresh, a replay): same inputs, same bits; it can run anywhere, early, twice, or be thrown away |
| one rule at every scale | cells and regions expose one interface: border states, tables, next expiry, deadline |
| error types | bounded error is allowed; a random walk only with a correction that bounds it (re-anchoring on the observed state); secular drift is forbidden; chaotic divergence is physics, judged by statistics |
| correctness independent of allocation | the same plan and the same T whatever the thread count, GPU on or off, budget or schedule. Budgets are counted in work units, never wall-clock time, so every run replays |
| value of computation | shape only where it can change a decision; idle time computes ahead and recompresses |
| the simulation decides, heuristics schedule | a heuristic may reorder work, never remove a candidate. Pruning is deciding, so a candidate is removed only by proof: a bound from the light cone or the bracket, or dominance under the law. Learned estimates are advisory (above) |
| ruin is excluded, not priced | an irreversible loss (an item lost for good, a world change, or death where a constraint forbids it, as in a fight; otherwise death is a respawn teleport with a toll, S189, plan.md) is a barrier from the first rung, never a cost in ticks. Tokens (Phase 7) price only what can be spent and replaced |
| the player is the only wildcard | here: Julien (his commands and edits) and the bot's own execution noise. Their light cones bound where certificates can break. Mobs are precomputed as law (S20), in the behaviour-exact class; how their random choices enter is Phase 8's design |

## Local repair

"I don't want to have to recompute a whole region because one block changed" (X2):
- A block change notifies the certificates whose footprint contains that block. Each one is renewed or dropped.
- A table above it is refreshed only where one of its portal times actually moved.
- Improvements travel the same way. A new tool or a newly opened gap can lower a table entry away from the current route, so dependents of the toolkit are re-checked when it changes. "an old route can remain valid while becoming poor" is the case this covers (X2).

## Error bars with feedback

"it's also ok if we're not perfect … error bars in their head and update based on feedback" (X2):
- Each move is certified with a width: how far the entry state may be off and still reach the same future.
- The client is the only per-tick runner. At each event the executor compares the observed state with the certificate's prediction, by the deviation stream's own comparator, and re-anchors on what it observed.
- The planner re-solves locally only when a certificate breaks: the bot leaves its tube, an edit lands in a footprint, or a wildcard's cone reaches a worldtube.
- Narrow moves are where precision is spent; wide ones are never refined.

## Continuous where it helps

Between events, motion is a closed-form recurrence: velocity is a geometric series per tick, with ratio friction × 0.91 on the ground. So the engine jumps from event to event (S118: "ticks are just an execution layer that's premeditated and only breaks when the certificate does"). The ticked generator (`k = 1`) stays the oracle: a certificate is checked against it once, when it is made, and each generator gets an event form (`k = Δt`) certified bit-exact against it within binade scope (S148; `jobs/event-forms/report.md`).

**Store the generator, not the generated** (ES 6). What is stored is the recurrence and its parameters (friction, drag, jump power, a ladder's rectangle, the modifiers, scars), keyed by those parameters and shared by every place and bot that uses them. Arcs and trajectories are derived lazily when looked at, never precomputed or stored tick by tick. Differences below `aiStep`'s thresholds (9×10⁻⁶ on h², 0.003 vertically) vanish in the law itself, so states that differ only there merge.

**Guardrails learned from ES:**
- **Intern static profile, compact hot state (`shipmem` pattern):** separate invariant gear/attributes from the moving kinematic tuple (~24–32 B logical view for certified bodies and items; the player's bit-exact core, position and velocity in f64, is 48 B alone), demoting certified bots/projectiles/items between events and promoting only at contacts. Quiet traveling streams fold directly into ES `shipmem` (`Form-P` generators + `Ef` scars + `seal()` reabsorption), holding `10⁹` bots + `10⁶` scars in `4.28 MB` (`0.0045 B/bot`) offline ([es-1b-probe](../../jobs/es-1b-probe/report.md)), with the 4 tracked ES cleanups (`Enc::default()` init, `Program::hot` `u32 -> u64`, `Program::split()` `hot` safety + `rank(s)` slicing, optional `belt.rs` coupling) resolved before production linkage.
- **Class-major calendar & canonical ties:** reuse ES `calendar::Wheel` by generator class with canonical `(tick, id, kind)` tie-breaking instead of per-entity heaps, keeping sparse certificates and lockstep SIMD/GPU execution bit-identical ([ties.rs](../../engine/law/tests/ties.rs) proves it for one machine — an item at rest, every tick's bits, sparse against stepped — and [dense.rs](../../engine/law/tests/dense.rs) for a repeater chain with a lever and for one world holding that line, a bot and a cow: the dense column is the world's own `step_tick` reading `due_class_into`, the sparse column the certificate, and every tick compares every cell's state and every body's field); periodic world machines fold as `WorldGait` clocks (`0` wheel wake-ups while undisturbed; materialize only on edit shock).
- **Zero compounding approximations:** derive closed-form skips strictly within proven binade bounds (never linear-derivative jets or nearest-cell LUTs), and use quantized keys for cache lookup only — never to re-round canonical IEEE state.
- **No silent silo creep:** factor new rules onto shared generators + data tables + thin scars, proved bit-identical by jar witnesses and live flights.
- **Unified `16³` spine, reversible `WorldMut`, and observer-filterable state:** share one `16³` paletted-section + `64`-bit `4×4×4` subcell mask spine across `O(1)` uniform-box corridor queries (`law::face::advance`), thread-local reversible edit deltas + 4D `World(t)` schedule with mission-owned restoration, inverted `SpaceTimeIndex` wake-ups (waking intersecting streams, projectiles, and `WorldGait`s in `O(1)`), and pure observer light-cone extraction (`O(visible)`, `< 1 ms` worst frame, zero state mutation; [kit-edit-ledger-redteam](../../jobs/kit-edit-ledger-redteam/report.md)), with explicit `refuse!` on unmodeled rules.
- **Two-regime singularity cut for combat:** run dense contact solving on the same `k = 1` tick generator kernel strictly outside the movement word contract, leaving word certificates pure (`found / forbidden / searched / refused`); design notebook in [pvp-strategy-2026-11-22.txt](../../archive/research/pvp-strategy-2026-11-22.txt).

## The contract

**Inputs:**
- the world: region files for static worlds, the block updates the bot's client streams, and later a read-only server observer;
- the bot's observed state each tick;
- the toolkit;
- goals.

**Outputs** (S165):
- a plan of words: for each, the program, its arguments with its `count`, its stop and event predicates, the certificate with its worldtube, and its obligations. No per-tick array of inputs or positions: the client runs the words (move, strafe, jump, sneak, sprint, yaw, pitch, hotbar, use, attack);
- the predicted T, and the bracket it sits in.

**The lower bound is the kit's.** The light cone that bounds T is the least over the kit's terms: legs at their c, each wormhole as (to its mouth) + toll + (from its exit), each carried gait at its own c ([representation.md](representation.md) section 10). `Goal::C` today assumes no item, so it holds for bare legs only.

**Guarantees:**
- deterministic: the same inputs give the same plan;
- one mechanism: the same entry point and the same stages for every terrain ([learning.md](learning.md) section 0);
- anytime: the first word is emitted when its own bracket closes, within one tick of the goal arriving wherever that bracket is closed at the click; the rest is thought while the bot moves, and T counts end to end from the click's server tick (S124);
- the exactness classes above;
- the planner never runs on the game's thread.

## The machine

**Hardware:** Windows 11; Ryzen 7 7800X3D (8 cores, 16 threads); 31 GB of RAM; Radeon RX 7900 XTX.

**Compute split:**
- The float law runs on the CPU threads.
- The GPU runs through Vulkan. It takes integer min-plus over ticks (exact and associative, so it is safe there) and bitboard light cones, **in learning's batches only**: an acting query is microseconds and a GPU round trip about 100 µs, so it never sits on the acting path ([scales.md](scales.md) 4.7; S166).
- Float work on the GPU is advisory.

**Toolchain:** Rust through rustup with the GNU toolchain. There is no C++ toolset or Windows SDK on this machine. The toolchain and build output live on D:, because C: has about 10 GB free.

## Facts verified so far

These facts use the 26.2 jar witnesses. Run `javap -cp <client jar> -c -p -constants <class>` against the jar in `scripts/versions.json`. The 26.3 differences and open comparisons are in the [jar diff](../../jobs/law-26.3/diff.md).

**`LivingEntity.travelInAir`:**
- The ground friction f is the block's friction when on the ground, and 1 in the air, adjusted by `FRICTION_MODIFIER` (`clamp(1 − (1 − friction) · m)`, with m = 1 by default).
- Acceleration is `speed · 0.21600002 / f³` only when f > 0.6; otherwise it is `speed`.
- Horizontal drag is f × 0.91, adjusted by `AIR_DRAG_MODIFIER`. Vertical velocity is updated as (vy − gravity) × 0.98.

**`jumpFromGround`:**
- vy = max(`JUMP_STRENGTH` × block jump factor + jump boost, vy).
- Sprinting adds 0.2 along the yaw, through the sine table.

**`Player.getFlyingSpeed`** (acceleration in the air): 0.02, or 0.025999999 when sprinting.

**`aiStep`:**
- Horizontal velocity is zeroed when its square is below 9 × 10⁻⁶.
- Each vertical component is zeroed when below 0.003.

**Attributes:**
- movement speed 0.1 (the player's base), × 1.3 when sprinting (`ADD_MULTIPLIED_TOTAL` 0.3);
- jump strength 0.42; gravity 0.08; step height 0.6;
- safe fall distance 3; block interaction range 4.5; sneaking speed 0.3.

**Fall damage** = floor(fall power × the block's landing multiplier × the fall-damage multiplier attribute). Hay supplies a 0.2 landing multiplier. A bed halves the fall distance before fall power is calculated.

**`FoodConstants`:**
- Sprinting needs food above 6.
- Exhaustion: sprinting 0.1 per metre, a jump 0.05, a sprint-jump 0.2, each healed health point 6. Four exhaustion cost one food point.
- Regeneration: one health point every 80 ticks at food ≥ 18, or every 10 ticks when saturated.

**Blocks whose movement data differs:**
- ice, packed ice and frosted ice: friction 0.98;
- blue ice: friction 0.989;
- slime: friction 0.8;
- soul sand: speed 0.4;
- honey: speed 0.4, jump 0.5.

Every other effect is a code hook, and the hooks are one table: in `net.minecraft.world.level.block` 25 classes override `entityInside`, 9 override `fallOn` and 7 override `stepOn`, and the law answers `entityInside` and `stepOn` from one rule table where a row is a block class, its guard and the action the guard selects (`block_hooks::evaluate_entity_inside`, `evaluate_step_on`), so a new hook is a row and never an arm.

**Ender pearl:**
- thrown at 1.5 blocks per tick;
- gravity 0.03; drag 0.99 per tick (0.8 in water);
- 5 damage on landing, a 20-tick cooldown, and a random spread drawn from the server's RNG.
- At DataVersion 5023 the landing zeroes the owner's velocity.

**Derived by [Speeds.java](../../lab/numbers/Speeds.java)** (run it with `java lab/numbers/Speeds.java`). All figures are steady speeds in m/s.

Horizontal:
- walking 4.317;
- sprinting 5.612;
- sprint-jumping 7.127, or 9.734 under a 2-block ceiling;
- sprinting on ice 5.404, slower than on stone;
- sprint-jumping on ice 9.241, or 19.345 under a ceiling (blue ice: 19.903).

Vertical:
- the ladder 2.352;
- terminal fall speed 78.4.

Falls and pearls:
- A 23-block fall does 20 damage, enough to kill from full health.
- A pearl flies about 52 blocks in 59 ticks.
