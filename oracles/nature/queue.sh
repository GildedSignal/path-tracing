#!/usr/bin/env bash
# The task queue, v1: every scenario that does not PASS, grouped by the signature of its first parting,
# one task file per group, in a directory every lane shares on D:.
#
# usage: oracles/nature/queue.sh seed <verdicts.txt>     add the groups not already queued (open, claimed or done)
#        oracles/nature/queue.sh claim <lane>            print the task a lane now owns (open -> claimed)
#        oracles/nature/queue.sh done <task> [lane]      move a claimed task to done
#        oracles/nature/queue.sh release <task> [why]    put a claimed task back to open, with the reason
#        oracles/nature/queue.sh list                    reopen stale claims, then counts and open tasks, largest first
#        oracles/nature/queue.sh report                  open, claimed, done; per lane: claimed, closed
#        oracles/nature/queue.sh reap                    reopen the claims older than six hours with no commit
#        oracles/nature/queue.sh signature <name> <parting>   one scenario's signature (shrink and recall reuse it)
#
# A signature is what tells two defects apart without splitting one:
#   - the first parting, its numbers replaced and its coordinates dropped, cut at the first sentence:
#     the same defect seen in many worlds is one signature;
#   - a body's random parting keeps its step count (four LCG steps fewer is not ten); the level's does
#     not, its count follows how much work the world did;
#   - the world the parting is about: the block its scenario's own lines last put at the parting's cell,
#     and the entity kinds its scenario summons. Two partings that read alike are two defects when their
#     worlds are not about the same blocks. The whole kind set is not used: on today's corpus it splits
#     one defect into six tasks (sand landing on a rail, a slab and a torch; a pig and a zombie each in and
#     out of water; water on slabs and on stairs). A row whose scenario file is nowhere keeps no world:
#     its parting is all we have, so it joins the group with that parting, if there is one.
#
# seed attaches one representative per task: the shrunk scenario when oracles/nature/shrink.sh exists (or
# $SHRINK names it), else the member with the fewest lines. A task is claimed through a directory, which
# Windows makes atomically (mv does not: ten tasks, twenty lanes, twelve winners), and the claimed file's
# mtime is the claim time, so two lanes never own one task; a claim older than six hours whose lane branch
# has no newer commit goes back to open by itself, and `list` reaps first. A group the v0 rule wrote takes
# v1's signature and key when its parting comes back, so a queue lanes are working in keeps its tasks.
#
# QUEUE moves the queue (default D:/path-tracing-target/queue). SCENARIO_DIRS adds the directories seed
# searches for a scenario by name, on top of the verdicts file's own directory and corpus.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
q="${QUEUE:-D:/path-tracing-target/queue}"
mkdir -p "$q/open" "$q/claimed" "$q/done"
stale_secs=21600
index="${QUEUE_INDEX:-${TMPDIR:-/tmp}/queue-index.$$}"
indexed=0
locked=0
cleanup() { rm -f "$index"; if [ $locked = 1 ]; then rm -rf "$q/.seed"; fi; return 0; }
trap cleanup EXIT

# ---- the signature: one rule, the shrinker and the recall tool read it here -------------------------

# A scenario's file, in $sp, by name: the explicit directories first, then the run that wrote the
# verdicts. Cached, because seed asks about one name more than once.
declare -A scenario_file=()
sp=""
build_index() {
  [ $indexed = 1 ] && return 0
  local r roots=()
  if [ -n "${SCENARIO_DIRS:-}" ]; then
    while IFS= read -r r; do [ -n "$r" ] && [ -d "$r" ] && roots+=("$r"); done <<< "$(printf '%s' "$SCENARIO_DIRS" | tr ':' '\n')"
  fi
  for r in "${seed_dir:-}/corpus" "${JUDGE_WORK:-}/corpus" "$here/scenarios"; do [ -n "$r" ] && [ -d "$r" ] && roots+=("$r"); done
  : > "$index"
  for r in ${roots[@]+"${roots[@]}"}; do find "$r" -type f -name '*.txt' 2>/dev/null; done >> "$index" || true
  indexed=1
}
scenario_path() {  # <name>: sets sp
  if [ -z "${scenario_file[$1]+set}" ]; then
    build_index
    scenario_file[$1]=$(awk -v n="$1" '{ p = $0; sub(/.*\//, "", p); if (p == n) { print; exit } }' "$index")
  fi
  sp=${scenario_file[$1]}
}

