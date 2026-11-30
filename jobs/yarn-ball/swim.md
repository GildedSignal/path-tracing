# Water is a mode — the law's travel row and the field's mode loop

Lane `w14/swim`, branch `w14/swim`, base `18a415d9`. The part: make water a mode instead of raw
learning — give the law its water-travel hook and the field its mode loop, so a body in a medium
settles onto a gait and reads `(word, phase, count)` like a walk.

## What changed

- **The law reports one travel row in every medium.** `World::observe_air_travel` becomes
  `observe_travel(forward, drag, stuck)`: the move takes `stuck · (v + forward)` and the tick
  leaves `drag · (v + forward)`. `travel_fluid` fires it for water and for lava, as `travel_air`
  already did for air, and `stuck` carries the multiplier a block's `entityInside` puts on the
  body, with no drag — a stuck body's move takes its speed away before the drag runs. The hook is
  renamed because a hook named for air that water must also fire is how water came to be missed.
- **The field's mode loop** (`plan::store`). A mode's box is cut from the body's own cell: the
  support it stands on and the two cells above it, wet or stuck as the law reads them. `Gait`
  closes a cycle on a landing *or*, with no floor under it, on the motion's repeat — the tick a
  contraction returns to its own vertical state — and its rows hold at any height. `Gait` carries
  `floor` and the level test; `GeneratorStore::mode` takes the fastest level gait among the
  programs the body may run (`SPRINT_JUMP`, `SPRINT`, `WALK` when food allows sprinting). The
  crossing's displacement scales by the row's `stuck`, and a mode with no floor holds its depth
  instead of landing on a floor it has not got.
- **The label carries the eyes where their cell is wet or stuck** (`codec::bare_legs_label`, one
  optional class). A dry cell's label is byte for byte what it was, so every existing label,
  witness and row stands.
- **The zone check for a corridor in another class** (`plan::source::uniform_corridor`): when the
  body's own column already answers its label, each column of the worldtube must answer alike
  instead of answering like the generator's base. Without it a corridor through water is one
  exception per cell and water can never be a zone.
- **`try_tail_extend` stops assuming the floor a gait was learned on**: the body's own mode
  finishes the way and the corridor query is what refuses a way it cannot certify.
- The `in_water`/`in_lava` short-circuit that forced every wet state into the raw defect is gone.
- `engine/plan/tests/water_mode.rs`: the gate, three tests, judged by the law.

## Measured

On this machine, `CARGO_TARGET_DIR=/d/path-tracing-target/w14-swim`, bare legs, a flat stone
world with one strip through it, `plan::solve` per case:

| Case | `18a415d9` (before) | `w14/swim` |
|---|---|---|
| plain stone, goal 24 across | T 105, one word `30:105t`, **1.2 ms** | T 105, one word `30:105t`, **1.1 ms** — identical |
| water 1 deep × 6 | **`NeedsJoints`**, 117,603 learn ticks, 12.2 s | still `NeedsJoints` (the entry; see below) |
| water 2 deep × 6 | **`NeedsJoints`**, 117,603 learn ticks, 12.6 s | still `NeedsJoints` |
| water 3 deep × 10 | **`NeedsJoints`**, 132,054 learn ticks, 15.3 s | still `NeedsJoints` |
| powder-snow floor × 6 | T 144, 103,480 learn ticks, 9.9 s | T 139, still a defect, 10.4 s |
| a body **in** 4-deep water, goal 8 across | forced to the raw defect | **T 37, one zone `27:37t`, 0.9 ms**, stages `Extend, Cut, Compose` |
| a body **in** a powder-snow field, goal 12 across | forced to the raw defect | **T 107, zone `27:1t, 27:105t, 27:1t`, 0.16 s** |

The zone's tick count is not the model's claim: the test replays the plan's own keys through
`law::try_tick` on the same snapshot and asserts the goal is touched on exactly the tick the plan
says (`by_law == T`). The law's steady rates, from the learned gait's own row:

