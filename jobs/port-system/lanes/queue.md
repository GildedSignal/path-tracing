# Lane `queue`: one task per defect, never two lanes on one

**Goal:** the shared queue groups disagreements so that one defect is one task and two defects are two, hands each task its smallest world, and never strands a claim.

## Where

Only `oracles/nature/queue.sh` (keep its commands: `seed`, `claim`, `done`, `list`; add what you need).

## What

- **Signatures that separate defects:** today's is the first parting with numbers removed. Add what tells two defects
  apart without splitting one: the parting's field or cell state, and the block and entity kinds of the scenario (from its
  lines). A random parting keeps its LCG-step count (4 steps fewer is not 10 steps fewer).
- **Shrunk representatives:** when `oracles/nature/shrink.sh` exists on `port/judge` (lane `shrink`), `seed` attaches one
  shrunk scenario per new group; until then it attaches the smallest member by line count.
- **Stale claims:** a claim older than six hours with no commit on its lane's branch goes back to open; `list` shows them.
- **`report`:** open, claimed, done, and per lane: claimed, closed.

## Gate

1. Planted duplicates collapse: seed the queue twice from the same verdicts and from a copy whose scenario names differ but
   whose partings are the same: no new task.
2. Distinct defects stay distinct: the `mutants` lane's mutants (when it lands; until then the 18 groups of today) each
   produce their own group when their verdicts are seeded.
3. Two lanes claiming at once never get the same task (run 20 claims in parallel against 10 tasks: 10 succeed, 10 fail).

## Report

`queue: groups <old> -> <new> on today's verdicts; duplicates collapse: yes; parallel claims: 10/10 unique; stale reopen: yes`
