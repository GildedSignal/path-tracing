#!/usr/bin/env bash
# Shrink: a failing scenario to the smallest world that still parts the same way, so a port lane's
# task is a few blocks and one parting.
#
# usage: oracles/nature/shrink.sh <scenario.txt>...
#        prints the path of <name>-min.txt it wrote into oracles/nature/scenarios/shrunk/
#
# The signature is the first parting with its numbers, coordinates and parenthesised states
# replaced: queue.sh's rule, reused here and never a second one. Delta debugging over the
# scenario's lines (build lines, `at` lines as units; a `fill` is then replaced by a half or a
# quarter of itself), then `ticks` down to the parting's tick plus a few. Every candidate is a new
# scenario text, judged by nature (`nature.sh`, cached: a text is paid once, ever) and by the law
# (`judge --batch`), and kept only when its first parting has the same signature.
#
# SHRINK_WORK moves the scratch dir; SHRINK_MAX_ROUNDS caps the rounds per scenario (default 24).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
lane="$(basename "$root")"
work="${SHRINK_WORK:-D:/path-tracing-target/shrink-$lane}"
out="$here/scenarios/shrunk"
rounds_max="${SHRINK_MAX_ROUNDS:-24}"
target_dir="${CARGO_TARGET_DIR:-D:/path-tracing-target/$lane}"
bin="$target_dir/release/judge.exe"
mkdir -p "$work" "$out"

# ---- the size of a scenario: the lines a lane reads and the cells nature builds ----------------
# lines: every line that is not a comment. blocks: the cells written, a `set` is one and a `fill`
# is its box (an `at` op counts the same as a build op).
metrics_all() { # <scenario>... -> "<path> <lines> <blocks>" per file
  awk '{ sub(/\r$/, "") }
       /^[ \t]*#/ { next }
       NF == 0 { next }
       { lines++
         if ($1 == "set") cells += 1
         else if ($1 == "fill") cells += ($5 - $2 + 1) * ($6 - $3 + 1) * ($7 - $4 + 1)
         else if ($1 == "at" && $3 == "set") cells += 1
         else if ($1 == "at" && $3 == "fill") cells += ($7 - $4 + 1) * ($8 - $5 + 1) * ($9 - $6 + 1)
       }
       ENDFILE { print FILENAME "\t" (lines + 0) "\t" (cells + 0); lines = 0; cells = 0 }' "$@"
}

# ---- the signature: queue.sh's rule, verbatim -------------------------------------------------
# A verdict line's first field is dropped, then `#t<pos>:` becomes `:`, parenthesised states go,
# every number becomes `#`, and everything from `; ` on goes. The same defect seen in many worlds
# is one signature, one task.
sig_awk() { # one verdict line in $0; prints the signature
  awk -v OFS='' '{ rest = $0; sub(/^[^ ]+ /, "", rest); sig = rest
                   gsub(/#t[^:]*:/, ":", sig); gsub(/\([^)]*\)/, "", sig)
                   gsub(/-?[0-9][0-9a-fx.e+-]*/, "#", sig); sub(/; .*/, "", sig); print sig }'
}

# ---- the law, built once per worktree ---------------------------------------------------------
# The same discipline as judge.sh: at most BUILD_SLOTS builds at once (a slot is a directory on D:,
# taken by mkdir), and a worktree whose judge is newer than every law source builds nothing.
build_judge() {
  if [ -f "$bin" ] && [ -z "$(find "$root/engine/law" \( -name '*.rs' -o -name 'Cargo.toml' \) -newer "$bin" -print -quit)" ]; then
    return 0
  fi
  local slots="${BUILD_SLOTS:-3}" lockroot="D:/path-tracing-target/build-slots" slot="" i
  mkdir -p "$lockroot"
  while [ -z "$slot" ]; do
    for i in $(seq 1 "$slots"); do
      if mkdir "$lockroot/$i" 2>/dev/null; then slot="$lockroot/$i"; echo "$lane $$" > "$slot/owner"; break; fi
      if [ -n "$(find "$lockroot/$i" -maxdepth 0 -mmin +10 2>/dev/null)" ]; then rm -rf "$lockroot/$i"; fi
    done
    [ -n "$slot" ] || sleep 2
  done
  echo "shrink: building the judge ($target_dir)" >&2
  local ok=0
  PATH="/d/rust/cargo/bin:$PATH" RUSTUP_HOME="${RUSTUP_HOME:-D:/rust/rustup}" CARGO_HOME="${CARGO_HOME:-D:/rust/cargo}" \
    CARGO_BUILD_JOBS=3 CARGO_TARGET_DIR="$target_dir" \
    cargo build -q --release --manifest-path "$root/engine/law/Cargo.toml" --bin judge || ok=$?
  rm -rf "$slot"
  return $ok
}

