#!/usr/bin/env bash
# The port system's scoreboard: one screen, every number the scale gates read.
# usage: jobs/port-system/scoreboard.sh
set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
lanes="D:/path-tracing-target/lanes"
echo "== lanes"
for d in "$lanes"/*/; do
  id=$(basename "$d"); [ -f "$d/prompt.md" ] || continue
  pid=$(cat "$d/pid" 2>/dev/null); alive=dead
  [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null && alive=alive
  commits=$(git -C "$root" rev-list --count "port/judge..lane/$id" 2>/dev/null || echo 0)
  last=$(git -C "$root" log -1 --format='%cr: %s' "lane/$id" 2>/dev/null | cut -c1-70)
  stop=$(grep -oE '"outcome": *"[^"]*"' "$d/export.json" 2>/dev/null | cut -d'"' -f4)
  report=$(git -C "$root" show "lane/$id:jobs/port-system/reports/$id.md" 2>/dev/null | tail -1 | cut -c1-90)
  printf '  %-9s %-5s %3s commits  %-8s %s\n' "$id" "$alive" "$commits" "${stop:--}" "${report:-$last}"
done
echo "== queue"; bash "$root/oracles/nature/queue.sh" list 2>/dev/null | head -1
echo "== closed per lane"
ls D:/path-tracing-target/queue/done/ 2>/dev/null | sed -E 's/.*\.task\.?//' | sort | uniq -c | sed 's/^/  /'
echo "== ratchet on port/judge: $(git -C "$root" show port/judge:oracles/nature/verdicts.txt | grep -c ' PASS') PASS of $(git -C "$root" show port/judge:oracles/nature/verdicts.txt | grep -c .)"