# The signature: sets sig_norm and sig_tag.
#   norm  the first parting, its numbers replaced by # and its coordinates dropped, cut at the first
#         sentence; a body's random parting keeps its step count;
#   tag   the world the parting is about: the block the scenario's lines last put at the parting's cell,
#         and the entity kinds it summons, or ? for both when the scenario is nowhere.
signature_of() {  # <name> <parting>
  local out
  scenario_path "$1"
  out=$(qp="$2" sp="$sp" awk 'BEGIN {
    s = ENVIRON["qp"]; path = ENVIRON["sp"]; block = "-"; cell = ""; steps = "-"
    if (match(s, /took [0-9]+ LCG steps/) && s ~ /its random parts/) {
      steps = substr(s, RSTART + 5, RLENGTH - 15)
      s = substr(s, 1, RSTART - 1) "took [steps] LCG steps" substr(s, RSTART + RLENGTH)
    }
    if (match(s, /\((-?[0-9]+),(-?[0-9]+),(-?[0-9]+)\)/)) {
      split(substr(s, RSTART + 1, RLENGTH - 2), c, ",")
      cx = c[1] + 0; cy = c[2] + 0; cz = c[3] + 0; cell = "y"
    }
    gsub(/#t[^:]*:/, ":", s); gsub(/\([^)]*\)/, "", s); gsub(/-?[0-9][0-9a-fx.e+-]*/, "#", s)
    sub(/; .*/, "", s)
    gsub(/[ \t]+/, " ", s); sub(/^ /, "", s); sub(/ +$/, "", s)
    gsub(/\[steps\]/, steps, s)
    if (path == "") { print s "\t[block=? entity=?]"; exit }
    while ((getline line < path) > 0) {
      sub(/\r$/, "", line)
      if (line ~ /^[ \t]*#/ || line ~ /^[ \t]*$/) continue
      n = split(line, w, /[ \t]+/)
      if (w[1] == "at") { for (i = 3; i <= n; i++) w[i - 2] = w[i]; n = n - 2 }
      if (w[1] == "set" && n >= 5) {
        if (cell != "" && w[2] + 0 == cx && w[3] + 0 == cy && w[4] + 0 == cz) block = kind(w[5])
      } else if (w[1] == "fill" && n >= 8) {
        if (cell != "" && w[2] + 0 <= cx && cx <= w[5] + 0 && w[3] + 0 <= cy && cy <= w[6] + 0 && w[4] + 0 <= cz && cz <= w[7] + 0) block = kind(w[8])
      } else if (w[1] == "summon" && n >= 2) {
        summons[w[2]] = 1
      }
    }
    close(path)
    m = 0; for (k in summons) keys[++m] = k
    for (i = 2; i <= m; i++) { k = keys[i]; for (j = i - 1; j >= 1 && keys[j] > k; j--) keys[j + 1] = keys[j]; keys[j + 1] = k }
    ent = "-"; for (i = 1; i <= m; i++) ent = ent == "-" ? keys[i] : ent "," keys[i]
    print s "\t[block=" block " entity=" ent "]"
  }
  function kind(v) { sub(/\[.*/, "", v); return v }')
  sig_norm=${out%%$'\t'*}
  sig_tag=${out#*$'\t'}
}

# ---- the queue ------------------------------------------------------------------------------------

# A task is claimed through a directory under .claim/: Windows makes a directory atomically and shows
# the one that is there, while mv falls back to copy-unlink when a file is open elsewhere and lets two
# lanes win one task (measured: twelve winners for ten tasks).
take() {  # <key>: the claim on a task, waiting a moment for another lane's command to finish
  local n=0
  mkdir -p "$q/.claim"
  until mkdir "$q/.claim/$1" 2>/dev/null; do
    n=$((n + 1))
    [ $n -lt 50 ] || return 1
    sleep 0.1
  done
  return 0
}
trytake() { mkdir -p "$q/.claim"; mkdir "$q/.claim/$1" 2>/dev/null; }
drop() { rmdir "$q/.claim/$1" 2>/dev/null || rm -rf "$q/.claim/$1"; }

lock() {
  local n=0
  until mkdir "$q/.seed" 2>/dev/null; do
    n=$((n + 1))
    # a seed that died holding the lock leaves it: ten minutes of no writing and it is anybody's
    if [ -n "$(find "$q/.seed" -maxdepth 0 -mmin +10 2>/dev/null)" ]; then rm -rf "$q/.seed"; continue; fi
    [ $n -lt 600 ] || { echo "queue: the seed lock has been held for ten minutes: rm -rf $q/.seed" >&2; exit 3; }
    sleep 1
  done
  locked=1
}
unlock() { locked=0; rm -rf "$q/.seed"; }

# The task files are read with builtins: a seed writes a hundred of them, and this shell starts a process
# in a tenth of a second.
has_scenario() {  # <task file> <name>
  local l
  while IFS= read -r l; do case "$l" in "  $2 "*) return 0;; esac; done < "$1"
  return 1
}
count_scenarios() {  # <task file>
  local l n=0
  while IFS= read -r l; do case "$l" in "  "*.txt" "*) n=$((n + 1));; esac; done < "$1"
  printf '%s' "$n"
}
rep_of() {  # <task file>
  local l
  while IFS= read -r l; do case "$l" in "representative: "*) l=${l#representative: }; printf '%s' "${l%% *}"; return 0;; esac; done < "$1"
}
set_rep() {  # <task file> <name> <why>: one representative line, under the signature
  local f="$1" l line="representative: $2 ($3)" seen=0
  local -a out=()
  while IFS= read -r l; do
    case "$l" in "representative: "*) continue;; esac
    out+=("$l")
    if [ $seen = 0 ]; then out+=("$line"); seen=1; fi
  done < "$f"
  printf '%s\n' "${out[@]}" > "$f.new" && mv "$f.new" "$f"
}
note() {  # <task file> <text>: one more returned line; claim reads them, so a lane is not handed back what it returned
  printf '%s\n' "$2" >> "$1"
}

# The member with the fewest lines: a lane's world is no bigger than it has to be.
best_member=""
best_lines=0
smallest() {  # <task file>: the smallest member in $best_member and $best_lines
  local l name n best="" bestn=0
  local -a lines=()
  while IFS= read -r l; do
    case "$l" in "  "*.txt" "*) ;; *) continue;; esac
    name=${l#  }; name=${name%%  *}
    scenario_path "$name"
    [ -n "$sp" ] || continue
    mapfile -t lines < "$sp"
    n=${#lines[@]}
    if [ -z "$best" ] || [ "$n" -lt "$bestn" ]; then best=$name; bestn=$n; fi
  done < "$1"
  best_member=$best
  best_lines=$bestn
}

# The shrinker, when its lane has landed it here. `seed` asks it for one scenario per new group.
shrink_tool() {  # SHRINK=none: representatives are the smallest members
  local f
  [ "${SHRINK:-}" = none ] && return 1
  for f in "${SHRINK:-}" "$here/shrink.sh"; do
    [ -n "$f" ] && [ -f "$f" ] && { printf '%s' "$f"; return 0; }
  done
  return 1
}
shrink_rep() {  # <task file> <member>: a shrunk scenario for a new group, when the shrinker is here
  local f="$1" name="$2" sh marker found="" pre out tmo="" f2
  sh=$(shrink_tool) || return 1
  scenario_path "$name"
  [ -n "$sp" ] || return 1
  # a shrunk world the shrinker already wrote is this group's representative, without shrinking again
  pre="$here/scenarios/shrunk/$(basename "$sp" .txt)-min.txt"
  [ -f "$pre" ] && { set_rep "$f" "$(basename "$pre")" "shrunk from $name"; return 0; }
  command -v timeout >/dev/null && tmo="timeout 900"
  marker=$(mktemp)
  out=$($tmo bash "$sh" "$sp" 2>/dev/null || true)
  for f2 in $out; do [ -f "$f2" ] && { found=$f2; break; }; done
  [ -n "$found" ] || found=$(find "$here/scenarios/shrunk" "$(dirname "$sp")" -name '*-min.txt' -newer "$marker" 2>/dev/null | head -1)
  rm -f "$marker"
  [ -n "$found" ] || return 1
  set_rep "$f" "$(basename "$found")" "shrunk from $name"
}

refresh_rep() {  # <task file>: the smallest member, unless a shrunk one is already recorded
  local f="$1" cur n
  cur=$(rep_of "$f")
  case "$cur" in *-min.txt) return 0;; esac
  smallest "$f"
  [ -n "$best_member" ] || return 0
  n=$(count_scenarios "$f")
  if [ "$n" -gt 1 ]; then set_rep "$f" "$best_member" "smallest of $n"; else set_rep "$f" "$best_member" "only scenario"; fi
}

