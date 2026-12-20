#!/usr/bin/env bash
# The lane's one command: nature (cached), the law built in this worktree, every scenario judged,
# and the ratchet: no scenario that passes in oracles/nature/verdicts.txt may stop passing.
#
# usage: oracles/nature/judge.sh [--accept] [filter...]
#   filter    substrings of "family/name"; only matching scenarios are judged (all when none)
#   --accept  write the new verdicts into the selected version's verdicts file (refused if any PASS fell)
#   --rebase  the same, accepting falls: only when the judge itself changed (it sees more), never the
#             law; the commit names every scenario that fell and why
#
# The version is NATURE_VERSION (default 26.2), the same variable nature.sh selects the jar by: the
# law builds against that version's tables (PATHTRACING_MC_VERSION) and the ratchet keeps one
# verdicts file per version — verdicts.txt is 26.2's, verdicts-26.3.txt is 26.3's, beside it.
# Scenarios: the generated corpus (corpus.pl, the generator) and every file under
# oracles/nature/scenarios/<family>/. Exit 0 when nothing that passed has fallen.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$(cd "$here/../.." && pwd)"
accept=0; rebase=0; filters=()
for a in "$@"; do case "$a" in --accept) accept=1;; --rebase) accept=1; rebase=1;; *) filters+=("$a");; esac; done
lane="$(basename "$root")"
version="${NATURE_VERSION:-26.2}"
case "$version" in
  26.2) base="$here/verdicts.txt" ;;
  26.3) base="$here/verdicts-26.3.txt" ;;
  *) echo "judge: NATURE_VERSION is 26.2 or 26.3, not $version" >&2; exit 2 ;;
esac
work="${JUDGE_WORK:-D:/path-tracing-target/judge-$lane-$version}"
target="${CARGO_TARGET_DIR:-D:/path-tracing-target/$lane}"
rm -rf "${work:?}/corpus"; mkdir -p "$work/corpus"
perl "$here/corpus.pl" "$work/corpus" > /dev/null
for d in "$here"/scenarios/*/; do [ -d "$d" ] && mkdir -p "$work/corpus/$(basename "$d")" && cp "$d"*.txt "$work/corpus/$(basename "$d")/"; done
cp "$here"/scenarios/*.txt "$work/corpus/" 2>/dev/null || true
dups=$(find "$work/corpus" -name "*.txt" -printf '%f\n' | sort | uniq -d)
[ -z "$dups" ] || { echo "judge: scenario names must be unique (the baseline is keyed by name): $dups" >&2; exit 2; }
picked=()
while IFS= read -r f; do
  rel="${f#$work/corpus/}"
  if [ ${#filters[@]} -eq 0 ]; then picked+=("$f"); continue; fi
  for x in "${filters[@]}"; do case "$rel" in *"$x"*) picked+=("$f"); break;; esac; done
done < <(find "$work/corpus" -name '*.txt' | sort)
[ ${#picked[@]} -gt 0 ] || { echo "judge: no scenario matches ${filters[*]}" >&2; exit 2; }
bash "$here/nature.sh" "${picked[@]}" > "$work/list.txt"
export PATH="/d/rust/cargo/bin:$PATH" RUSTUP_HOME="${RUSTUP_HOME:-D:/rust/rustup}" CARGO_HOME="${CARGO_HOME:-D:/rust/cargo}"
# The machine is the shared resource: at most BUILD_SLOTS law builds at once across every lane
# (a slot is a directory on D:, taken by mkdir, which is atomic), each with 3 jobs.
slots="${BUILD_SLOTS:-3}"; lockroot="D:/path-tracing-target/build-slots"; mkdir -p "$lockroot"; slot=""
while [ -z "$slot" ]; do
  for i in $(seq 1 "$slots"); do
    if mkdir "$lockroot/$i" 2>/dev/null; then slot="$lockroot/$i"; echo "$lane $$" > "$slot/owner"; break; fi
    # a slot whose owner died is freed after ten minutes
    if [ -n "$(find "$lockroot/$i" -maxdepth 0 -mmin +10 2>/dev/null)" ]; then rm -rf "${lockroot:?}/$i"; fi
  done
  [ -n "$slot" ] || sleep 2
done
trap 'rm -rf "$slot"' EXIT
# JUDGE_FEATURES builds a mutant of the law (e.g. mutant-fluid-wall-above) in its own target dir:
# the bridge's control, a planted defect the system must find. Never with --accept.
[ -n "${JUDGE_FEATURES:-}" ] && { target="$target-${JUDGE_FEATURES//,/-}"; [ $accept = 0 ] || { echo "judge: no --accept on a mutant" >&2; exit 2; }; }
# The law builds against the selected version's tables, the way nature.sh selects the jar.
PATHTRACING_MC_VERSION="$version" CARGO_BUILD_JOBS=3 CARGO_TARGET_DIR="$target" cargo build -q --release --manifest-path "$root/engine/law/Cargo.toml" --bin judge ${JUDGE_FEATURES:+--features "$JUDGE_FEATURES"} >&2
rm -rf "$slot"; trap - EXIT
"$target/release/judge.exe" --batch "$work/list.txt" > "$work/verdicts.txt" || true
# The ratchet: the selected version's baseline's PASS rows must stay PASS.
touch "$base"
awk '{ sub(/$/, "") } FILENAME == ARGV[1] { if ($0 !~ /^ /) was[$1] = $2; next }
     /^ / { next }
     { now = $2; old = was[$1]
       if (old == "PASS" && now != "PASS") { fell++; print "FELL   " $0 }
       else if (old != "PASS" && now == "PASS") { rose++; print "ROSE   " $1 (old == "" ? " (new)" : " (was " old ")") }
       n[now]++ }
     END { printf "judged:"; for (k in n) printf " %s %d", k, n[k]; printf "; rose %d, fell %d\n", rose + 0, fell + 0
           exit (fell > 0) }' "$base" "$work/verdicts.txt" && ok=1 || ok=0
echo "verdicts: $work/verdicts.txt (partings indented under each FAIL)"
if [ $ok = 0 ] && [ $rebase = 0 ]; then echo "judge: a scenario that passed no longer does; the ratchet refuses" >&2; exit 1; fi
if [ $accept = 1 ]; then
  # Merge: judged rows replace their old rows, the rest of the baseline stays.
  awk '{ sub(/$/, "") } FILENAME == ARGV[1] { if ($0 !~ /^ /) now[$1] = $1 " " $2; next } ($1 in now) { print now[$1]; delete now[$1]; next } { print }
       END { for (k in now) print now[k] }' "$work/verdicts.txt" "$base" | sort > "$base.new"
  mv "$base.new" "$base"; echo "judge: baseline updated ($(grep -c ' PASS' "$base") PASS)"
fi
