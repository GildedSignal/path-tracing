# The scheduler and the generators: what ES teaches the port (a proposal)

Read: ES `docs/PRINCIPLES.md`, `representation.md`, `fermi.md`, `HANDOFF.md`, `crates/space/src/events/`
(calendar, clock, edge); the law's `basis/` and `certificate.rs`; the 26.2 jar where named. Julien decides.

## The scheduler: what is already right, and the one place that polls

ES's calendar rules, as they bear on the port:

1. **One slot per body or machine**, an indexed heap re-predicted in place, never stale
   (`events/calendar.rs`). The law's `Wheel` has it: one handle per `(machine, cell)` for life.
2. **The order is a law.** The jar drains `(triggerTick, priority, subTickOrder)` with one level-wide
   counter; the law's key `[root tick, priority, id, kind]` uses that counter as `id`
   (`sim.rs::schedule_turn`). Same-tick causes run in the jar's order.
3. **An event's time comes from the generator,** the first crossing, never from polling
   (`events/edge.rs::next_exit`: bisection over a stretch where the crossing test flips once).
4. **Two orders, identical bits:** sparse (events) where interactions are rare, dense (lockstep)
   where they are frequent, chosen by a dimensionless rate (interactions per body per tick).
5. **One queue ordered by slack is also the allocator;** idle time computes ahead.
6. **Class-major, then id-derived:** ES's schedule fell from 172 to 4.4 B a body at 10⁶ by keying
   classes, not bodies; its open target is 0 B a body (the next event derived from the id). That
   part of ES is unfinished, and the port needs it for 10⁹.

**The one place the law still polls:** `SimWorld::step_tick` visits every falling block, boat, pearl
and living body every tick (`tick_falling_blocks`, `tick_boats`, `tick_pearls`,
`tick_living_and_crowd_push`). In ES terms each of them should hold one entry whose time is its
next contact, and cost nothing in between. Mojang's entity loop is ordered (the list order), and
the order is observable only where bodies meet (pushes, cramming): that is the dense order's job,
inside a footprint; everywhere else the sparse order holds.

**A caution ES does not face:** Minecraft's causality is not bounded by distance within a tick.
A neighbour-update chain, a piston line or redstone can carry an effect across many cells in one
tick (the jar caps a chain at a million updates). A light cone over cells per tick is a bound for
bodies (their top speed), not for block updates; those are partitioned by their update graph's
footprints, certified like any other entry.

## The generators: two shapes under everything

Reading `basis/` against the jar, the law's temporal and spatial rules are two algebraic shapes
and one geometric one. Naming them is what lets ten silos become one mechanism each.

### 1. Affine maps, composed and jumped: `x ← A·x + b`

The same recurrence in four rings:

| Ring | What runs on it | Jump ahead |
|---|---|---|
| integers, saturating (`clock`) | timers, cooldowns, crossings, repair costs | closed form (already: `next_wake`, `Rate::first_count`) |
| ℤ/2⁴⁸ (`LegacyRandomSource`, every entity's own random) | mob AI rolls, item scatter, anvil chipping | `(a, c)ᵏ` by squaring: O(log k) |
| GF(2)¹²⁸ (Xoroshiro, world generation) | worldgen, some level draws | jump polynomials: O(log k) |
| IEEE doubles (`body`) | every free body's velocity and position | see below: tables plus binade events |

What follows, by consequence:

- **Randomness becomes a generator, not a recording.** The branch calls spawning "a recording, not
  a derivation" because the level seeds from `nanoTime`. Nature now seeds from a counter
  (`oracles/nature/RandomSupport.java`) and the trace prints each entity's seed: the seed is an
  input, like a position, and every draw after it is derived. The law's mob holds recorded draws
  ("a record that runs out is a refusal"); it should hold the LCG.
- **An idle mob is a gait over its random.** While nothing is perceived, an idle mob's AI consumes a
  fixed number of draws per tick, so its state after `k` ticks is the LCG jumped `m·k` steps, and its
  next decision (a stroll's `nextInt(n) == 0`) is a first passage over that sequence. An idle mob
  then costs one entry and nothing per tick. Idle mobs are the population at 10⁹.
- **A free body's velocity is a universal table.** Airborne in one medium, the velocity recurrence
  never reads the position, so from rest it is the same sequence for every body of a row. Measured
  here in doubles: the falling block's and the item's `vy` reaches its exact fixed point
  (−1.9600019073504373) after 1,621 ticks; a living body's (−3.9200038147008747) after 1,621; a
  throwable's (−2.9700028610256366) after 3,226. One table per row (about 13 KB) holds every fall
  in the world; after the fixed point the step is a constant.
- **Position is the running sum, and its rounding is the event.** `y ← y + v` rounds to the ulp of
  `y`'s binade, so a constant step is a constant increment except at ties, which depend on parity:
  the planner already skips this exactly (`events.rs::advance_cycles`, the mantissa/parity cycle).
  Bodies, items, arrows and the bot are one mechanism: O(binade crossings + contacts) per body, not
  O(ticks).

### 2. Tropical closures: `x = max(x₀, max over neighbours (x − cost))`, and `min, +` for time

| Field | Semiring | Today |
|---|---|---|
| fluid amount (`getNewLiquid`: neighbours' amount − drop-off) | (max, +) | a module |
| redstone wire power (15 − distance along the wire) | (max, +) | a module |
| block and sky light (emitted, neighbours − 1 − opacity) | (max, +) | a module |
| the flow's direction (`getSlopeDistance`: nearest drop within 4) | (min, +) | a module |
| arrival times: fluid fronts every 5 ticks (lava 30), repeater delays | (min, +) on delays | a module each |
| the planner's T-to-go field, labels, light cones | (min, +) | the planner |

The steady state of each is one closure, and its timing a shortest path over the delays: a fluid
front reaches a cell at `5 · d` ticks, `d` its (min, +) distance, with a 4-deep slope rule choosing
the direction. One closure engine, the same one the planner's field uses (`detail/learning.md`),
fed different cost tables, replaces several silos. Where the jar's update order makes a result
order-dependent (a wire's update quirks, a flow tie), that is a scar named in the row, judged by
nature.

### 3. Geometry: the box sweep and the presence query

`sweep` (an axis-ordered AABB through boxes) and the `16³` section with `4³` masks are the third
generator: the first contact of a trajectory is one presence query over its worldtube, then a
bisection on the body's monotone stretch (ES's `next_exit`). With the velocity table above, a
falling block's landing tick is a column query and a table lookup: no tick in between.

## What this proposes, in order

1. **Bodies event-driven:** a free body is one `Wheel` entry, its next contact found by the
   presence query and the row's velocity table; the dense order only where footprints meet. Judged
   by nature (the gravity and body families) before and after, with wake-ups counted.
2. **The random as a generator:** the jar's LCG and Xoroshiro in the law with jump-ahead; the
   mob's draws from its seed (nature prints it); the idle mob as a gait over its random.
3. **One tropical closure engine** for fluid amounts, wire power and light, cost tables per
   mechanism, order scars named and judged.
4. **The id-derived calendar** (ES's unfinished 0-byte schedule) when bodies reach 10⁶ resident.

Each is a fold with a measurable before and after: lines, wake-ups per tick, and nature's verdicts.
