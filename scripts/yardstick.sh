#!/usr/bin/env bash
# The one measurement README.md and map/now.md quote, and the tripwire that keeps every other
# number in them honest.
#
#   scripts/yardstick.sh           print the line both docs carry
#   scripts/yardstick.sh --check   fail unless the docs agree with it, in two ways:
#     quoted     the block between <!-- yardstick --> and <!-- /yardstick --> is byte-identical
#                to the line
#     proposal   a numeric claim outside that block carries <!-- proposal -->, the mark saying no
#                command here produces that number: it is a claim, kept true by its author
#   and fail when witness rows fall below scripts/witnesses.floor.
#
# Counted, per map/principles.md 21: every `.rs` of the law *with the tests* (`src/` with its
# `#[cfg(test)]` items, and `tests/`), so moving a test cannot shrink the number; the witness rows,
# which are data and never fall; and the judged fraction, the src lines a table-reading test names
# (`scripts/law-judged.pl`, a floor by name). Beside it, how many tables only a row-count assertion
# protects: a control, not evidence. A metric the evidence can be deleted to improve is not a
# metric. Never a reward.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

claim='(?<![A-Za-z0-9_])[0-9][0-9,._]*(?:\s*[–—-]\s*[0-9][0-9,._]*)?\s*(\s+B(?![A-Za-z0-9])|µs|us|ns|ms|s|B/entry|B/bot|bytes|KB|MB|GB|code lines|raw|files|lines|rows|tables|witnesses?)(?![A-Za-z0-9_])'

read -r src_counted src_code src_test < <(perl scripts/law-lines.pl --with-tests)
read -r tst_counted _unused < <(perl scripts/law-lines.pl --with-tests $(find engine/law/tests -name '*.rs' | sort))
read -r build_counted _unused < <(perl scripts/law-lines.pl --with-tests engine/law/build.rs)
read -r judged judged_base judged_pct protected _tables < <(perl scripts/law-judged.pl --fields)
tables=$(ls engine/law/tests/data/*.tsv | wc -l)
rows=$(cat engine/law/tests/data/*.tsv | grep -v '^[[:space:]]*$' | grep -cv '^[[:space:]]*#')
floor=$(grep -v '^[[:space:]]*$' scripts/witnesses.floor 2>/dev/null | head -1 || true)
lines=$((src_counted + tst_counted + build_counted))
code=$((src_code + build_counted))
tests=$((src_test + tst_counted))
files=$(find engine/law -name '*.rs' | wc -l)
for v in "$src_counted" "$src_code" "$tst_counted" "$build_counted" "$judged" "$judged_base" "$rows" "$floor"; do
  case $v in ''|*[!0-9]*) echo "yardstick: the instruments printed '$v', so there is no line to quote" >&2; exit 2;; esac
done
line="law $lines lines with the tests ($code code, $tests test), $files files; judged $judged of $judged_base ($judged_pct%); witnesses $rows rows in $tables tables, floor $floor, $protected count-protected"

if [ "${1:-}" != "--check" ]; then
  echo "$line"
  exit 0
fi

fail=0

# The rows first: they are data, so the record may only go up, and a fall is not a rewrite of the
# number, it is the shape of a deletion.
if [ "$rows" -lt "$floor" ]; then
  echo "yardstick: witnesses fell to $rows rows, below the floor of $floor. Rows are data, so a" >&2
  echo "deletion is proven by verdicts alone, never by lowering the floor." >&2
  fail=1
elif [ "$rows" -gt "$floor" ]; then
  echo "yardstick: witnesses rose to $rows rows; raise the floor in scripts/witnesses.floor to" >&2
  echo "$rows in the same commit, so the record only ever goes up." >&2
  fail=1
fi

quote() { sed -n '/<!-- yardstick -->/,/<!-- \/yardstick -->/p' "$1" | sed '1d;$d' | sed 's/^[[:space:]]*//'; }

for doc in README.md map/now.md; do
  quoted=$(quote "$doc")
  if [ "$quoted" != "$line" ]; then
    echo "yardstick: $doc quotes" >&2
    echo "  ${quoted:-<nothing>}" >&2
    echo "but the law measures" >&2
    echo "  $line" >&2
    fail=1
  fi
  unmarked=$(awk 'BEGIN{b=0} /<!-- yardstick -->/{b=1;next} /<!-- \/yardstick -->/{b=0;next} !b{print FNR": "$0}' "$doc" \
    | grep -P "$claim" | grep -v '<!-- proposal' || true)
  if [ -n "$unmarked" ]; then
    echo "yardstick: $doc prints numbers no command here produces, unmarked. Add <!-- proposal -->" >&2
    echo "to the line, or quote the number in the block above:" >&2
    echo "$unmarked" | sed 's/^/  /' >&2
    fail=1
  fi
done

exit $fail
