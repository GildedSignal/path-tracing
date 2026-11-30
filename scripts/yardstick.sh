#!/usr/bin/env bash
# The one instrument for every number the docs print. A number in README.md or map/ is legal in
# exactly three ways, and a command produced it in two of them:
#
#   quoted     inside `<!-- meter:source:key -->text<!-- /meter -->`, byte-equal to the reading a
#              command in `scripts/meters/` recorded — the command's own text;
#   live       the `<!-- yardstick -->` … `<!-- /yardstick -->` block, computed every run (the law's
#              lines, its judged fraction, its witness rows), so it cannot be stale;
#   proposal   the line carries `<!-- proposal -->`: no command here produces this number. It is a
#              claim (a Fermi floor, a flight's clock, another job's figure), kept true by its
#              author, and this instrument says so out loud instead of pretending to check it.
#
#   scripts/yardstick.sh                 print the line the docs carry
#   scripts/yardstick.sh --check         fail unless every guard below holds
#   scripts/yardstick.sh --record NAME   run `scripts/meters/NAME` and record what it printed
#   scripts/yardstick.sh --meters        every reading, its source file and its last recording
#
# `--check` guards, in order:
#   1. the line: every doc that carries the block carries it byte for byte, unless
#      `scripts/yardstick.debt` records that doc's block as stale (`file<TAB>block`), a record that
#      may only fall: the doc that agrees with the line may not stay recorded;
#   2. the readings: every span equals its recorded reading, and names a reading that exists;
#   3. the claims: a numeric claim outside every span needs `<!-- proposal -->` on its line;
#      a doc still printing unmarked numbers is a debt, and `scripts/yardstick.debt` records how
#      many lines each such doc has. The count may only fall: a number nobody produces arriving in
#      *any* doc fails the commit, wherever that doc stands, and a count that fell below the record
#      fails until the record falls with it. A doc absent from the file must print none;
#   4. the rows: witnesses never fall below `scripts/witnesses.floor`, and never rise above it
#      without the floor rising in the same commit. Rows are data; a deletion is proven by
#      verdicts alone.
#
# What is counted, per map/principles.md 21: the law's lines *with the tests* (`--with-tests`:
# `src/` including its `#[cfg(test)]` items, `tests/`, and `build.rs`), so moving a test cannot
# shrink the number; the witness rows (`tests/data/*.tsv`, non-blank and not a `#` header — a header
# is a cite or a column list, never a row), counted twice and required to agree: once here and once by
# the walker, `scripts/law-judged.pl`, whose rule is `tests/support/walk.rs`'s own, so an assertion on
# a table's total and the total this line quotes cannot be one apart; and the judged fraction, the src
# lines a table-reading test names (`scripts/law-judged.pl`), a floor by name. Beside it, how many
# tables a row-count assertion that names its table protects: a control, not evidence. A metric the
# evidence can be deleted to improve is not a metric. Never a reward.
#
# What is *not* audited, named so it is not mistaken for covered: a number with no unit and no `T =`
# in front of it (`S225` turns, section numbers, coordinates, a jar's sha); a proposal's number, by
# construction; and the docs `scripts/yardstick.debt` still lists, whose claims are counted but not
# yet quoted. The debt may only fall, and the last line of `--check` prints how far it has to go.
#
# `YARDSTICK_ROOT` points the instrument at another tree; `scripts/yardstick-selftest.sh` uses it to
# prove the gate on a fixture, and nothing else does.
set -euo pipefail
self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
cd "${YARDSTICK_ROOT:-$(git rev-parse --show-toplevel)}"

# --------------------------------------------------------------------------------------------------
# 1. The line: the law's size, what judges it, and the rows that may not fall.

