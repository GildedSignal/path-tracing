#!/usr/bin/env bash
# Nature, cached: a scenario's trace is a pure function of its text, the harness and the jar
# (nature is deterministic), so it is computed once, ever, and shared by every lane and worktree.
#
# usage: oracles/nature/nature.sh <scenario>...    prints "<scenario> <trace>" per scenario (Windows paths)
#
# The key is <harness>-<scenario>: sha256 of Nature.java + RandomSupport.java + the jar's name, and
# sha256 of the scenario's text. Misses run together in one server, in their own work directory, so
# lanes can miss at the same time; a trace lands in the cache by rename, never half-written.
# NATURE_CACHE moves the cache (default on D:).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cache="${NATURE_CACHE:-D:/path-tracing-target/nature-cache}"
jar="${NATURE_JAR:-D:/path-tracing-lab/server/versions/26.2/server-26.2.jar}"
mkdir -p "$cache"
harness=$( { cat "$here/Nature.java" "$here/RandomSupport.java"; basename "$jar"; } | sha256sum | cut -c1-16)
declare -A key_of
misses=()
while read -r sum file; do
  file=${file#\*}
  key_of["$file"]="$harness-${sum:0:32}"
  [ -s "$cache/${key_of["$file"]}.trace" ] || misses+=("$file")
done < <(sha256sum "$@")
if [ ${#misses[@]} -gt 0 ]; then
  work="${NATURE_WORK_ROOT:-D:/path-tracing-target/nature-work}/$$"
  mkdir -p "$work"
  echo "nature: ${#misses[@]} of $# scenarios not cached; running them" >&2
  NATURE_WORK="$work" bash "$here/run.sh" "${misses[@]}" > "$work/all.trace" 2>/dev/null
  # One trace per scenario: S <name> ... Z <name>, or its X line.
  for s in "${misses[@]}"; do
    name=$(basename "$s"); k=${key_of["$s"]}
    awk -v n="$name" '($1=="S" && $2==n){on=1} on{print} ($1=="Z" && $2==n){exit} ($1=="X" && $2==n){print; exit}' \
      "$work/all.trace" > "$cache/$k.trace.$$"
    mv -f "$cache/$k.trace.$$" "$cache/$k.trace"
  done
  rm -rf "$work"
fi
traces=(); for s in "$@"; do traces+=("$cache/${key_of["$s"]}.trace"); done
paste -d " " <(cygpath -m "$@") <(cygpath -m "${traces[@]}")