- swim, sprinting in water at least two deep: **0.19600 b/t, 5.10 ticks per block** — the number
  the map already carried;
- sunk in powder snow, sprinting: **105 ticks over 12 cells = 8.75 ticks per block** against the
  map's 8.72 (the map's figure is the strip's steady rate, mine includes its two ends).

Law suites: `cargo test --no-fail-fast -p law` — **43 targets, every one green**. `-p plan`:
32 of 33 green; the one red is `deviation::solve_scripts_reach_the_saved_track_finish`,
`MissingChunk { x: 18, z: -31 }`, which `map/now.md` item 4 already records as red on the base.
`-p mind -p pathtracing_native -p world -p build -p gpu`: green but for
`world::blocks::julien_tracks_load`, red with `MissingChunk { x: 2, z: -1 }` — checked on
`18a415d9` itself under `git stash`, the same failure, so it is a fixture gap and not this lane's.

## What I refused, and why

- **I refused to raise the learning cap.** The water strips spend 117k–132k raw ticks and the caps
  in `solve_defect` are the thing that would "fix" them in a minute. The failure is not a budget:
  measured on the 1-deep strip, the arena pushes 4,408 nodes and **never once pops a node past
  x = 5.70** of a six-wide trench — the body bobs at the water's surface (`underwater 0`, so the
  swim flag never engages), the field prices that bob 1.16 ticks *better* than sinking
  (`q y 65.80 d 81.4` against `q y 65.00 d 84.2`), and the search spends its budget on the
  surface. That is a mispriced field and a mode change treated as terrain, not a cap.
- **I refused a second corridor query.** My first cut of `uniform_corridor` was per column, with a
  `legs_bytes` per cell of the box. It is now one query per column *label* plus one reference row
  of the cells above the eyes; a zone is still found by one corridor query.
- **I refused to make `Legs::of` read the mode.** The field's price is one gait for the whole
  window, so a wet cell is still priced as dry stone — a lower bound, admissible, and unchanged
  from the base. Pricing per class is what the previous attempt at this (`wt/bench-dig`'s
  `2e6a40f3`) did, and it cost two BlockStep tasks at the time. The right fix is the one below,
  and pricing the field is not it.
- **I refused to keep a probe binary.** The strip/pool harness that produced the table above was
  scratch; what survives is the three-test gate in `plan/tests/water_mode.rs`, which measures the
  same two zones with no committed probe.
- **I refused to weaken the stone pin.** The stone plan is asserted at T 105 and one sprint-jump
  word, which is exactly what `18a415d9` printed before the change; the only difference anywhere
  near it is the `Stage::Learn` tick count (15 → 23), because the mode loop learns three programs
  where one was learned before, and that is a thinking measurement, not a plan.
- **I did not push, and did not touch `main`.**

## What is next

1. **The change of mode is a joint, and it has no word.** A body reaching water from dry land is
   the whole of the BlockStep water and swamp gap: five tasks (`desert-100-ne`, `swamp-50-se`,
   `swamp-100-sw`, `swamp-100-se`, `icemountain-100-se`) sit on it, and the desert-100-ne and
   swamp failures are a *single* exception at the water's edge. The mechanism the map already
   names: a joint learned once by its `DefectSig`, kept as a `Word` — a transition whose exit
   class is the medium's and whose entry class is the bank's. The witness is the raw tick that
   turns `in_water` true; what is missing is the store's proposal for it, not a search.
2. **The field's price per cell.** `Legs::of` gives one gait for the window. A swimmer's field
   should price a wet cell at the swim's rate and, more urgently, should not prefer the surface to
   the depth it must sink through to swim. That is `Legs::learn` per class — the mechanism the
   previous lane built and this one refused to re-land blind.
3. **Powder snow's exit.** The sink is a zone; leaving it is not (bare legs get no rise there).
   The map's answer is a kit (boots, a bucket, a pearl), so the joint in (1) is where it lands.
4. **The law's lava row** is reported and unwitnessed: no test drives a body swimming in lava to
   its gait. It is one row away from the swim's.