# ---- one scenario -----------------------------------------------------------------------------
# The current model of the world: `cur` holds its lines; `round_dir` the candidates of a round;
# every candidate is written as a file because nature and the judge both take a path, and its
# header carries the scenario's name and the round, so no two candidates ever share a text.
ci=0
add_cand() { # $1 kind, stdin: the candidate's lines
  local body="$round_dir/body" digest
  cat > "$body"
  # `box` and `ticks` are the frame, not the world: a scenario without them is not a scenario a
  # lane can play (nothing is traced, or nothing is ticked), and its verdict would say nothing.
  if ! grep -q '^box ' "$body" || ! grep -q '^ticks ' "$body"; then return 0; fi
  digest=$(md5sum < "$body" | cut -d' ' -f1)
  grep -qxF "$digest" "$seen" && return 0
  echo "$digest" >> "$seen"
  ci=$((ci + 1))
  local f="$round_dir/c-$stem-r$R-$ci.txt"
  { printf '# %s r%s c%s %s\n' "$stem" "$R" "$ci" "$1"; cat "$body"; } > "$f"
  printf '%s\t%s\t%s\n' "$ci" "$1" "$f" >> "$round_dir/cand.tsv"
}

drop_range() { # $1 first line (1-based), $2 how many: print `cur` without them
  local k
  for ((k = 0; k < n; k++)); do
    if ((k + 1 >= $1 && k + 1 < $1 + $2)); then continue; fi
    printf '%s\n' "${cur[k]}"
  done
}

replace_line() { # $1 line (1-based), $2 its new text
  local k
  for ((k = 0; k < n; k++)); do
    if ((k + 1 == $1)); then printf '%s\n' "$2"; else printf '%s\n' "${cur[k]}"; fi
  done
}

# A `fill` (build or `at`) along its longest axis, cut into `g` pieces: each piece keeps the line
# count and writes fewer cells, so a piece that still parts shrinks the world at no cost in lines.
fill_pieces() { # $1 line, $2 granularity
  awk -v L="$1" -v g="$2" 'BEGIN {
    if (split(L, w, /[ \t]+/) < 8) exit
    if (w[1] == "fill") { pre = "fill"; b = 2 }
    else if (w[1] == "at" && w[3] == "fill") { pre = "at " w[2] " fill"; b = 4 }
    else exit
    x0 = w[b] + 0; y0 = w[b+1] + 0; z0 = w[b+2] + 0
    x1 = w[b+3] + 0; y1 = w[b+4] + 0; z1 = w[b+5] + 0; st = w[b+6]
    ex = x1 - x0 + 1; ey = y1 - y0 + 1; ez = z1 - z0 + 1
    if (ex >= ey && ex >= ez) ax = 1; else if (ey >= ez) ax = 2; else ax = 3
    len = ax == 1 ? ex : (ax == 2 ? ey : ez)
    if (len < g) exit
    for (p = 0; p < g; p++) {
      lo = int(p * len / g); hi = int((p + 1) * len / g) - 1
      if (hi < lo) continue
      if (ax == 1) print pre " " (x0 + lo) " " y0 " " z0 " " (x0 + hi) " " y1 " " z1 " " st
      else if (ax == 2) print pre " " x0 " " (y0 + lo) " " z0 " " x1 " " (y0 + hi) " " z1 " " st
      else print pre " " x0 " " y0 " " (z0 + lo) " " x1 " " y1 " " (z0 + hi) " " st
    }
  }'
}

