#!/usr/bin/env bash
# The integrator's merge: a lane branch lands on port/judge only if, merged, the whole corpus shows no
# fall, the law's tests pass, and (with --accept) its new passes are recorded.
#
# usage: jobs/port-system/integrate.sh <lane-branch>...     e.g. lane/port-1 lane/shrink
#
# Works in its own worktree (D:/path-tracing-wt/integrate on branch integrate), so the integrator's and
# the lanes' trees are never touched; port/judge moves only by fast-forward to a judged merge.
set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
wt="D:/path-tracing-wt/integrate"
if [ ! -d "$wt" ]; then git -C "$root" worktree add -q -B integrate "$wt" port/judge; fi
cd "$wt" || exit 1
git checkout -q integrate && git reset -q --hard "${INTEGRATE_FROM:-port/judge}"
mapline='Map: unchanged, because a lane merge is judged by the ratchet; the integrator moves the map when beliefs change.'
export PATH="/d/rust/cargo/bin:$PATH" RUSTUP_HOME=D:/rust/rustup CARGO_HOME=D:/rust/cargo
for b in "$@"; do
  echo "== $b ($(git rev-list --count port/judge.."$b") commits)"
  bought=$(git log port/judge.."$b" --format=%B | grep -E "^Bought:" | sed "s/^Bought: */  - /"); [ -n "$bought" ] || bought="  - the lane's ported rows"
  if ! git merge -q --no-ff --no-edit "$b" -m "merge $b" -m "$mapline" -m "Bought: what the lane's commits bought, judged by the ratchet:
$bought" > /dev/null 2>&1; then
    # The ratchet is the judge's output, recomputed below by --accept: its conflicts are never real.
    git checkout -q --ours oracles/nature/verdicts.txt 2>/dev/null && git add oracles/nature/verdicts.txt
    left=$(git diff --name-only --diff-filter=U | tr '\n' ' ')
    if [ -n "$left" ]; then echo "   CONFLICT: $left"; git merge --abort; continue; fi
    if ! git commit -q --no-edit > /tmp/integrate-commit.txt 2>&1; then echo "   COMMIT REFUSED: $(tail -1 /tmp/integrate-commit.txt)"; git merge --abort; continue; fi
  fi
  # The goal is the fewest generators: a merge that grows the law (outside the judge) is refused unless the
  # integrator declared what it buys (LAW_BUDGET=<lines>, a row on a named generator). Folds shrink it.
  grown=$(git diff --numstat HEAD~1 HEAD -- engine/law/src ':!engine/law/src/bin' | awk '{ n += $1 - $2 } END { print n + 0 }')
  echo "   law $grown lines"
  if [ "$grown" -gt "${LAW_BUDGET:-0}" ]; then
    echo "   GROWTH REFUSED: the law grew $grown lines over a budget of ${LAW_BUDGET:-0}"; git reset -q --hard HEAD~1; continue
  fi
  if ! bash oracles/nature/judge.sh --accept > /tmp/integrate-judge.txt 2>&1; then
    echo "   RATCHET REFUSED: $(grep -E '^FELL' /tmp/integrate-judge.txt | head -3 | tr '\n' ' ')"; git reset -q --hard HEAD~1; continue
  fi
  if ! CARGO_TARGET_DIR=D:/path-tracing-target/integrate cargo test -q --release --no-fail-fast --manifest-path engine/law/Cargo.toml > /tmp/integrate-test.txt 2>&1; then
    echo "   LAW TESTS FAIL: $(grep -E 'FAILED|panicked' /tmp/integrate-test.txt | head -2 | tr '\n' ' ')"; git reset -q --hard HEAD~1; continue
  fi
  git add oracles/nature/verdicts.txt; git commit -q -m "verdicts: after $b" -m "$mapline" 2>/dev/null || true
  echo "   OK: $(grep -E '^judged' /tmp/integrate-judge.txt)"
done
# The queue learns the merged law's failures from the judge's own verdicts (with partings; verdicts.txt has none).
bash oracles/nature/queue.sh seed D:/path-tracing-target/judge-integrate/verdicts.txt 2>/dev/null | tail -1
# Seeding shrinks new groups into scenarios/shrunk here; they are the queue's representatives and land with the merge.
git add oracles/nature/scenarios/shrunk 2>/dev/null && git commit -q -m "queue: the new groups' smallest worlds" -m "$mapline" 2>/dev/null && echo "   queue: representatives committed"
echo "integrate: $(git rev-list --count port/judge..integrate) commits ahead of port/judge; land with:"
echo "   git -C \"$root\" merge integrate -m \"merge integrate\" -m \"$mapline\" -m \"Bought: the merged lanes' rows, judged by the ratchet\""
