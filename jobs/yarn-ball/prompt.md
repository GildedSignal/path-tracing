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

# The yarn: untangle the port by behaviour

**Goal:** the port is a knot of Mojang's classes. Untie it into the few principles it is made of,
so the law reduces the way a circuit reduces — modules in parallel (the same behaviour, different
parameters) folded to one, modules in series (the same pipeline) folded to one. The first pass is
slow; once the knot loosens, the rest falls out.

**The measure is behaviour, never the class.** Never say "Button and TripwireHook share a
function, so merge them". Say "a bounded integer field relaxing over the cell graph, so one
generator with the decay, the bound and the source set as parameters". A file boundary that
matches `net.minecraft.world.level.block.*` is evidence of nothing.

**What a generator is here.** A pure recurrence: state in, state out, one tick or one event, with
no allocation, no world access beyond a cell query, and its parameters as data. Two call sites are
the same generator when one recurrence with different rows reproduces both, bit for bit.

**What to return, per behaviour**

| Column | Meaning |
|---|---|
| instance | the behaviour in one clause, no jargon |
| where | `file:line` of every implementation, with its code lines (`perl scripts/law-lines.pl`) |
| generator | the recurrence, its state, its parameters — in a form a programmer could write |
| differences | the parameters that actually differ between instances, and any that do not (candidates to delete) |
| rows | the witness rows that pin it (`engine/law/tests/data/*.tsv`, or in-file `#[cfg(test)]` with its line range) |
| reduction | what collapses, into what, and the code lines saved |

Then: **the three biggest reductions** in your area, ranked, each with the reason it is safe
(which rows prove it) and the one thing that could make it unsafe.

**Hard rules**

- Read-only. No edits, no builds, no commits, no pushes. Return text.
- Read `map/` first. Speak in its vocabulary ([`map/vocabulary.md`](../../map/vocabulary.md)).
- Count code lines with `perl scripts/law-lines.pl`, per file with `PER_FILE=1`. Never estimate.
- A deletion is sound only if every jar row, replay and flight is unchanged. If a row would move,
  say which row and by how much (ULP count, not "small").
- No made-up numbers. If you did not measure it, say "not measured".
- Suspicious of code reached only by `tests/jar.rs` or only by an in-file test: it is often a
  unique rule, not a twin.

**The six behaviours** ([inventory](inventory.md)): motion under forces and contacts; sight and
reach; count down, fire, reset; settle to a fixed point after an edit; quantities with capacity;
a value under gated factors.

**This session's split.** `motion`, `settle`, `quantities`, `clocks`, `sight` take one behaviour
each. The integrator takes `scale`'s remaining users and merges the results into one reduction
order, judged by `cargo test -p law` and `perf_core`.