# nature for every candidate in one server (its fixed cost is a JVM and a world, not a scenario),
# then the law on all of them at once. Both keep the list's order.
nature_runs=0
judge_round() { # $1 the round's dir; the list is its cand.tsv
  local pairs="$1/pairs.txt" verd="$1/verd.txt"
  local files=()
  while IFS=$'\t' read -r _ _ f; do files+=("$f"); done < "$1/cand.tsv"
  nature_runs=$((nature_runs + ${#files[@]}))
  if ! bash "$here/nature.sh" "${files[@]}" > "$pairs" 2> "$1/nature.err"; then
    echo "shrink: nature failed on $stem round $R; retrying once" >&2
    sleep 5
    bash "$here/nature.sh" "${files[@]}" > "$pairs" 2>> "$1/nature.err"
  fi
  # One verdict line per candidate, in order: the partings the judge indents under a FAIL are not
  # verdicts, and pasting them onto the candidates would read one candidate's verdict as another's.
  local tries=0 ncand nverd
  ncand=${#files[@]}
  while :; do
    "$bin" --batch "$pairs" 2> "$1/judge.err" | grep -v '^ ' > "$verd" || true
    nverd=$(grep -c '' "$verd" || true)
    [ "$nverd" = "$ncand" ] && break
    tries=$((tries + 1))
    if [ $tries -ge 2 ]; then echo "shrink: $stem round $R: $ncand candidates, $nverd verdicts" >&2; return 1; fi
  done
  return 0
}

# The best candidate that keeps the signature and is strictly smaller than `cur` (fewer lines
# first, then fewer cells), or nothing.
pick_best() { # $1 round dir
  local files=()
  while IFS=$'\t' read -r _ _ f; do files+=("$f"); done < "$1/cand.tsv"
  metrics_all "${files[@]}" | cut -f2,3 > "$1/met.tsv"
  paste -d'\t' "$1/cand.tsv" "$1/verd.txt" "$1/met.tsv" |
    awk -F'\t' -v tgt="$target_sig" -v cl="$cur_lines" -v cb="$cur_cells" '
      { if ($4 !~ / /) next
        word = $4; sub(/^[^ ]+ /, "", word); sub(/ .*/, "", word)
        if (word == "PASS" || word == "INERT" || word == "NO-NATURE") next
        sig = $4; sub(/^[^ ]+ /, "", sig)
        gsub(/#t[^:]*:/, ":", sig); gsub(/\([^)]*\)/, "", sig)
        gsub(/-?[0-9][0-9a-fx.e+-]*/, "#", sig); sub(/; .*/, "", sig)
        if (sig != tgt) next
        l = $5 + 0; b = $6 + 0
        if (!(l < cl || (l == cl && b < cb))) next
        if (!found || l < bl || (l == bl && b < bb)) { found = 1; bl = l; bb = b; bf = $3; bk = $2 }
      }
      END { if (found) print bf "\t" bl "\t" bb "\t" bk }'
}

# The tick the parting happens at, read from the parting itself: `... parts at tick 23 ...`.
parting_tick() { sed -n 's/.*at tick \([0-9][0-9]*\).*/\1/p' <<< "$1" | head -1; }

shrink_one() {
  local src="$1"
  local name="${src##*/}"
  local stem="${name%.txt}"

  local dir="$work/$stem"
  rm -rf "$dir"; mkdir -p "$dir"
  local cur=() k R=0 n=0
  mapfile -t cur < <(sed -e 's/\r$//' "$src" | grep -v '^[[:space:]]*#' | grep -v '^[[:space:]]*$')
  local src_lines=${#cur[@]} src_cells
  src_cells=$(metrics_all "$src" | cut -f3)
  echo "shrink: $name: $src_lines lines, $src_cells cells at the start" >&2

  # The source, judged fresh: its verdict is the signature every candidate must keep.
  mkdir -p "$dir/src"; printf '%s\n' "${cur[@]}" > "$dir/src/$name"
  R=0; round_dir="$dir/src"; : > "$round_dir/cand.tsv"; seen="$dir/.seen"; : > "$seen"; ci=0
  printf '0\tsource\t%s\n' "$dir/src/$name" > "$round_dir/cand.tsv"
  judge_round "$round_dir" || { echo "shrink: $name: the judge did not answer for the source" >&2; return 1; }
  local src_verdict; src_verdict=$(head -1 "$round_dir/verd.txt")
  local word="${src_verdict#* }"; word="${word%% *}"
  if [ "$word" = "PASS" ] || [ "$word" = "INERT" ] || [ "$word" = "NO-NATURE" ]; then
    echo "shrink: $name is $word: nothing to shrink" >&2
    return 1
  fi
  target_sig=$(printf '%s\n' "$src_verdict" | sig_awk)
  local tick; tick=$(parting_tick "${src_verdict#* }")
  echo "shrink: $name parts at tick ${tick:-?}: $target_sig" >&2
  cur_lines=$src_lines; cur_cells=$src_cells

  # Rounds: drop a contiguous chunk of the lines (a half, a quarter, an eighth, a sixteenth), drop
  # one line, or cut a fill down to a piece. Coarse before fine: a 290-line scenario must not pay
  # 290 nature runs a round for the single-line pass, so that pass waits until the world is small.
  # The best keeper of the round becomes the new world; a round that finds nothing ends the loop.
  local best
  while ((R < rounds_max)); do
    R=$((R + 1))
    round_dir="$dir/r$R"; mkdir -p "$round_dir"; : > "$round_dir/cand.tsv"; ci=0
    n=${#cur[@]}
    local size from
    for size in $(((n + 1) / 2)) $(((n + 3) / 4)) $(((n + 7) / 8)) $(((n + 15) / 16)); do
      if ((size < 1 || size >= n)); then continue; fi
      for ((from = 1; from <= n; from += size)); do
        add_cand "drop-$size" < <(drop_range $from $size)
      done
    done
    if ((n <= 24)); then
      for ((k = 1; k <= n; k++)); do add_cand drop-line < <(drop_range $k 1); done
    fi
    for ((k = 1; k <= n; k++)); do
      local piece
      for g in 2 4; do
        while IFS= read -r piece; do
          if [ -n "$piece" ]; then add_cand "fill/$g" < <(replace_line $k "$piece"); fi
        done < <(fill_pieces "${cur[k - 1]}" $g)
      done
    done
    if [ ! -s "$round_dir/cand.tsv" ]; then break; fi
    judge_round "$round_dir" || return 1
    best=$(pick_best "$round_dir")
    if [ -z "$best" ]; then echo "shrink: $stem round $R: nothing smaller keeps the signature" >&2; break; fi
    local bf bl bb bk
    IFS=$'\t' read -r bf bl bb bk <<< "$best"
    mapfile -t cur < <(sed -e 's/\r$//' "$bf" | grep -v '^[[:space:]]*#' | grep -v '^[[:space:]]*$')
    cur_lines=$bl; cur_cells=$bb
    echo "shrink: $stem round $R: $bk -> $bl lines, $bb cells" >&2
  done

  # The ticks: down to the parting's tick plus a few, the smallest that still parts the same way.
  # A REFUSED verdict is a reading of the text, not of a tick, so there the smallest that still
  # refuses wins.
  local tk=""
  tk=$(awk '/^[ \t]*ticks[ \t]/ { print $2; exit }' <<< "$(printf '%s\n' "${cur[@]}")")
  if [ -n "$tk" ]; then
    R=$((R + 1)); round_dir="$dir/r$R"; mkdir -p "$round_dir"; : > "$round_dir/cand.tsv"; ci=0
    n=${#cur[@]}
    local g=0 want=0 k2=0
    for g in 0 1 2 3 4 6 8 12 16; do
      want=$((${tick:-0} + g))
      if ((want < 1 || want >= tk)); then continue; fi
      for ((k2 = 1; k2 <= n; k2++)); do
        if [[ "${cur[k2 - 1]}" =~ ^[[:space:]]*ticks[[:space:]] ]]; then
          add_cand "ticks:$want" < <(replace_line $k2 "ticks $want")
        fi
      done
    done
    if [ -s "$round_dir/cand.tsv" ]; then
      judge_round "$round_dir" || return 1
      local tickbest=""
      tickbest=$(paste -d'\t' "$round_dir/cand.tsv" "$round_dir/verd.txt" |
        awk -F'\t' -v tgt="$target_sig" '
          { word = $4; sub(/^[^ ]+ /, "", word); sub(/ .*/, "", word)
            if (word == "PASS" || word == "INERT" || word == "NO-NATURE") next
            sig = $4; sub(/^[^ ]+ /, "", sig)
            gsub(/#t[^:]*:/, ":", sig); gsub(/\([^)]*\)/, "", sig)
            gsub(/-?[0-9][0-9a-fx.e+-]*/, "#", sig); sub(/; .*/, "", sig)
            if (sig != tgt) next
            v = $2; sub(/^ticks:/, "", v)
            if (!found || v + 0 < bv + 0) { found = 1; bv = v; bf = $3; }
          }
          END { if (found) print bf "\t" bv }')
      if [ -n "$tickbest" ]; then
        local tfile tval
        tfile=$(cut -f1 <<< "$tickbest")
        tval=$(cut -f2 <<< "$tickbest")
        mapfile -t cur < <(sed -e 's/\r$//' "$tfile" | grep -v '^[[:space:]]*#' | grep -v '^[[:space:]]*$')
        cur_lines=${#cur[@]}; cur_cells=$(metrics_all "$tfile" | cut -f3)
        echo "shrink: $stem ticks $tk -> $tval (parting at ${tick:-none})" >&2
      fi
    fi
  fi

  # Write it where the queue reads it, and prove it fresh: the file as a lane gets it, judged by
  # nature and the law with nothing from the loop.
  local final="$out/$stem-min.txt" had=0
  if [ -f "$final" ]; then cp "$final" "$dir/final.bak"; had=1; fi
  {
    printf '# %s-min: the smallest world that still parts where %s.txt does (oracles/nature/shrink.sh)\n' "$stem" "$stem"
    printf '# signature: %s\n' "$target_sig"
    printf '# source: %s lines, %s cells; here: %s lines, %s cells\n' "$src_lines" "$src_cells" "$cur_lines" "$cur_cells"
    printf '%s\n' "${cur[@]}"
  } > "$final"
  mkdir -p "$dir/final"; round_dir="$dir/final"; : > "$round_dir/cand.tsv"
  printf '0\tfinal\t%s\n' "$final" > "$round_dir/cand.tsv"
  local final_sig=""
  if judge_round "$round_dir"; then final_sig=$(printf '%s\n' "$(head -1 "$round_dir/verd.txt")" | sig_awk); fi
  if [ "$final_sig" != "$target_sig" ]; then
    echo "shrink: $final did not keep the signature when judged fresh: ${final_sig:-no verdict}" >&2
    if [ $had = 1 ]; then mv -f "$dir/final.bak" "$final"; else rm -f "$final"; fi
    return 1
  fi
  echo "shrink: $stem.txt $src_lines lines/$src_cells cells -> $cur_lines lines/$cur_cells cells ($(basename "$final")); $R rounds, $nature_runs nature runs"
  echo "$final"
}

[ $# -gt 0 ] || { echo "usage: oracles/nature/shrink.sh <scenario.txt>..." >&2; exit 2; }
build_judge || { echo "shrink: the law did not build" >&2; exit 1; }
failed=0
for src in "$@"; do
  target_sig=""; cur_lines=0; cur_cells=0; nature_runs=0
  shrink_one "$src" || failed=$((failed + 1))
done
exit $((failed > 0))
