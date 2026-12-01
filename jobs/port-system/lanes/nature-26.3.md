# Lane `nature-26.3`: nature runs either jar, and the delta between them is found by the machine

**Goal:** nature runs the corpus on 26.3 as it does on 26.2, deterministically, and one command lists every scenario whose trace differs between the two jars: the 26.2→26.3 audit, done by nature instead of by reading.

## Where

`oracles/nature/run.sh`, `oracles/nature/nature.sh`, a new `oracles/nature/delta.sh`, and `oracles/nature/README.md`.
A copy of the random shadow for 26.3 only if 26.3's `RandomSupport` differs (diff the two classes with `javap -p -c`
first). Nothing else: not `Nature.java`, not the law. The jars stay outside git:
`D:/path-tracing-deps/minecraft-26.3-server.jar`; 26.2's is the one `run.sh` already names.

## What

1. `NATURE_VERSION=26.3` selects the 26.3 server jar, its unsigned extraction (made the way 26.2's was:
   `D:/path-tracing-target/nature-unsigned/`, signature files removed), and its libraries. The cache key already
   holds the jar's name, so the two versions never share a trace.
2. Determinism on 26.3: the same scenario twice gives byte-identical traces (cache off). If not, find why before
   anything else.
3. `delta.sh`: runs the corpus on both versions and prints, per scenario, `same` or the first line where the traces
   part, then one line `delta: <k> of <n> scenarios differ`. The law is not involved.

## Gate

`NATURE_VERSION=26.3 bash oracles/nature/nature.sh` produces a trace for every corpus scenario; two runs are
identical; 26.2's traces and cache keys are unchanged (run `judge.sh`: no verdict moves); `delta.sh` prints its line.

## Report

`nature-26.3: deterministic on 26.3; delta <k> of <n>: <the first three scenario names>`
