# Lane `shrink`: every disagreement to its smallest world

**Goal:** a tool that turns a failing scenario into the smallest scenario that still fails with the same signature, so a port lane's task is a few blocks and one parting.

## Where

A new `oracles/nature/shrink.sh` (or a Rust binary under `oracles/nature/shrink/`, your choice), and the shrunk
scenarios it writes into `oracles/nature/scenarios/shrunk/`. Nothing else.

## What

- Input: a scenario file. Its signature is `oracles/nature/queue.sh`'s (the first parting with numbers, coordinates and
  parenthesised states replaced); reuse that rule, do not invent a second one.
- Delta debugging (ddmin) over the scenario's lines: build lines, `at` lines; a `fill` is first a unit, then split into
  halves; then reduce `ticks` to the parting's tick plus a few. Each candidate is judged by nature (`nature.sh`, cached:
  every candidate is a new scenario text) and the law (`judge --batch`).
- Keep a candidate only when it still fails with the same signature. Output `<name>-min.txt` with a header comment naming
  its source and signature; names stay unique.

## Gate

Run it on one scenario of each of the 18 open groups (`bash oracles/nature/queue.sh list`). Every shrunk scenario must
fail with its source's signature when judged fresh; report lines and blocks before and after for each. Then
`bash oracles/nature/judge.sh shrunk --accept` must report no fall.

## Report

`shrink: 18 groups; median scenario <a> -> <b> lines; nature runs per shrink median <r>; all signatures kept: yes/no`
