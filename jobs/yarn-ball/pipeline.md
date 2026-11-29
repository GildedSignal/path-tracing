## First, the words: a certificate is not a calendar

`map/vocabulary.md` fixes both, and a lane that swaps them will build the wrong thing:

- **certificate** — "the claim 'this crossing takes k ticks from these entries', valid until its
  footprint changes". It belongs to a **word**, a **gait**, a **sentence**: it is what a *plan*
  carries so it can skip time. Its **worldtube** is the cells it reads, with their ticks.
- **the calendar / the wheel** — the law-side structure that holds the world's own clocks. ES's
  class-major calendar. An entry here is not a plan's claim; it is the world saying when it next
  changes.

So: the daylight sensor's schedule is a **wheel entry**. A bot skipping the night is a
**certificate**. Both are "nothing until t, or a period", which is why they are easy to confuse;
the owner's word for the second is a certificate and for the first is the calendar.

## Before a wave: the sentinel

`scripts/load-docs.sh` loads every living doc whole at session start, resume, clear and compaction,
and ends with `END OF LIVING DOCS: n files, X bytes`. **If that line is not in context, the load
was truncated** — read `map/goal.md`, `map/principles.md`, `map/architecture.md`,
`map/vocabulary.md`, `map/work.md`, `map/now.md` and `AGENTS.md` in full before any spec or launch.
That is the hook's own instruction, not an extra rule. It fired correctly this session and was
ignored; that is the failure it exists to catch.

## The scheduler is `calendar::Wheel`, and a certificate is an entry on it

Do not invent a timing structure. The map already names it (`detail/engine.md` 98, `detail/scales.md`
124): a **class-major calendar, ES `calendar::Wheel`**, with canonical **`(tick, id, kind)`**
tie-breaking instead of per-entity heaps, keeping sparse certificates so lockstep SIMD and GPU runs
stay bit-identical.

- **Periodic machines are not cascades.** A redstone clock, a moving fluid, a crop's wait, a
  `WorldGait`: register the period, and the wheel owes **zero wake-ups while undisturbed**. It
  materialises only on an edit shock. Draining a queue until it empties is what we are deleting.
- **Invalidation is a lookup, not a scan.** A block edit finds the certificates it intersects
  through the `16³` section / `64`-bit `4×4×4` subcell `SpaceTimeIndex`, waking intersecting
  streams, flying arrows and periodic gait clocks in `O(1)` per handle. A wildcard's cone is one
  entry, checked at the earliest tick it can reach a world tube — never every tick.
- **Ties are canonical.** The order a tick's causes run in is `(tick, id, kind)`, and it decides
  rows; it is not a float comparison and not "whatever the heap returns".

So when a lane says "certificate", it means: one entry on the wheel, its class, its key, the
dependencies the index can wake it by, and — the part that makes it a certificate — what an edit
must intersect to break it. Something that cannot name its class and its invalidation set is not a
certificate; it is a poll with extra words.

## Nothing is polled: a schedule is computed forward and carries its certificate

A sensor does not sense. When it is placed — and again whenever something invalidates it — the law
**computes forward the times at which its output changes** and enqueues each as a cause. Between
those times nothing runs. If the computation finds no crossing, it schedules *nothing*, and that
emptiness is the certificate: a proof that nothing can happen until something breaks it.

What breaks a certificate is an edit: the cell itself, its sky access, a neighbour that changes what
it reads, a dimension's time, the weather, its own state. An edit is the only thing that re-derives.

So "sense" is never a verb the world performs, and a per-tick check of a condition is a missing
certificate, not a design. The same shape covers a crop's wait (a draw at birth, an event when it
fires), a hopper's transfer (a schedule at the first item, not a poll), a clock's threshold (an
event at the crossing, not a counter read every tick), and the sky itself, which may never need to
be stepped at all — it is a phase, read by whatever computes a crossing.

## Before anything else: no ticks (ES 14)

**Minecraft is a causal chain engine, and behaviour is king.** A cause — an input, a contact, a
cell crossed, a band edge crossed, an edit — fires its effect, and a generator carries the state
between causes. A tick is a by-product of how Mojang wrote it, not of behaviour. A tick is derived
only where behaviour is observed per tick: a replay, a server check, a witness. Anything that
changes no vanilla behaviour goes.

Three rules that follow, and they decide most arguments before they start:

- **Spartan on duplication** (ES 1, 24): every fact is held once and every value computed once. A
  second copy in memory, or a second computation of the same value, is a defect — even when the
  two agree.
- **Store the generator, not the generated** (ES 6, map/principles.md 7): running a generator for
  one tick gives the exact tick law; running it to an exit event gives the time-skipping word.
- **A fix signals the wrong representation** (ES 19). One mechanism: no terrain kind gets its own
  path; a special case means the representation is wrong.

Think from the constraints, not from what is there (ES 8, 18, 35). Existing code — Mojang's or
ours — is the oracle of *what*, never the template of *how*. And go up a level from the obvious
similarity: that two things are both clocks is one step short of asking whether they are one phase
shared by several readers, and whether the thing being read needs to exist as an object at all.

# The pipeline

Parallelism is bounded by verification, not by agents. So: one branch per generator, one gate per
branch, one merge queue. Nothing writes in a worktree another agent is using.

## Lanes

| lane | who | does |
|---|---|---|
| generator | one agent per generator | works in its **own** worktree from the session HEAD, on branch `w2/<name>`, commits only when `cargo test -p law` is green there, never pushes |
| gate | one agent, reused | takes a branch name, builds it, runs `--lib`, `--test jar`, `--test replay`, returns one verdict line and the exact failing row if any |
| integrator | the session agent | merges gate-blessed branches into the session worktree, one at a time, rebuilding between; owns `map/` and the yardstick |

## Branch protocol

1. `git worktree add D:/path-tracing-wt/w2-<name> -b w2/<name> <session HEAD>` — never work in the
   session worktree, never branch off another lane's work.
2. `CARGO_TARGET_DIR=D:/path-tracing-target/w2-<name>`.
3. Commit only green. The message says the generator, the lines before → after, and the rows run.
4. Report: branch name, lines before → after, rows run, and the one riskiest thing touched.

## The invariants no lane may break

- A witness row does not move: not a bit, a tick, or an entry in a write log.
- No tolerance, no `#[allow]`, no test weakened to make a fold pass.
- `map/` is the integrator's. If the map must change, say so in the report.
- A lane that cannot keep its rows green reverts its own hunk and reports the row and the delta.

## The bottlenecks, in order

1. The cell query: the interface planning needs, and what makes the unflown law runnable.
2. The cascade as data: `sim`'s one impl is the world model's step.
3. The law only the jar tests reach — wire it into the world model or archive it, per generator.
4. Scale defects: the crowd index rebuilt per mover, a vector of shapes per body per tick, the
   allocations in the movement path. A billion bots decide these, not the line count.