read -r src_counted src_code src_test < <(perl scripts/law-lines.pl --with-tests)
read -r tst_counted _unused < <(perl scripts/law-lines.pl --with-tests $(find engine/law/tests -name '*.rs' | sort))
read -r build_counted _unused < <(perl scripts/law-lines.pl --with-tests engine/law/build.rs)
read -r judged judged_base judged_pct protected _tables walked < <(perl scripts/law-judged.pl --fields)
tables=$(ls engine/law/tests/data/*.tsv | wc -l)
rows=$(cat engine/law/tests/data/*.tsv | grep -v '^[[:space:]]*$' | grep -cv '^[[:space:]]*#' || true)
floor=$(grep -v '^[[:space:]]*$' scripts/witnesses.floor 2>/dev/null | head -1 | tr -d '\r' || true)
lines=$((src_counted + tst_counted + build_counted))
code=$((src_code + build_counted))
tests=$((src_test + tst_counted))
files=$(find engine/law -name '*.rs' | wc -l)
for v in "$src_counted" "$src_code" "$tst_counted" "$build_counted" "$judged" "$judged_base" "$rows" "$floor" "$walked"; do
  case $v in ''|*[!0-9]*) echo "yardstick: the instruments printed '$v', so there is no line to quote" >&2; exit 2;; esac
done
line="law $lines lines with the tests ($code code, $tests test), $files files; judged $judged of $judged_base ($judged_pct%); witnesses $rows rows in $tables tables, floor $floor, $protected count-protected"

# --------------------------------------------------------------------------------------------------
# 2. The readings: what each command in scripts/meters/ printed when it was last recorded.

reading_file=$(mktemp) ; trap 'rm -f "$reading_file"' EXIT
sources=()
for meter in scripts/meters/*; do
  [ -e "$meter" ] || { echo "yardstick: scripts/meters/ is empty, so there is no reading to quote" >&2; exit 2; }
  source=$(basename "$meter")
  sources+=("$source")
  block=$(sed -n '/^# >>> reading$/,/^# <<< reading$/p' "$meter" | sed '1d;$d' | tr -d '\r')
  if [ -z "$block" ]; then
    echo "yardstick: scripts/meters/$source has no '# >>> reading' block, so nothing can quote it" >&2; exit 2
  fi
  while IFS= read -r row; do
    case $row in ''|'#'*) continue;; esac
    case $row in
      *=*) key=$(printf '%s' "${row%% = *}" | sed 's/[[:space:]]*$//'); value=${row#* = }
           case $key in ''|*[!A-Za-z0-9._-]*) echo "yardstick: scripts/meters/$source records a malformed key '$key'" >&2; exit 2;; esac
           printf '%s\t%s\t%s\n' "$source" "$key" "$value" >> "$reading_file";;
      *) echo "yardstick: scripts/meters/$source records '$row', which is not 'key = text'" >&2; exit 2;;
    esac
  done <<< "$block"
done

if [ "${1:-}" = "--record" ]; then
  shift
  want=("$@")
  [ ${#want[@]} -gt 0 ] || want=("${sources[@]}")
  for source in "${want[@]}"; do
    meter="scripts/meters/$source"
    [ -f "$meter" ] || { echo "yardstick: no such meter: $source (have: ${sources[*]})" >&2; exit 2; }
    before=$(sed -n '/^# >>> reading$/,/^# <<< reading$/p' "$meter" | sed '1d;$d' | tr -d '\r')
    out=$(bash "$meter") || { echo "yardstick: $meter failed, so there is nothing to record" >&2; exit 2; }
    if printf '%s\n' "$out" | grep -qv '^[A-Za-z0-9._-]* = .\+'; then
      echo "yardstick: $meter printed a line that is not 'key = text', so there is nothing to record:" >&2
      printf '%s\n' "$out" | grep -v '^[A-Za-z0-9._-]* = .\+' | head -5 >&2
      exit 2
    fi
    YARD_BLOCK=$out perl -e '
      my $file = shift;
      open my $fh, "<", $file or die "$file: $!\n"; my @in = <$fh>; close $fh;
      open my $out, ">", $file or die "$file: $!\n";
      my $in_block = 0; my $wrote = 0;
      for my $l (@in) {
        if ($l =~ /^# >>> reading\s*$/) { print $out $l; print $out "$_\n" for split /\n/, $ENV{YARD_BLOCK}; $in_block = 1; $wrote++; next }
        if ($l =~ /^# <<< reading\s*$/) { $in_block = 0; print $out $l; next }
        print $out $l unless $in_block;
      }
      close $out;
      die "$file: no reading markers\n" unless $wrote;
    ' "$meter"
    echo "yardstick: recorded $source from bash $meter"
    printf '%s\n' "$out" | while IFS= read -r row; do
      case $row in recorded*|n\ =*) continue;; esac
      old=$(printf '%s\n' "$before" | grep -F -- "${row%% = *} = " | head -1 || true)
      [ "$old" = "$row" ] || echo "  was: ${old:-<not recorded>}"
      echo "  now: $row"
    done
  done
  # A reading that moved leaves every doc quoting it stale, and that is a failure, not a note: the
  # recording and the doc that carries the number belong in one commit.
  exec bash "$self" --check
fi

if [ "${1:-}" = "--meters" ]; then
  for source in "${sources[@]}"; do
    echo "scripts/meters/$source"
    sed -n '/^# >>> reading$/,/^# <<< reading$/p' "scripts/meters/$source" | sed '1d;$d' | tr -d '\r' | sed 's/^/  /'
  done
  exit 0
fi

case ${1:-} in
  --check|--check-staged) ;;
  *) echo "$line"; exit 0 ;;
esac

# --------------------------------------------------------------------------------------------------
# 3. --check

fail=0

# 3a. The rows: data, so the record may only go up, and a fall is not a rewrite of the number,
# it is the shape of a deletion. Two instruments count them — a grep here and the walker in
# `scripts/law-judged.pl` — because one rule counted a `#` header as a row and the other did not, and
# a table's total was then one number in the line and another in the assertion meant to pin it. A
# disagreement is a defect in the instrument, not a number to re-quote.
if [ "$rows" != "$walked" ]; then
  echo "yardstick: the two row rules disagree: the grep counts $rows rows, the walker counts $walked." >&2
  echo "  A row is what engine/law/tests/support/walk.rs says it is: not blank, not opening with '#'." >&2
  echo "  A header is a cite or a column list, never a row; until both instruments say so, one of them" >&2
  echo "  is counting lines and the count assertion on a table's total is off by the headers it has." >&2
  fail=1
fi
if [ "$rows" -lt "$floor" ]; then
  echo "yardstick: witnesses fell to $rows rows, below the floor of $floor. Rows are data, so a" >&2
  echo "deletion is proven by verdicts alone, never by lowering the floor." >&2
  fail=1
elif [ "$rows" -gt "$floor" ]; then
  echo "yardstick: witnesses rose to $rows rows; raise the floor in scripts/witnesses.floor to" >&2
  echo "$rows in the same commit, so the record only ever goes up." >&2
  fail=1
fi

# 3b. The line: every doc that carries the block carries this line, byte for byte. A doc whose block
# is stale is a failure, unless `scripts/yardstick.debt` records it as `block` — the one place a stale
# block may stand still, and it may only fall: a doc whose block agrees with the line may not stay
# recorded.
docs=()
for doc in README.md map/*.md map/detail/*.md; do [ -f "$doc" ] && docs+=("$doc"); done
block_debt=0
for doc in "${docs[@]}"; do
  [ -f "$doc" ] || continue
  blocks=$(grep -c '<!-- yardstick -->' "$doc" || true)
  [ "$blocks" -gt 0 ] || continue
  if [ "$blocks" -gt 1 ]; then
    echo "yardstick: $doc carries the yardstick block $blocks times; it quotes the line once" >&2
    fail=1; continue
  fi
  recorded=$(awk -F'\t' -v f="$doc" '!/^[[:space:]]*#/ && $1==f && $2=="block"{print "block"}' scripts/yardstick.debt 2>/dev/null | head -1 | tr -d '\r')
  quoted=$(sed -n '/<!-- yardstick -->/,/<!-- \/yardstick -->/p' "$doc" | sed '1d;$d' | sed 's/^[[:space:]]*//' | tr -d '\r' | sed 's/[[:space:]]*$//')
  if [ "$quoted" != "$line" ]; then
    if [ "$recorded" = block ]; then
      block_debt=$((block_debt + 1))
      echo "yardstick: $doc quotes an older line, recorded in scripts/yardstick.debt; run the line" >&2
      echo "  it prints today into it and drop the 'block' line in the same commit:" >&2
      echo "  $line" >&2
    else
      echo "yardstick: $doc quotes" >&2
      echo "  ${quoted:-<nothing>}" >&2
      echo "but the law measures" >&2
      echo "  $line" >&2
      fail=1
    fi
  elif [ "$recorded" = block ]; then
    echo "yardstick: $doc quotes the line, but scripts/yardstick.debt still records its block as stale." >&2
    echo "  Drop that line in this commit, so the record only ever falls." >&2
    fail=1
  fi
done

# 3b'. The port's line: a doc that carries the port block carries what scripts/port.sh prints today,
# so the meter and the instrument cannot disagree about a number either doc quotes. Same shape as
# the line above: computed every run, never stale.
portout=$(bash scripts/port.sh 2>/dev/null) || portout=""
for doc in "${docs[@]}"; do
  [ -f "$doc" ] || continue
  n=$(grep -c '<!-- port -->' "$doc" || true)
  [ "${n:-0}" -gt 0 ] || continue
  if [ "$n" -gt 1 ]; then
    echo "yardstick: $doc carries the port block $n times; it quotes the meter once" >&2
    fail=1; continue
  fi
  if [ -z "$portout" ]; then
    echo "yardstick: $doc carries the port block but scripts/port.sh prints nothing" >&2
    fail=1; continue
  fi
  quoted=$(sed -n '/<!-- port -->/,/<!-- \/port -->/p' "$doc" | sed '1d;$d' | sed 's/^[[:space:]]*//' | tr -d '\r' | sed 's/[[:space:]]*$//')
  if [ "$quoted" != "$portout" ]; then
    echo "yardstick: $doc quotes a port line the meter does not print:" >&2
    echo "  ${quoted:-<nothing>}" >&2
    echo "but scripts/port.sh prints" >&2
    echo "  $portout" >&2
    fail=1
  fi
done

# 3c. The readings and the claims, doc by doc.
audit=$(perl scripts/yardstick-docs.pl "$reading_file" "${docs[@]}" || true)
spans=$(printf '%s\n' "$audit" | awk -F'\t' '$1=="SPAN"{print $2":"$3": "$4}' | grep . || true)
if [ -n "$spans" ]; then
  echo "yardstick: a doc prints a number its command does not:" >&2
  printf '%s\n' "$spans" | sed 's/^/  /' >&2
  fail=1
fi

# 3d. The debt: a doc still printing unmarked numbers may not grow, and may not shrink quietly.
count_of() { printf '%s\n' "$audit" | awk -F'\t' -v f="$1" '$1=="CLAIM" && $2==f{n++} END{print n+0}'; }
debt_record() { awk -F'\t' -v f="$1" '!/^[[:space:]]*#/ && $1==f && $2 ~ /^[0-9]+$/ {print $2}' scripts/yardstick.debt 2>/dev/null | head -1 | tr -d '\r' ; }
for doc in "${docs[@]}"; do
  [ -f "$doc" ] || continue
  n=$(count_of "$doc")
  was=$(debt_record "$doc"); was=${was:-0}
  case $was in ''|*[!0-9]*) echo "yardstick: scripts/yardstick.debt records '$was' for $doc; it takes a count" >&2; exit 2;; esac
  if [ "$n" -gt "$was" ]; then
    echo "yardstick: $doc prints $n lines of numbers no command here produces, up from $was." >&2
    printf '%s\n' "$audit" | awk -F'\t' -v f="$doc" '$1=="CLAIM" && $2==f {print "  "$3": "$4}' >&2
    echo "  Quote the number in a meter span, mark the line <!-- proposal -->, or record the debt" >&2
    echo "  (scripts/yardstick.debt) in the same commit if the doc has not been converted yet." >&2
    fail=1
  elif [ "$n" -lt "$was" ]; then
    echo "yardstick: $doc now prints $n lines of numbers no command produces, down from $was." >&2
    echo "  Lower its count in scripts/yardstick.debt to $n in the same commit (drop the line at 0)," >&2
    echo "  so the debt only ever falls." >&2
    fail=1
  fi