find_group_by_parting() {  # <norm parting>: a queued group whose signature has that parting
  local g l
  for g in "$q"/open/*.task "$q"/claimed/*.task.* "$q"/done/*.task.*; do
    [ -f "$g" ] || continue
    while IFS= read -r l; do case "$l" in "signature: "*) break;; esac; done < "$g"
    l=${l#signature: }
    [ "${l% \[block=*\]}" = "$1" ] && { printf '%s' "$g"; return 0; }
  done
  return 1
}

# A group the v0 rule wrote (its signature is the parting alone) takes v1's signature and key: the queue
# the lanes are working in keeps its tasks when the rule changes under it, instead of doubling them.
canon() {  # one spacing, whatever wrote the signature (v0 left runs of spaces where it cut coordinates)
  local s=" $1"
  while [ "$s" != "${s//  / }" ]; do s=${s//  / }; done
  s=${s# }; s=${s% }
  printf '%s' "$s"
}
v0_form() {  # the signature as the v0 rule wrote it: no step count
  local s="$1"
  if [[ $s =~ (.*)took\ [0-9]+\ LCG\ steps(.*) ]]; then s="${BASH_REMATCH[1]}took # LCG steps${BASH_REMATCH[2]}"; fi
  canon "$s"
}
adopt_v0_group() {  # <norm> <tag> <key>: the adopted file, or nothing
  local g l want
  local -a out=()
  want=$(v0_form "$1")
  for g in "$q"/open/*.task; do
    [ -f "$g" ] || continue
    while IFS= read -r l; do case "$l" in "signature: "*) break;; esac; done < "$g"
    l=${l#signature: }
    case "$l" in *"[block="*) continue;; esac
    [ "$(v0_form "$l")" = "$want" ] || continue
    out=()
    while IFS= read -r l; do
      case "$l" in "signature: "*) out+=("signature: $1 $2");; *) out+=("$l");; esac
    done < "$g"
    printf '%s\n' "${out[@]}" > "$g.new" && mv "$g.new" "$g" && mv "$g" "$q/open/$3.task"
    printf '%s' "$q/open/$3.task"
    return 0
  done
  return 1
}

# A v0 group a lane holds (or one that is done) is still that defect: a row with its parting is not new.
v0_held() {  # <norm parting>
  local g l want
  want=$(v0_form "$1")
  for g in "$q"/claimed/*.task.* "$q"/done/*.task.*; do
    [ -f "$g" ] || continue
    while IFS= read -r l; do case "$l" in "signature: "*) break;; esac; done < "$g"
    l=${l#signature: }
    case "$l" in *"[block="*) continue;; esac
    [ "$(v0_form "$l")" = "$want" ] && return 0
  done
  return 1
}

reap() {  # reopen the claims older than six hours whose lane branch has no newer commit
  local f b key lane claimed age tip now reopened=0
  now=$(date +%s)
  find "$q/.claim" -mindepth 1 -maxdepth 1 -mmin +10 -exec rm -rf {} + 2>/dev/null || true
  for f in "$q"/claimed/*.task.*; do
    [ -f "$f" ] || continue
    b=$(basename "$f")
    key=${b%%.task.*}
    lane=${b#*.task.}
    claimed=$(stat -c %Y "$f")
    age=$((now - claimed))
    [ "$age" -ge $stale_secs ] || continue
    tip=$(git -C "$root" log -1 --format=%ct "lane/$lane" 2>/dev/null || git -C "$root" log -1 --format=%ct "$lane" 2>/dev/null || echo 0)
    [ "${tip:-0}" -gt "$claimed" ] && continue
    trytake "$key" || continue               # a lane's own command is on it: leave it
    note "$f" "returned: lane $lane claimed $((age / 3600))h ago, no commit on lane/$lane since"
    if mv "$f" "$q/open/$key.task" 2>/dev/null; then rm -f "$f" 2>/dev/null || true; else drop "$key"; continue; fi
    drop "$key"
    reopened=$((reopened + 1))
    echo "queue: reopened $key from $lane ($((age / 3600))h, no commit)"
  done
  [ $reopened -gt 0 ] || return 0
}

case "${1:-list}" in
  seed)
    vf="${2:?usage: queue.sh seed <verdicts.txt>}"
    [ -f "$vf" ] || { echo "queue: no such verdicts file: $vf" >&2; exit 2; }
    seed_dir="$(cd "$(dirname "$vf")" && pwd)"
    lock
    rows=$(mktemp)
    awk '{ sub(/\r$/, "") }
         /^[ \t]/ || NF == 0 { next }
         $2 == "PASS" || $2 == "INERT" || $2 == "NO-NATURE" { next }
         NF < 3 { print "queue: " $1 " " $2 " carries no parting (a judge run writes one); skipped" > "/dev/stderr"; next }
         { rest = $0; sub(/^[^ \t]+[ \t]+[^ \t]+[ \t]+/, "", rest); print $1 "\t" $2 "\t" rest }' "$vf" > "$rows"
    new=0; grown=0; kept=0; gone=0
    declare -A seen=()
    while IFS=$'\t' read -r name word rest; do
      signature_of "$name" "$word $rest"
      norm="$sig_norm"; tag="$sig_tag"
      key=$(printf '%s %s' "$norm" "$tag" | sha256sum)
      key=${key:0:12}
      seen[$key]=1
      if [ -e "$q"/claimed/"$key".task.* ] || [ -e "$q"/done/"$key".task.* ]; then kept=$((kept + 1)); continue; fi
      if [ "$tag" = "[block=? entity=?]" ] && g=$(find_group_by_parting "$norm"); then g=$(basename "$g"); seen[${g%%.task*}]=1; kept=$((kept + 1)); continue; fi
      f="$q/open/$key.task"
      if [ ! -f "$f" ]; then f=$(adopt_v0_group "$norm" "$tag" "$key") || f="$q/open/$key.task"; fi
      if [ ! -f "$f" ] && v0_held "$norm"; then kept=$((kept + 1)); continue; fi
      if [ -f "$f" ]; then
        if has_scenario "$f" "$name"; then kept=$((kept + 1))
        else
          printf '  %s  %s %s\n' "$name" "$word" "$rest" >> "$f"
          grown=$((grown + 1))
          refresh_rep "$f"
        fi
        continue
      fi
      printf 'signature: %s %s\nscenarios (judge with: bash oracles/nature/judge.sh <name>):\n' "$norm" "$tag" > "$f"
      printf '  %s  %s %s\n' "$name" "$word" "$rest" >> "$f"
      new=$((new + 1))
      refresh_rep "$f"
      shrink_rep "$f" "$name" || true
    done < "$rows"
    rm -f "$rows"
    # an open task no current row names is a defect that is gone (ported, or the judge plays it now): retired
    # (only from a run over the whole corpus: a family's run names too little to retire anything)
    whole=$(grep -c '^[^ #]' "$here/verdicts.txt"); ran=$(grep -c '^[^ #]' "$vf")
    [ $((ran * 10)) -ge $((whole * 9)) ] || { echo "queue: $vf holds $ran rows of $whole; nothing retired" >&2; }
    for f in "$q"/open/*.task; do
      [ $((ran * 10)) -ge $((whole * 9)) ] || break
      [ -f "$f" ] || continue
      key=$(basename "$f" .task)
      [ -n "${seen[$key]+set}" ] && continue
      note "$f" "returned: seed, no row of $vf names it any more"
      mv "$f" "$q/done/$key.task.stale" && gone=$((gone + 1))
    done
    unlock
    echo "queue: seeded $new new groups, $grown new scenarios in old groups, $kept already queued, $gone gone"
    if ! shrink_tool >/dev/null; then
      if git -C "$root" cat-file -e "port/judge:oracles/nature/shrink.sh" 2>/dev/null; then
        echo "queue: the shrinker is on port/judge, not in this worktree: representatives are the smallest members"
      fi
    fi
    "$0" list ;;
  claim)
    lane="${2:?usage: queue.sh claim <lane>}"
    for f in $(ls -S "$q"/open/*.task 2>/dev/null); do
      key=$(basename "$f" .task)
      grep -q "^returned: lane $lane[ ,]" "$f" && continue   # this lane returned it
      trytake "$key" || continue
      t="$q/claimed/$key.task.$lane"
      if mv "$f" "$t" 2>/dev/null; then
        rm -f "$f" 2>/dev/null || true        # a copy that could not unlink its source
        touch "$t"; drop "$key"; echo "$t"; exit 0
      fi
      drop "$key"
    done
    echo "queue: nothing open" >&2; exit 1 ;;
  done)
    t="${2:?usage: queue.sh done <task> [lane]}"; lane="${3:-}"
    [ -f "$t" ] || { echo "queue: no such task: $t" >&2; exit 2; }
    b=$(basename "$t")
    case "$b" in *.task.*) ;; *) echo "queue: $t is open, not claimed: no lane holds it" >&2; exit 2;; esac
    held="${b#*.task.}"
    [ -z "$lane" ] || [ "$held" = "$lane" ] || { echo "queue: $b is held by $held, not $lane" >&2; exit 2; }
    key="${b%%.task.*}"
    take "$key" || { echo "queue: $b is held by another queue command; try again" >&2; exit 3; }
    if mv "$t" "$q/done/$b" 2>/dev/null; then rm -f "$t" 2>/dev/null || true; drop "$key"; echo "queue: done $b"
    else drop "$key"; exit 2; fi ;;
  release)
    t="${2:?usage: queue.sh release <task> [why]}"; shift 2 || true; why="${*:-}"
    [ -f "$t" ] || { echo "queue: no such task: $t" >&2; exit 2; }
    b=$(basename "$t")
    case "$b" in *.task.*) ;; *) echo "queue: $t is not claimed" >&2; exit 2;; esac
    key="${b%%.task.*}"; lane="${b#*.task.}"
    take "$key" || { echo "queue: $b is held by another queue command; try again" >&2; exit 3; }
    note "$t" "returned: lane $lane, ${why:-released without a word}"
    if mv "$t" "$q/open/$key.task" 2>/dev/null; then rm -f "$t" 2>/dev/null || true; drop "$key"; echo "queue: released $key from $lane"
    else drop "$key"; exit 2; fi ;;
  reap)
    reap ;;
  list)
    reap
    echo "queue: open $(ls "$q"/open | wc -l), claimed $(ls "$q"/claimed | wc -l), done $(ls "$q"/done | wc -l)"
    for f in $(ls -S "$q"/open/*.task 2>/dev/null | head -30); do
      echo "  $(basename "$f" .task)  $(count_scenarios "$f") scenarios  rep $(rep_of "$f")  $(head -1 "$f" | cut -c12-140)"
    done ;;
  report)
    echo "queue: open $(ls "$q"/open | wc -l), claimed $(ls "$q"/claimed | wc -l), done $(ls "$q"/done | wc -l)"
    for lane in $( { for f in "$q"/claimed/*.task.* "$q"/done/*.task.*; do [ -f "$f" ] && basename "$f" | sed 's/.*\.task\.//'; done; } | sort -u); do
      held=0; closed=0
      for f in "$q"/claimed/*.task."$lane"; do [ -f "$f" ] && held=$((held + 1)); done
      for f in "$q"/done/*.task."$lane"; do [ -f "$f" ] && closed=$((closed + 1)); done
      echo "  lane $lane: claimed $held, closed $closed"
    done ;;
  signature)
    name="${2:?usage: queue.sh signature <name> <parting>}"; shift 2 || true
    signature_of "$name" "${*:?usage: queue.sh signature <name> <parting>}"
    printf '%s %s\n' "$sig_norm" "$sig_tag" ;;
  *)
    sed -n '5,16p' "$0"; exit 2 ;;
esac
