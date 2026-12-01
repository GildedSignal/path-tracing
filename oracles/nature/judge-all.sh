#!/usr/bin/env bash
# The whole corpus: nature plays it once, the law is judged on every scenario.
# usage: oracles/nature/judge-all.sh [work-dir]   (default D:/path-tracing-target/judge)
# Writes <work>/corpus/, <work>/nature.trace, <work>/verdicts.txt (one line per scenario) and
# <work>/partings.txt (the first partings of each), then prints the tally by family and verdict.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$here/../.."
work="${1:-D:/path-tracing-target/judge}"
judge="${JUDGE:-D:/path-tracing-target/port-judge/release/judge.exe}"
rm -rf "$work/corpus"; mkdir -p "$work"
perl "$here/corpus.pl" "$work/corpus" >/dev/null
bash "$here/run.sh" $(ls "$work"/corpus/*/*.txt) > "$work/nature.trace"
: > "$work/partings.txt"
for f in $(ls "$work"/corpus/*/*.txt); do
  fam=$(basename "$(dirname "$f")")
  "$judge" "$f" "$work/nature.trace" > "$work/v.txt" 2>/dev/null || true
  echo "$fam $(head -1 "$work/v.txt")"
  sed -n '2,6p' "$work/v.txt" | sed "s|^ *|$(basename "$f" .txt): |" >> "$work/partings.txt"
done > "$work/verdicts.txt"
awk '{print $1, $3}' "$work/verdicts.txt" | sort | uniq -c
