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
# twelve lanes building on sixteen threads with uncapped servers froze the machine: four jobs a lane
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
# One lane's run. A provider fault (a 502, a Cloudflare page) ends a Vibe run as infrastructure_failure; the
# lane is not done, so it continues its own session (--continue, same folder) after a pause, until its deadline.
run_lane() {
  local id=$1 wt=$2 out=$3 end=$(( $(date +%s) + minutes * 60 )) n=0 prompt="$3/prompt.md" cont=()
  printf 'The model provider failed in the middle of your run; nothing is lost. Check `git log` on your branch and\nyour claimed queue task, then carry on with your lane file to its gate. Your report is still due before time runs out.\n' > "$out/continue.md"
  # LANE_CONTINUE=1 relaunches a lane that died: it picks up its own last session instead of starting over.
  [ -n "${LANE_NOTE:-}" ] && printf "
%s
" "$LANE_NOTE" >> "$out/continue.md"
  [ -n "${LANE_CONTINUE:-}" ] && { cont=(--continue); prompt="$out/continue.md"; }
  while :; do
    local left=$(( end - $(date +%s) )); [ "$left" -gt 120 ] || break
    # A continued session keeps its own model and thinking; Vibe refuses them on --continue.
    local fresh=(--model "$model" --thinking max); [ ${#cont[@]} -gt 0 ] && fresh=()
    "$vibe" --workdir "$(cygpath -w "$wt")" --prompt-file "$(cygpath -w "$prompt")" "${cont[@]}" "${fresh[@]}" \
      --approval-policy auto-approve --trust \
      --time-limit "$left" --output-dir "$(cygpath -w "$out")" >> "$out/log.txt" 2>&1
    grep -q '"outcome": *"infrastructure_failure"' "$out/export.json" 2>/dev/null || break
    n=$((n + 1)); echo "$(date +%T) provider fault $n; continuing" >> "$out/restarts.txt"
    [ "$n" -le 20 ] || break
    sleep 60; cont=(--continue); prompt="$out/continue.md"
  done
}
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
piece works. Never push, never merge another lane's branch (merging port/judge into yours is allowed), never edit files your lane file does not name, never touch another worktree.
Work until your time runs out: a closed task or a passed gate is a commit, then the next task (a bridge lane: the next thing its control shows). Keep your one-line report current in
\`jobs/port-system/reports/$id.md\` in your worktree, committed each time it changes.
EOF
  echo "launch: $id ($file) in $wt"
  run_lane "$id" "$wt" "$out" &
  echo $! > "$out/pid"
done
wait
for id in "$@"; do
  out="D:/path-tracing-target/lanes/$id"
  echo "ended: $id; report: $(git -C "D:/path-tracing-wt/lane-$id" show "lane/$id:jobs/port-system/reports/$id.md" 2>/dev/null | tail -1 || echo none)"
done
