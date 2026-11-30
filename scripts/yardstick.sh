#!/usr/bin/env bash
# The one measurement map/now.md and README.md quote. `--check` fails when either disagrees,
# so a claim about lines or rows cannot go stale: it is the instrument, not prose.
#   scripts/yardstick.sh           print the line both docs carry
#   scripts/yardstick.sh --check   compare it against both docs
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
read -r code raw < <(perl scripts/law-lines.pl | tr -d '/')
files=$(find engine/law/src -name '*.rs' | wc -l)
rows=$(cat engine/law/tests/data/*.tsv | grep -v '^[[:space:]]*$' | grep -cv '^[[:space:]]*#')
tables=$(ls engine/law/tests/data/*.tsv | wc -l)
line="law $code code lines, $raw raw, $files files; witnesses $rows rows in $tables tables"

if [ "${1:-}" = "--check" ]; then
  fail=0
  for doc in README.md map/now.md; do
    quoted=$(sed -n '/<!-- yardstick -->/,/<!-- \/yardstick -->/p' "$doc" | sed '1d;$d' | sed 's/^[[:space:]]*//')
    if [ "$quoted" != "$line" ]; then
      echo "yardstick: $doc quotes" >&2
      echo "  ${quoted:-<nothing>}" >&2
      echo "but the law measures" >&2
      echo "  $line" >&2
      fail=1
    fi
  done
  exit $fail
fi
echo "$line"
