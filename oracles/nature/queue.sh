#!/usr/bin/env bash
# The task queue, v0: every scenario that does not PASS, grouped by the signature of its first
# parting, one task file per group, in a directory every lane shares on D:.
#
# usage: oracles/nature/queue.sh seed <verdicts.txt>   add the groups not already queued (open, claimed or done)
#        oracles/nature/queue.sh claim <lane>           print the task a lane now owns (moved open -> claimed)
#        oracles/nature/queue.sh done <task> <lane>     move a claimed task to done
#        oracles/nature/queue.sh list                   counts and open tasks, largest first
#
# A signature is the first parting with its numbers, coordinates and parenthesised states replaced:
# the same defect seen in many worlds is one task. A claim is an atomic rename, so two lanes never
# own one task. QUEUE moves the queue (default D:/path-tracing-target/queue).
set -euo pipefail
q="${QUEUE:-D:/path-tracing-target/queue}"
mkdir -p "$q/open" "$q/claimed" "$q/done"
case "${1:-list}" in
  seed)
    awk '{ sub(/\r$/, "") } /^[^ ]/ && $2 != "PASS" {
           name = $1; rest = $0; sub(/^[^ ]+ /, "", rest); sig = rest
           gsub(/#t[^:]*:/, ":", sig); gsub(/\([^)]*\)/, "", sig); gsub(/-?[0-9][0-9a-fx.e+-]*/, "#", sig)
           sub(/; .*/, "", sig); print sig "\t" name "\t" rest }' "$2" |
    while IFS=$'\t' read -r sig name rest; do
      k=$(printf '%s' "$sig" | sha256sum | cut -c1-12)
      if ls "$q"/claimed/"$k".task* "$q"/done/"$k".task* >/dev/null 2>&1; then continue; fi
      f="$q/open/$k.task"
      [ -f "$f" ] || printf 'signature: %s\nscenarios (judge with: bash oracles/nature/judge.sh <name>):\n' "$sig" > "$f"
      grep -qF "  $name " "$f" || printf '  %s  %s\n' "$name" "$rest" >> "$f"
    done
    "$0" list ;;
  claim)
    for f in $(ls -S "$q"/open/*.task 2>/dev/null); do
      t="$q/claimed/$(basename "$f").$2"
      if mv "$f" "$t" 2>/dev/null; then echo "$t"; exit 0; fi
    done
    echo "queue: nothing open" >&2; exit 1 ;;
  done)
    mv "$2" "$q/done/$(basename "$2")" && echo "queue: done $(basename "$2")" ;;
  list)
    echo "queue: open $(ls "$q"/open | wc -l), claimed $(ls "$q"/claimed | wc -l), done $(ls "$q"/done | wc -l)"
    for f in $(ls -S "$q"/open/*.task 2>/dev/null | head -30); do
      echo "  $(basename "$f" .task)  $(($(wc -l < "$f") - 2)) scenarios  $(head -1 "$f" | cut -c12-120)"
    done ;;
esac
