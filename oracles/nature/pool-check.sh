#!/usr/bin/env bash
# The pool's control: a scenario's trace may not depend on what ran before it, or in which order.
#
# usage: bash oracles/nature/pool-check.sh [sample]     (default 30 scenarios alone)
#
# Runs the whole corpus through the pool twice, in two different orders, and a sample of it once each
# in a fresh JVM (a fresh world, so a fresh region); every trace must be byte-identical, the `S` line's
# gametime excepted (a reused region has ticked before, and its gametime says so). Prints each run's
# wall time, the per-scenario cost beside a fresh region's, and the first trace that parts.
#
# POOL_WORK moves the work directory (default D:/path-tracing-target/pool-check); POOL_JOBS is how many
# alone runs share the machine (default 4), POOL_SAMPLE the alone count when no argument is given.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="${POOL_WORK:-D:/path-tracing-target/pool-check}"
jobs="${POOL_JOBS:-4}"
sample="${1:-${POOL_SAMPLE:-30}}"

rm -rf "$work"; mkdir -p "$work"
perl "$here/corpus.pl" "$work/corpus" > /dev/null
for d in "$here"/scenarios/*/; do [ -d "$d" ] && mkdir -p "$work/corpus/$(basename "$d")" && cp "$d"*.txt "$work/corpus/$(basename "$d")/"; done
cp "$here"/scenarios/*.txt "$work/corpus/" 2>/dev/null || true
find "$work/corpus" -name '*.txt' | sort > "$work/list.a"
# A Fisher-Yates shuffle of the same list: the same permutation every run, and no scenario keeps its place.
perl -e 'srand(20261201); my @l = <>; for (my $i = @l - 1; $i > 0; $i--) { my $j = int(rand($i + 1)); @l[$i, $j] = @l[$j, $i] } print @l' \
  < "$work/list.a" > "$work/list.b"
cmp -s "$work/list.a" "$work/list.b" && { echo "pool-check: the two orders are one order" >&2; exit 2; }
n=$(wc -l < "$work/list.a")

run() { # run <list> <tag>: the corpus through one JVM, timed to the millisecond
  local t0 t1
  t0=$(date +%s%N)
  NATURE_WORK="$work/work-$2" bash "$here/run.sh" $(cat "$1") > "$work/$2.trace" 2>/dev/null || { echo "pool-check: run.sh failed on $1" >&2; exit 1; }
  t1=$(date +%s%N)
  echo $(( (t1 - t0) / 1000000 ))
}
ms_a=$(run "$work/list.a" a)
ms_b=$(run "$work/list.b" b)

# A sample, each scenario alone: one scenario per JVM and per world, so its region is generated fresh.
awk -v n="$sample" 'NR % 8 == 1' "$work/list.a" | head -n "$sample" > "$work/list.solo"
mkdir -p "$work/solo"
cp -r "$work/work-a/classes" "$work/solo/classes" # compiled once: thirty javacs would be thirty seconds
t0=$(date +%s%N)
running=0
while IFS= read -r s; do
  i=$(basename "$s")
  mkdir -p "$work/solo/work-$i"; cp -r "$work/solo/classes" "$work/solo/work-$i/classes"
  NATURE_WORK="$work/solo/work-$i" bash "$here/run.sh" "$s" > "$work/solo/$i.trace" 2>/dev/null &
  running=$((running + 1))
  if [ "$running" -ge "$jobs" ]; then wait -n || true; running=$((running - 1)); fi
done < "$work/list.solo"
wait
t1=$(date +%s%N)
ms_solo=$(( (t1 - t0) / 1000000 ))

# One trace holds many scenarios: one file each, the `S` line cut to its name (its gametime is the one
# thing that may differ).
split() {
  rm -rf "$2"; mkdir -p "$2"
  awk -v dir="$2" '
    /^S / { name = $2; out = dir "/" name; print "S " name > out; next }
    name != "" { print > out; if ($1 == "Z") { close(out); out = ""; name = "" } }' "$1"
}
split "$work/a.trace" "$work/a"
split "$work/b.trace" "$work/b"
: > "$work/solo.trace"
while IFS= read -r s; do cat "$work/solo/$(basename "$s").trace" >> "$work/solo.trace"; done < "$work/list.solo"
split "$work/solo.trace" "$work/alone"

part() { # part <name>: the first lines where order b or the alone run leave order a
  echo "pool-check: PARTS $1"
  diff "$work/a/$1" "$work/b/$1" | head -4 || true
  diff "$work/a/$1" "$work/alone/$1" | head -4 || true
}
same=0; differ=()
for f in $(cat "$work/list.a"); do
  name=$(basename "$f")
  if cmp -s "$work/a/$name" "$work/b/$name"; then same=$((same + 1)); else differ+=("$name"); fi
done
solo_n=$(wc -l < "$work/list.solo"); solo_same=0; solo_differ=()
while IFS= read -r s; do
  name=$(basename "$s")
  if cmp -s "$work/a/$name" "$work/alone/$name"; then solo_same=$((solo_same + 1)); else solo_differ+=("$name"); fi
done < "$work/list.solo"

awk -v n="$n" -v a="$ms_a" -v b="$ms_b" -v s="$ms_solo" -v k="$solo_n" -v same="$same" -v solo_same="$solo_same" 'BEGIN {
  printf "pool-check: corpus %d scenarios; order a %.1f s, order b %.1f s; %d alone in fresh JVMs %.1f s\n", n, a / 1000, b / 1000, k, s / 1000
  printf "pool-check: identical %d/%d in two orders; %d/%d alone (fresh region); %.0f ms per scenario in a reused region, %.0f ms in a fresh one\n", \
    same, n, solo_same, k, (a + b) / (2 * n), s / k
}'
if [ ${#differ[@]} -gt 0 ] || [ ${#solo_differ[@]} -gt 0 ]; then
  for name in "${differ[@]:-}"; do [ -n "$name" ] && part "$name"; done
  for name in "${solo_differ[@]:-}"; do [ -n "$name" ] && part "$name"; done
  echo "pool-check: the pool is not transparent (every trace is in $work)" >&2
  exit 1
fi
echo "pool-check: the pool is transparent: every trace is a function of its scenario alone"
