#!/usr/bin/env bash
# Worlds by sampling, judged and grouped: the generator (`worldgen.pl`) writes n worlds from a seed,
# nature plays them, the judge holds the law to them, the failures are grouped by `queue.sh`'s
# signature, and the groups the queue does not hold are shrunk (`shrink.sh`) and seeded
# (`queue.sh seed`).
#
# usage: oracles/nature/worldgen.sh <seed> <n> [--recall] [--no-keep] [--no-seed]
#        prints: worlds <n>; fail <f>; signatures <k> (new <j> not in the queue)
#                 worlds: ... pass/inert/refused/no-nature, the digest of every world's text
#                 wall: <m>m <s>s
#   --recall    also run the mutants lane's control over these worlds instead of the hand corpus
#               (`recall.sh`, 12 planted defects: what the bridge finds, shrinks and groups)
#   --no-keep   judge and group, shrink and seed nothing (a measurement, not a contribution)
#   --no-seed   shrink and keep the representatives in `scenarios/found/`, seed nothing
#
# The worlds are never kept in git: a world is a pure function of (seed, i), so the seed regenerates
# it. Only what survives shrinking is kept, as `oracles/nature/scenarios/found/<world>-min.txt`, and
# that is the only path this tool adds to the corpus - the judge reads it like any family.
#
# The judge reads `$here/scenarios`, so the worlds are judged from a root of the run's own on D::
# `<out>/root/oracles/nature/` holds copies of the harness scripts and an empty ratchet, and its
# `engine` is a junction to this worktree's, so `judge.sh` and `recall.sh` run unmodified over the
# generated worlds. Copied files are byte-identical, so nature's cache key is unchanged: a world is
# paid once, ever, whichever root judged it.
#
# WORLDGEN_DIR moves the run's root (default D:/path-tracing-target/worldgen).
# WORLDGEN_SHRINK_MAX caps the new signatures shrunk and seeded in one run (default 8, most-hit
# first: a shrink is about three minutes on this machine).
# WORLDGEN_NATURE_JOBS is how many nature JVMs trace at once (default 4; one JVM is one thread).
# WORLDGEN_SEED=0 is `--no-seed`; WORLDGEN_KEEP=0 is `--no-keep`.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$(cd "$here/../.." && pwd)"
lane="$(basename "$root")"
seed="${1:?usage: worldgen.sh <seed> <n> [--recall] [--no-keep] [--no-seed]}"
n="${2:?usage: worldgen.sh <seed> <n> [--recall] [--no-keep] [--no-seed]}"
shift 2 || true
recall=0; keep="${WORLDGEN_KEEP:-1}"; seedqueue="${WORLDGEN_SEED:-1}"
for a in "$@"; do case "$a" in
  --recall) recall=1;; --no-keep) keep=0;; --no-seed) seedqueue=0;; *) echo "worldgen: unknown option $a" >&2; exit 2;;
esac; done
[[ "$n" =~ ^[0-9]+$ ]] || { echo "worldgen: <n> is a count, not $n" >&2; exit 2; }
out="${WORLDGEN_DIR:-D:/path-tracing-target/worldgen}/$seed-$n"
target="${CARGO_TARGET_DIR:-D:/path-tracing-target/$lane}"
q="${QUEUE:-D:/path-tracing-target/queue}"
shrink_max="${WORLDGEN_SHRINK_MAX:-8}"
nature_jobs="${WORLDGEN_NATURE_JOBS:-4}"
sha() { sha256sum | cut -c1-16; }
start=$(date +%s)

rm -rf "${out:?}"; mkdir -p "$out"
run="$out/root/oracles/nature"          # the root the judge reads: the harness, the worlds, a clean ratchet
gen="$run/scenarios/gen"
mkdir -p "$run"
for f in judge.sh nature.sh run.sh recall.sh Nature.java RandomSupport.java; do cp "$here/$f" "$run/"; done
: > "$run/verdicts.txt"
if ! cmd //c "mklink /J $(cygpath -w "$out/root/engine") $(cygpath -w "$root/engine")" > /dev/null 2>&1; then
  ln -s "$root/engine" "$out/root/engine" || { echo "worldgen: cannot point $out/root/engine at $root/engine" >&2; exit 2; }
