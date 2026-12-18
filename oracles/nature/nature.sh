#!/usr/bin/env bash
# Nature, cached: a scenario's trace is a pure function of its text, the harness and the jar
# (nature is deterministic), so it is computed once, ever, and shared by every lane and worktree.
#
# usage: [NATURE_VERSION=26.3] oracles/nature/nature.sh <scenario>...
#        prints "<scenario> <trace>" per scenario (Windows paths)
#
# The key is <harness>-<scenario>: sha256 of Nature.java + RandomSupport.java + the jar's name, and
# sha256 of the scenario's text. Misses run together in one server, in their own work directory, so
# lanes can miss at the same time; a trace lands in the cache by rename, never half-written.
# NATURE_VERSION picks the game (run.sh's table); its jar's name is in the key, so 26.2 and 26.3 never
# share a trace. NATURE_CACHE moves the cache (default on D:).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cache="${NATURE_CACHE:-D:/path-tracing-target/nature-cache}"
version="${NATURE_VERSION:-26.2}"
case "$version" in
  26.2) jar="${NATURE_JAR:-D:/path-tracing-lab/server/versions/26.2/server-26.2.jar}" ;;
  26.3) jar="${NATURE_JAR:-D:/path-tracing-deps/minecraft-26.3-server.jar}" ;;
  *) echo "nature.sh: NATURE_VERSION is 26.2 or 26.3, not $version" >&2; exit 2 ;;
esac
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
  root="${NATURE_WORK_ROOT:-D:/path-tracing-target/nature-work}"; mkdir -p "$root"
  work=$(mktemp -d "$root/w.XXXXXX")   # unique per run: two batches never share a directory
  echo "nature: ${#misses[@]} of $# scenarios not cached; running them on $version" >&2
  # run.sh is told the jar this key was built from, so a wrong trace can never wear this key
  : > "$work/all.trace"
  for ((i=0; i<${#misses[@]}; i+=150)); do
    NATURE_VERSION="$version" NATURE_JAR="$jar" NATURE_WORK="$work" bash "$here/run.sh" "${misses[@]:i:150}" >> "$work/all.trace" 2>/dev/null
  done
  # One trace per scenario: S <name> ... Z <name>, or its X line.
  for s in "${misses[@]}"; do
    name=$(basename "$s"); k=${key_of["$s"]}
    awk -v n="$name" '($1=="S" && $2==n){on=1} on{print} ($1=="Z" && $2==n){exit} ($1=="X" && $2==n){print; exit}' \
      "$work/all.trace" > "$cache/$k.trace.${work##*.}"
    mv -f "$cache/$k.trace.${work##*.}" "$cache/$k.trace"
  done
  rm -rf "$work"
fi
traces=(); for s in "$@"; do traces+=("$cache/${key_of["$s"]}.trace"); done
paste -d " " <(cygpath -m "$@") <(cygpath -m "${traces[@]}")
