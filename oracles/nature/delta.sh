#!/usr/bin/env bash
# The 26.2 -> 26.3 audit, done by the machine: play the corpus on both jars and name every scenario
# whose trace parts.
#
# usage: oracles/nature/delta.sh
#
# One line per scenario: "<family>/<name> same", or the first line the two traces part at, both ways.
# The last line says how many of how many differ. The law takes no part.
#
# Both jars play the corpus as one batch in the same order, each side in its own cache: a scenario's
# slot in the batch is its region, and its region is where its floats live, so only traces of the same
# batch are comparable. The pair is rebuilt together whenever the corpus changes, and a pair whose
# regions disagree is refused rather than compared. The `S` header is not compared: it carries the
# level's game time, and that is how many ticks the chunks took to settle on this machine (it differs
# between two runs of one jar), not what the scenario did. Every other line is, tick by tick.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="${DELTA_WORK:-D:/path-tracing-target/nature-delta}"
corpus="$work/corpus"
rm -rf "$corpus"; mkdir -p "$corpus"
perl "$here/corpus.pl" "$corpus" > /dev/null
for d in "$here"/scenarios/*/; do [ -d "$d" ] && mkdir -p "$corpus/$(basename "$d")" && cp "$d"*.txt "$corpus/$(basename "$d")/"; done
cp "$here"/scenarios/*.txt "$corpus/" 2>/dev/null || true
find "$corpus" -name '*.txt' | sort > "$work/picked.txt"
[ -s "$work/picked.txt" ] || { echo "delta: no scenarios in $corpus" >&2; exit 2; }
stamp=$(sha256sum < "$work/picked.txt" | cut -c1-16)
if [ "$(cat "$work/stamp" 2>/dev/null)" != "$stamp" ]; then
  rm -rf "$work/cache-26.2" "$work/cache-26.3"
  echo "$stamp" > "$work/stamp"
fi
NATURE_CACHE="$work/cache-26.2" NATURE_VERSION=26.2 bash "$here/nature.sh" $(cat "$work/picked.txt") > "$work/26.2.list"
NATURE_CACHE="$work/cache-26.3" NATURE_VERSION=26.3 bash "$here/nature.sh" $(cat "$work/picked.txt") > "$work/26.3.list"
differ=0; total=0
while IFS=' ' read -r scenario older _ newer; do
  total=$((total + 1))
  name=${scenario#"$corpus"/}; name=${name%.txt}
  ox=$(head -1 "$older" | cut -d' ' -f4,5); ox2=$(head -1 "$newer" | cut -d' ' -f4,5)
  [ "$ox" = "$ox2" ] || { echo "delta: $name was played at $ox on 26.2 and $ox2 on 26.3; the two caches are not one batch, so their floats are not comparable. rm -rf $work/cache-* and run again." >&2; exit 2; }
  if ! awk -v name="$name" '
    NR == FNR { a[FNR] = $0; na = FNR; next }
    { b[FNR] = $0; nb = FNR }
    END {
      m = na > nb ? na : nb
      for (i = 2; i <= m; i++) { # line 1 is the S header: the settle clock, not the scenario
        if (a[i] != b[i]) {
          printf "%s 26.2 %s | 26.3 %s\n", name, (i <= na ? a[i] : "(trace ends)"), (i <= nb ? b[i] : "(trace ends)")
          exit 1
        }
      }
      printf "%s same\n", name
    }' "$older" "$newer"; then
    differ=$((differ + 1))
  fi
done < <(paste -d ' ' "$work/26.2.list" "$work/26.3.list")
echo "delta: $differ of $total scenarios differ"