fi

# ---- 1. the worlds, from the seed alone ---------------------------------------------------------
# This run judges its own worlds, not the hand corpus: `judge.sh` builds the corpus with the
# `corpus.pl` beside it, so the root gets one that writes nothing. The ratchet is the corpus's job
# and is green in the worktree; a run of generated worlds is about what the generator found.
printf '1; # worldgen.sh judges the generated worlds; the corpus belongs to the worktree judge\n' > "$run/corpus.pl"
generated=$(perl "$here/worldgen.pl" "$seed" "$n" "$run/scenarios")
digest=${generated#*$'\t'}
# Sixteen families, not one directory: `queue.sh signature` walks the scenario root once per failure
# to find the world its parting is about, so a thousand worlds in one directory is a thousand walks
# of a thousand files. One perl process moves them (a shell loop is two spawns a world on Windows).
scenarios="$run/scenarios"
perl - "$scenarios" <<'PERL'
use File::Path qw(make_path); use File::Copy qw(move);
my $dir = shift;
opendir my $d, "$dir/gen" or die "worldgen: $dir/gen: $!\n";
my @f = sort grep { /\.txt$/ } readdir $d;
closedir $d;
open my $w, '>', "$dir/where.tsv" or die "worldgen: $dir/where.tsv: $!\n";
my $i = 0;
for my $f (@f) {
  my $fam = sprintf 'gen-%02d', $i++ % 16;
  make_path("$dir/$fam");
  move("$dir/gen/$f", "$dir/$fam/$f") or die "worldgen: move $f: $!\n";
  print $w "$f\t$fam\n";
}
close $w;
PERL
rmdir "$scenarios/gen"
declare -A where=()
while IFS=$'\t' read -r name dir; do where[$name]=$dir; done < "$scenarios/where.tsv"

# ---- 2. nature, in batches and as many JVMs as the machine is allowed ---------------------------
# A batch is 120 scenarios: nature hands its scenario paths to java on one command line and a JVM
# settles its regions once, so two thousand worlds are seventeen batches, six of them at a time. The
# judge then builds the law once and reads the cache for every world.
: > "$out/nature.log"; rm -f "$out"/batch-*
printf '%s\n' "$scenarios"/gen-*/*.txt | split -l 120 - "$out/batch-"
running=0
for f in "$out"/batch-*; do
  (
    mapfile -t part < "$f"
    # A work root of its own: nature's default is `nature-work/$$`, and a subshell keeps its parent's
    # pid, so two batches started here would trace into one directory and lose each other's traces.
    NATURE_WORK_ROOT="$out/nature-work/$(basename "$f")" bash "$here/nature.sh" "${part[@]}" > "$f.traces" 2>> "$out/nature.log"
  ) &
  running=$((running + 1))
  if [ "$running" -ge "$nature_jobs" ]; then wait; running=0; fi
done
wait
cat "$out"/batch-*.traces 2>/dev/null | sort > "$out/list.txt" || true
export PATH="/d/rust/cargo/bin:$PATH" RUSTUP_HOME="${RUSTUP_HOME:-D:/rust/rustup}" CARGO_HOME="${CARGO_HOME:-D:/rust/cargo}"
JUDGE_WORK="$out/judge" CARGO_TARGET_DIR="$target" bash "$run/judge.sh" > "$out/judge.log" 2>&1 || true
verdicts="$out/judge/verdicts.txt"
[ -s "$verdicts" ] || { echo "worldgen: the judge wrote no verdicts (see $out/judge.log)" >&2; exit 3; }
judge="$target/release/judge.exe"

# ---- 3. what nature and the law did -------------------------------------------------------------
# The rows of this run's own worlds, by the names it wrote: a count a stray scenario could move is
# a count not worth printing.
awk '{ n = $1; sub(/.*[\/\\]/, "", n); print n }' "$out/list.txt" | sort -u > "$out/names"
rows() { awk '{ sub(/\r$/, "") } /^[^ ]/ && NF >= 2 { print $1 "\t" $2 "\t" $0 }' "$1"; }
rows "$verdicts" > "$out/all.tsv"
awk -F'\t' 'FILENAME == ARGV[1] { keep[$0] = 1; next } ($1 in keep)' "$out/names" "$out/all.tsv" > "$out/rows.tsv"
count() { awk -F'\t' -v w="$1" '$2 == w' "$out/rows.tsv" | wc -l; }
np=$(count PASS); nf=$(count FAIL); ni=$(count INERT); nr=$(count REFUSED); nn=$(count NO-NATURE)
# The lines each world holds, once, so picking the smallest member is one pass and no spawn a world.
awk 'FNR == 1 { if (NR > 1) print n "\t" prev; prev = FILENAME; sub(/.*[\/\\]/, "", prev); n = 0 }
     { n++ }
     END { if (prev) print n "\t" prev }' "$scenarios"/gen-*/*.txt > "$out/lines.tsv"

# ---- 4. the groups: `queue.sh`'s own rule, eight rows at a time ----------------------------------
# A signature is `queue.sh signature`'s answer, never a second copy of the rule; the spawn is a second
# on Windows, so eight run at once and each gets an index file of its own (queue.sh's default index is
# keyed by the shell's pid, which every subshell here shares).
stub="$out/no-shrink.sh"
printf '#!/usr/bin/env bash\n# worldgen.sh shrinks a group once, in the run that found it\nexit 1\n' > "$stub"
i=0
while IFS=$'\t' read -r name word row; do
  i=$((i + 1))
  (
    sig=$(SCENARIO_DIRS="$(cygpath -u "$scenarios/${where[$name]}")" QUEUE_INDEX="$out/idx-$i" \
            bash "$here/queue.sh" signature "$name" "${row#* }" 2>/dev/null | head -1)
    [ -n "$sig" ] && printf '%s\t%s\n' "$name" "$sig" > "$out/sig-$i.tsv"
  ) &
  [ $((i % 8)) -ne 0 ] || wait
done < <(awk -F'\t' '$2 == "FAIL"' "$out/rows.tsv")
wait
cat "$out"/sig-*.tsv 2>/dev/null > "$out/sigs.tsv" || true
k=$(cut -f2 "$out/sigs.tsv" | sort -u | wc -l)
# Every signature the shared queue holds: an exact match, or the same parting seen in another world.
for f in "$q"/open/*.task "$q"/claimed/*.task.* "$q"/done/*.task.*; do
  [ -f "$f" ] || continue
  sed -n 's/^signature: //p' "$f" | head -1
done > "$out/queued.sig" || true
sed -E 's/ \[block=[^]]*\]$//' "$out/queued.sig" > "$out/queued.norm" || true
# One line per signature: the signature, how many worlds hold it, and the smallest of those worlds (a
# lane's world is no bigger than it has to be - the rule queue.sh's representative follows).
: > "$out/groups.tsv"
j=0
while IFS=$'\t' read -r sig members_n; do
  norm=${sig%% \[block=*}
  if grep -Fxq -- "$sig" "$out/queued.sig" || grep -Fxq -- "$norm" "$out/queued.norm"; then
    continue
  fi
  j=$((j + 1))
  rep=$(awk -F'\t' -v s="$sig" 'FILENAME == ARGV[1] { lines[$2] = $1; next } $2 == s { print lines[$1] "\t" $1 }' \
          "$out/lines.tsv" "$out/sigs.tsv" | sort -n | head -1 | cut -f2)
  printf '%s\t%s\t%s\n' "$sig" "$members_n" "$rep" >> "$out/groups.tsv"
done < <(cut -f2 "$out/sigs.tsv" | sort | uniq -c | awk '{ print substr($0, index($0, $2)) "\t" $1 }')
# most-hit first: a shrink is minutes, so spend it where the generator keeps landing
sort -t$'\t' -k2,2nr -o "$out/groups.tsv" "$out/groups.tsv" 2>/dev/null || true

# ---- 5. the new ones: shrink, keep the smallest world, seed the task ------------------------------
shrunk=0; seeded=0
if [ "$keep" = 1 ] && [ -s "$out/groups.tsv" ]; then
  mkdir -p "$here/scenarios/found"
  : > "$out/keepers.list"
  while IFS=$'\t' read -r sig members_n rep; do
    [ "$shrunk" -lt "$shrink_max" ] || break
    [ -n "$rep" ] && [ -f "$scenarios/${where[$rep]}/$rep" ] || continue
    echo "worldgen: shrinking $rep ($members_n worlds hold this signature)" >&2
    if bash "$here/shrink.sh" "$scenarios/${where[$rep]}/$rep" > "$out/shrink-$rep.log" 2>&1; then
      min="$here/scenarios/shrunk/${rep%.txt}-min.txt"
      if [ -f "$min" ]; then
        mv "$min" "$here/scenarios/found/"
        shrunk=$((shrunk + 1))
        echo "$here/scenarios/found/$(basename "$min")" >> "$out/keepers.list"
      fi
    fi
  done < "$out/groups.tsv"
  # The keepers judged as the judge will read them from now on: their own rows, not the world's.
  if [ -s "$out/keepers.list" ]; then
    bash "$here/nature.sh" $(cat "$out/keepers.list") > "$out/keepers.traces" 2>> "$out/nature.log" || true
    "$judge" --batch "$out/keepers.traces" 2>/dev/null \
      | awk '{ sub(/\r$/, "") } /^[^ ]/ && NF >= 2 && $2 == "FAIL" { print }' > "$out/keepers.rows" || true
    if [ "$seedqueue" = 1 ] && [ -s "$out/keepers.rows" ]; then
      SCENARIO_DIRS="$(cygpath -u "$here/scenarios")" QUEUE="$q" SHRINK="$stub" \
        bash "$here/queue.sh" seed "$out/keepers.rows" > "$out/seed.log" 2>&1 || true
      seeded=$(sed -n 's/^queue: seeded \([0-9]*\) new groups.*/\1/p' "$out/seed.log" | head -1)
      seeded=${seeded:-0}
    fi
  fi
fi
# ---- 6. the control: the mutants, over these worlds instead of the hand corpus -------------------
if [ "$recall" = 1 ]; then
  echo "worldgen: recall over the generated worlds ($n worlds, 12 mutants, $nature_jobs builds at most)" >&2
  RECALL_WORK="$out/recall" CARGO_TARGET_DIR="$target" bash "$run/recall.sh" > "$out/recall.log" 2>&1 || true
  grep -E "^recall: [0-9]+/[0-9]+" "$out/recall.log" | tail -1 || echo "recall: (see $out/recall.log)"
fi

# ---- 7. the line ---------------------------------------------------------------------------------
wall=$(( $(date +%s) - start ))
echo "worlds $n; fail $nf; signatures $k (new $j not in the queue)"
echo "worlds: seed $seed, digest $digest; pass $np, inert $ni, refused $nr, no-nature $nn"
if [ "$keep" = 0 ]; then
  echo "worlds: --no-keep, nothing shrunk or kept"
elif [ "$shrunk" -gt 0 ]; then
  echo "kept: $shrunk of $j new shrunk into oracles/nature/scenarios/found/, $seeded queued (cap $shrink_max)"
else
  echo "kept: none of $j new shrunk"
fi
printf 'wall: %dm %02ds\n' $((wall / 60)) $((wall % 60))
echo "worlds: this run's files under $out"