done
if [ -f scripts/yardstick.debt ]; then
  while IFS=$'\t' read -r doc was; do
    case $doc in ''|'#'*) continue;; esac
    if ! printf '%s\n' "${docs[@]}" | grep -qxF "$doc"; then
      echo "yardstick: scripts/yardstick.debt names $doc, which is not a doc this instrument reads" >&2
      fail=1
    fi  done < <(grep -v '^[[:space:]]*#' scripts/yardstick.debt)
fi


# --------------------------------------------------------------------------------------------------
# 4. --check-staged: the same check, read through what this commit touches. A commit is judged on the
# numbers it moves, not on a doc somebody else left stale: a staged doc must be green; a staged
# reading must have every doc that quotes it green; and a commit that moves what the line counts (the
# law's sources, the witness floor) must leave every doc carrying the line in step. The whole-tree
# check is what a merge runs, and it is the one that says when the tree itself is green.

if [ "${1:-}" = "--check-staged" ]; then
  report=$(bash "$self" --check 2>&1) || status=$?
  status=${status:-0}
  [ "$status" -eq 0 ] && exit 0
  staged=$(git diff --cached --name-only)
  moved=0
  for path in $staged; do
    case $path in
      README.md|map/*.md)
        printf '%s\n' "$report" | grep -qF -- "$path" && moved=1 ;;
      scripts/meters/*)
        source=$(basename "$path")
        for doc in $(printf '%s\n' "$report" | grep -oE 'README\.md|map/[A-Za-z0-9/._-]+\.md' | sort -u); do
          [ -f "$doc" ] && grep -qF "meter:$source:" "$doc" && moved=1
        done ;;
      engine/law/*|scripts/law-lines.pl|scripts/law-judged.pl|scripts/witnesses.floor)
        printf '%s\n' "$report" | grep -q 'quotes' && moved=1 ;;
    esac
  done
  if [ "$moved" = 0 ]; then
    printf '%s\n' "$report" | sed 's/^/yardstick (not this commit): /' >&2
    echo "yardstick: this commit's own numbers agree; the tree still carries the above." >&2
    exit 0
  fi
  printf '%s\n' "$report" >&2
  echo "yardstick: this commit moves a number and leaves a doc that quotes it disagreeing." >&2
  exit 1
fi


debt=$(for doc in "${docs[@]}"; do count_of "$doc"; done | awk '{n+=$1} END{print n+0}')
if [ "$fail" = 0 ]; then
  echo "yardstick: ok — $line" >&2
  echo "yardstick: every span quotes its command; $debt doc lines still print numbers this instrument" >&2
  echo "  has not been given, and $block_debt docs still quote an older line (scripts/yardstick.debt," >&2
  echo "  a record that may only fall)." >&2
fi
exit $fail
