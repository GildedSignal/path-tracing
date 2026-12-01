#!/usr/bin/env bash
# The bridge's control: the law's world mutants, one planted defect each, and the share of them the
# bridge turns into distinct tasks.
#
# usage: oracles/nature/recall.sh [mutant...]
#   mutant   the features to plant (default: the world's mutants — the `mutant-*` block of
#            `engine/law/Cargo.toml`'s `[features]` that follows its `recall.sh` marker)
#
# The unmutated law is judged once first (the ratchet must be green, or nothing is measured), then
# each mutant by `JUDGE_FEATURES=<mutant> judge.sh`. A scenario is **caught** when its verdict row —
# the verdict word and its first parting, the line the ratchet and `queue.sh` read — differs from the
# unmutated run's. A catch opens a **task** only when its signature is new: `queue.sh`'s rule
# (the parting with its numbers, coordinates and parenthesised states replaced) grouped over the
# unmutated run, so a mutant that only moves a parting inside a task the queue already holds is no
# task and counts as blind. Prints one line:
#
#   recall: <found>/<total>; distinct signatures: <k>; blind: <mutants no scenario catches>
#
# A mutant is found when one new signature appears; k counts the new signatures across every found
# mutant, so two mutants the bridge would fold into one task show as k < the tasks they claim. A
# blind mutant is kept and named: it is the generator's first target.
#
# RECALL_WORK moves the work and the verdicts (default on D:, shared by worktrees).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$(cd "$here/../.." && pwd)"
lane="$(basename "$root")"
work="${RECALL_WORK:-D:/path-tracing-target/recall-$lane}"
mkdir -p "$work"

# The set is the crate's own features: the block after the marker, so a new mutant is one line there.
mutants=("$@")
if [ ${#mutants[@]} -eq 0 ]; then
  mapfile -t mutants < <(awk '/^\[/ { on = 0 }
    /^\[features\]/ { in_features = 1; next }
    !in_features { next }
    /^# *.*recall\.sh/ { on = 1; next }
    on && /^mutant-[a-z0-9-]+/ { name = $1; sub(/ *=.*/, "", name); print name }' \
    "$root/engine/law/Cargo.toml")
  [ ${#mutants[@]} -gt 0 ] || { echo "recall: engine/law/Cargo.toml's [features] names no mutant after its recall.sh marker" >&2; exit 2; }
fi

# One row per scenario: the verdict word and its first parting (queue.sh reads the same line).
rows() { awk '{ sub(/\r$/, "") } /^[^ ]/ { print $1 "\t" $0 }' "$1"; }
# queue.sh's signature: the first parting, its numbers, coordinates and parenthesised states gone.
sig_of() {
  printf '%s' "$1" | sed -e 's/^[^ ]* //' -e 's/#t[^:]*:/:/g' -e 's/([^)]*)//g' \
    -e 's/-?[0-9][0-9a-fx.e+-]*/#/g' -e 's/; .*//' | sha256sum | cut -c1-12
}
word_of() { local w=${1#* }; printf '%s' "${w%% *}"; }

echo "recall: judging the unmutated law first (no verdict may move)"
if ! JUDGE_WORK="$work/base" bash "$here/judge.sh" > "$work/base.log" 2>&1; then
  echo "recall: the unmutated law is not green; the mutants have nothing to be measured against" >&2
  grep -E "^FELL|^judged:" "$work/base.log" >&2 || tail -20 "$work/base.log" >&2
  exit 3
fi
rows "$work/base/verdicts.txt" > "$work/base.rows"
grep -E "^judged:" "$work/base.log" | tail -1

# The tasks the queue already holds: one signature per scenario that does not pass.
: > "$work/base.sigs"
while IFS=$'\t' read -r _ row; do
  [ "$(word_of "$row")" = "PASS" ] || sig_of "$row" >> "$work/base.sigs"
done < "$work/base.rows"
sort -u -o "$work/base.sigs" "$work/base.sigs"

found=0; blind=(); sigs=()
for mutant in "${mutants[@]}"; do
  JUDGE_WORK="$work/$mutant" JUDGE_FEATURES="$mutant" bash "$here/judge.sh" > "$work/$mutant.log" 2>&1 || status=$?
  status=${status:-0}
  if [ "$status" -gt 1 ]; then echo "recall: $mutant: judge.sh failed (see $work/$mutant.log)" >&2; exit 3; fi
  status=0
  rows "$work/$mutant/verdicts.txt" > "$work/$mutant.rows"
  # Caught: the row moved. `was` is the unmutated word, `now` the mutant's row.
  awk -F'\t' 'FILENAME == ARGV[1] { was[$1] = $2; next }
    !($1 in was) { print $1 "\t-" "\t" $2; next }
    was[$1] == $2 { next }
    { w = was[$1]; sub(/^[^ ]+ /, "", w); word = w; sub(/ .*/, "", word); print $1 "\t" word "\t" $2 }' \
    "$work/base.rows" "$work/$mutant.rows" > "$work/$mutant.changed"
  : > "$work/$mutant.tasks"
  caught=0; moved_only=0; fell=0
  while IFS=$'\t' read -r name was_word now; do
    caught=$((caught + 1))
    [ "$was_word" = "PASS" ] && [ "$(word_of "$now")" != "PASS" ] && fell=$((fell + 1))
    key=$(sig_of "$now")
    if grep -qx "$key" "$work/base.sigs"; then moved_only=$((moved_only + 1)); continue; fi
    sigs+=("$key")
    parting=${now#* }; parting=${parting#* }
    printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$key" "$was_word" "$(word_of "$now")" "$parting" >> "$work/$mutant.tasks"
  done < "$work/$mutant.changed"
  tasks=$(wc -l < "$work/$mutant.tasks")
  if [ "$tasks" -eq 0 ]; then
    blind+=("$mutant")
    if [ "$caught" -eq 0 ]; then
      echo "$mutant: blind (no scenario's verdict moves)"
    else
      echo "$mutant: blind ($caught verdicts move inside the tasks the queue already holds, $fell PASS fall)"
    fi
    continue
  fi
  found=$((found + 1))
  keys=$(cut -f2 "$work/$mutant.tasks" | sort -u | wc -l)
  printf '%s: %d caught, %d PASS fell, %s new tasks\n' "$mutant" "$caught" "$fell" "$keys"
  awk -F'\t' '{ printf "  %-34s %s  %s -> %s  %s\n", $1, $2, $3, $4, $5 }' "$work/$mutant.tasks" | cut -c1-190
  [ "$moved_only" -eq 0 ] || echo "  ($moved_only more rows move inside a task the queue already holds)"
done

k=0
[ ${#sigs[@]} -eq 0 ] || k=$(printf '%s\n' "${sigs[@]}" | sort -u | wc -l)
printf 'recall: %d/%d; distinct signatures: %d; blind: %s\n' \
  "$found" "${#mutants[@]}" "$k" "$(IFS=', '; echo "${blind[*]:--}")"
