#!/usr/bin/env bash
# Launch port-system lanes as headless Vibe runs (DeepSeek), one process each, and wait for all.
#
# usage: jobs/port-system/launch.sh <id>...      ids: pool shrink queue mutants port-1 port-2 ...
#
# Each lane gets a worktree D:/path-tracing-wt/lane-<id> on branch lane/<id> (from port/judge), a
# prompt in D:/path-tracing-target/lanes/<id>/prompt.md, and writes its log and Vibe's export.json
# (tokens, cost, stop reason) beside it. LANE_MINUTES bounds each run (default 180).
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$(cd "$here/../.." && pwd)"
vibe="${LANE_VIBE:-D:/path-tracing-deps/vibe/bin/vibe.exe}"
model="${LANE_MODEL:-deepseek-v4-1-flash-1017}"
minutes="${LANE_MINUTES:-180}"
base="${LANE_BASE:-port/judge}"
for id in "$@"; do
  case "$id" in
    port-*) file="jobs/port-lane/recipe.md" ;;
    *) file="jobs/port-system/lanes/$id.md" ;;
  esac
  wt="D:/path-tracing-wt/lane-$id"; out="D:/path-tracing-target/lanes/$id"
  mkdir -p "$out"
  if [ ! -d "$wt" ]; then git -C "$root" worktree add -q -b "lane/$id" "$wt" "$base" || git -C "$root" worktree add -q "$wt" "lane/$id"; fi
  goal=$(grep -m1 '^\*\*Goal:\*\*' "$root/$file")
  cat > "$out/prompt.md" <<EOF
# Lane $id

$goal

You are lane \`$id\` of the port system (\`jobs/port-system/plan.md\`). Your worktree is \`$wt\` on branch
\`lane/$id\`, already made: work only inside it. Read \`AGENTS.md\`, then \`$file\`, and follow it to its gate.
Your lane name, wherever a command asks for one, is \`$id\`. Commit on \`lane/$id\` only, in small commits as each
piece works. Never push, never merge, never edit files your lane file does not name, never touch another worktree.
Before your time runs out, or when your gate passes, write your one-line report to
\`jobs/port-system/reports/$id.md\` in your worktree and commit it.
EOF
  echo "launch: $id ($file) in $wt"
  "$vibe" --workdir "$(cygpath -w "$wt")" --prompt-file "$(cygpath -w "$out/prompt.md")" \
    --model "$model" --thinking max --approval-policy auto-approve --trust \
    --time-limit "$((minutes * 60))" --output-dir "$(cygpath -w "$out")" > "$out/log.txt" 2>&1 &
  echo $! > "$out/pid"
done
wait
for id in "$@"; do
  out="D:/path-tracing-target/lanes/$id"
  echo "ended: $id; report: $(git -C "D:/path-tracing-wt/lane-$id" show "lane/$id:jobs/port-system/reports/$id.md" 2>/dev/null | tail -1 || echo none)"
done
