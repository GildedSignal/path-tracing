#!/usr/bin/env bash
# The yardstick's own test: a fixture tree where every number is produced by a stub command, and a
# dozen probes that each break one thing and demand a named failure. It answers one question — can a
# number in a doc change without the command that produced it? — and it is the only thing in this
# repo that runs the gate on purpose.
#
#   bash scripts/yardstick-selftest.sh
#
# The fixture is built from the real instrument (`scripts/yardstick.sh`, `yardstick-docs.pl`,
# `law-lines.pl`, `law-judged.pl`), a hand-written law and table, one stub meter, and two docs. The
# line is not hardcoded: the fixture's block is filled with what `scripts/yardstick.sh` prints, so the
# live line is tested too. `YARDSTICK_ROOT` points the instrument at the fixture; nothing else uses it.
set -uo pipefail
cd "$(dirname "$0")/.."
root=$(mktemp -d "${TMPDIR:-/tmp}/yardstick-selftest.XXXXXX")
trap 'rm -rf "$root"' EXIT
pass=0; fail=0

# --- the fixture: a law, a table, a meter, two docs -----------------------------------------------
mkdir -p "$root/scripts" "$root/engine/law/src" "$root/engine/law/tests/data" "$root/map"
cp scripts/yardstick.sh scripts/yardstick-docs.pl scripts/law-lines.pl scripts/law-judged.pl "$root/scripts/"
cp -r scripts/meters "$root/scripts/meters"
rm -f "$root"/scripts/meters/*          # the real meters run cargo; the fixture's stub is instant
cp scripts/witnesses.floor "$root/scripts/" ; echo 2 > "$root/scripts/witnesses.floor"
printf 'map/now.md\t1\n' > "$root/scripts/yardstick.debt"

cat > "$root/engine/law/src/x.rs" <<'EOF'
pub fn twice(x: u32) -> u32 { x * 2 }
EOF
cat > "$root/engine/law/build.rs" <<'EOF'
fn main() {}
EOF
cat > "$root/engine/law/tests/data/fixture.tsv" <<'EOF'
# source: the fixture
1 2
3 4
EOF
cat > "$root/engine/law/tests/fixture.rs" <<'EOF'
/// The table's rows, by the walker's rule: not blank, not a `#` header.
fn rows_of(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count()
}

#[test]
fn reads_the_table() {
    let table = std::fs::read_to_string("engine/law/tests/data/fixture.tsv").unwrap();
    assert!(table.contains("1 2"), "the first row");
    // The count assertion names the table and counts it: the one shape the instrument reads.
    assert_eq!(rows_of(include_str!("data/fixture.tsv")), 2, "data/fixture.tsv");
    assert_eq!(law::twice(2), 4);
}
EOF
mkdir -p "$root/engine/law/tests" ; printf 'pub mod x;\npub use x::twice;\n' > "$root/engine/law/src/lib.rs"
cat > "$root/scripts/meters/fixture" <<'EOF'
#!/usr/bin/env bash
# A stub meter: it prints the reading the fixture docs quote.
printf 'answer = 42 µs\n'
exit 0
# >>> reading
answer = 42 µs
# <<< reading
EOF
cat > "$root/map/goal.md" <<'EOF'
# the goal

| case | measured |
|---|---|
| a command | <!-- meter:fixture:answer -->42 µs<!-- /meter --> |
| a floor | `~1 µs` <!-- proposal --> |
EOF
cat > "$root/map/now.md" <<'EOF'
# now

- the old number is 7 µs.
EOF
cat > "$root/README.md" <<'EOF'
# the fixture

The one measured number is <!-- meter:fixture:answer -->42 µs<!-- /meter -->.

<!-- yardstick -->
<!-- /yardstick -->
EOF

# Fill the fixture's block with what the instrument prints (the live line is part of the test).
yard() { ( cd "$root" && YARDSTICK_ROOT=$root bash scripts/yardstick.sh "$@" ) ; }
line=$(yard)
perl -i -pe 'BEGIN{$l=shift} $_ .= "  $l\n" if /^<!-- yardstick -->$/' "$line" "$root/README.md"

# probe NAME EXPECTED-RC PATTERN COMMAND...
probe() {
  local name=$1 want=$2 pattern=$3; shift 3
  local out rc
  out=$(cd "$root" && YARDSTICK_ROOT=$root bash "$@" 2>&1); rc=$?
  if [ "$rc" = "$want" ] && printf '%s' "$out" | grep -qF -- "$pattern"; then
    echo "  ok    $name"; pass=$((pass + 1))
  else
    echo "  FAIL  $name (exit $rc, wanted $want; wanted to read: $pattern)"; printf '%s\n' "$out" | sed 's/^/          /'
    fail=$((fail + 1))
  fi
}

echo "yardstick selftest: a number cannot move without the command that produced it"

# P0 — the fixture as written is green.
probe "P0  a tree where every number is quoted or a proposal" 0 "yardstick: ok" scripts/yardstick.sh --check

# P1 — the gate the map asks for: one digit in a quoted number, by hand, in a map doc.
cp "$root/map/goal.md" "$root/map/goal.md.bak"
perl -i -pe 's/-->42 µs</-->12.75 µs</' "$root/map/goal.md"
probe "P1  a hand-edited number in map/goal.md names the file and the number" 1 \
  'map/goal.md:5: prints "12.75 µs" for meter:fixture:answer, but the command recorded "42 µs"' \
  scripts/yardstick.sh --check
mv "$root/map/goal.md.bak" "$root/map/goal.md"

# P1b — the same rule for the README.
cp "$root/README.md" "$root/README.md.bak"
perl -i -pe 's/-->42 µs</-->41 µs</' "$root/README.md"
probe "P1b the same hand-edit in README.md is named too" 1 'README.md:3: prints "41 µs"' scripts/yardstick.sh --check
mv "$root/README.md.bak" "$root/README.md"

# P2 — a number nobody produces, arriving in a doc with no debt line of its own.
cp "$root/README.md" "$root/README.md.bak"
printf '\nIt is 3 µs faster.\n' >> "$root/README.md"
probe "P2  an unmarked number in README.md fails" 1 'README.md prints 1 lines of numbers no command here produces, up from 0' scripts/yardstick.sh --check
cp "$root/README.md.bak" "$root/README.md"

# P2b — the same line, saying out loud that no command produces it, passes.
cp "$root/README.md" "$root/README.md.bak"
printf '\nIt is 3 µs faster. <!-- proposal -->\n' >> "$root/README.md"
probe "P2b the same line carrying <!-- proposal --> passes" 0 "yardstick: ok" scripts/yardstick.sh --check
cp "$root/README.md.bak" "$root/README.md"

# P3 — a span naming a reading no command records.
cp "$root/README.md" "$root/README.md.bak"
perl -i -pe 's/meter:fixture:answer/meter:fixture:guess/' "$root/README.md"
probe "P3  a span naming a reading that does not exist fails" 1 'names meter:fixture:guess, which no command records' scripts/yardstick.sh --check
cp "$root/README.md.bak" "$root/README.md"

# P4 — a debt line lowered without the doc, then the doc lowered without the record.
cp "$root/map/now.md" "$root/map/now.md.bak"
printf '\n- a second old number, 9 µs.\n' >> "$root/map/now.md"
probe "P4  a new unmarked number in a debt doc raises the debt and fails" 1 'map/now.md prints 2 lines of numbers no command here produces, up from 1' scripts/yardstick.sh --check
perl -i -pe 's/^- a second old number.*$/& <!-- proposal -->/' "$root/map/now.md"
probe "P4b marking it <!-- proposal --> passes with the debt as recorded" 0 "yardstick: ok" scripts/yardstick.sh --check
mv "$root/map/now.md.bak" "$root/map/now.md"

# P5 — a witness row deleted: rows are data, and the record may only go up.
cp "$root/engine/law/tests/data/fixture.tsv" "$root/row.bak"
perl -i -ne 'print unless /^3 4$/' "$root/engine/law/tests/data/fixture.tsv"
probe "P5  a deleted witness row falls below the floor" 1 'witnesses fell to 1 rows, below the floor of 2' scripts/yardstick.sh --check
cp "$root/row.bak" "$root/engine/law/tests/data/fixture.tsv"

# P6 — the reading moves only when the command runs, and then the docs must follow.
cp "$root/scripts/meters/fixture" "$root/meter.bak"
perl -i -pe 's/^printf .*/printf \x27answer = 43 µs\\n\x27/' "$root/scripts/meters/fixture"
probe "P6  re-recording a changed command leaves the docs stale, and fails" 1 \
  'prints "42 µs" for meter:fixture:answer, but the command recorded "43 µs"' \
  scripts/yardstick.sh --record fixture
cp "$root/meter.bak" "$root/scripts/meters/fixture"

# P7 — a line of the law arriving moves the live line, so the block must move with it.
cp "$root/engine/law/src/x.rs" "$root/law.bak"
printf 'pub fn thrice(x: u32) -> u32 { x * 3 }\n' >> "$root/engine/law/src/x.rs"
probe "P7  a new line of the law makes the quoted line stale" 1 'README.md quotes' scripts/yardstick.sh --check
cp "$root/law.bak" "$root/engine/law/src/x.rs"

# P8 — a stale block is a failure, unless the debt records it; and the record may not outlive it.
cp "$root/README.md" "$root/README.md.bak"
perl -i -pe 's/^  law (\d+) lines/  law 99 lines/' "$root/README.md"
probe "P8  a stale block is named, with the line the law measures" 1 'README.md quotes' scripts/yardstick.sh --check
printf 'README.md\tblock\n' >> "$root/scripts/yardstick.debt"
probe "P8b the debt may record that block as stale, and then the tree passes" 0 'yardstick: ok' scripts/yardstick.sh --check
cp "$root/README.md.bak" "$root/README.md"
probe "P8c the recorded block may not stay recorded once it agrees" 1 'still records its block as stale' scripts/yardstick.sh --check
perl -i -ne 'print unless /^README\.md\tblock$/' "$root/scripts/yardstick.debt"
probe "P8d dropping the record leaves the fixture green" 0 'yardstick: ok' scripts/yardstick.sh --check

# --- rows are the walker's, and protection is a row-count assertion on that table ------------------
# The two defects these probes hold down: a `#` header counted as a row (so a table's total moved when
# prose was added, and an assertion on the true total missed by the number of headers), and a table
# "protected" by any number that happened to sit in a test naming it.
field() { printf '%s' "$1" | sed -n "s/.*$2 \([0-9]*\) $3.*/\1/p"; }
count_protected() { printf '%s' "$1" | sed -n 's/.*, \([0-9]*\) count-protected$/\1/p'; }
rows_in_line() { printf '%s' "$1" | sed -n 's/.*witnesses \([0-9]*\) rows.*/\1/p'; }
base_protected=$(count_protected "$line")

# P9 — a cite and a column list are not rows: a planted table with two `#` lines and three rows adds
# three to the line, not five, and the report counts the table at three.
printf '# source: jar 26.2 Fixture.member 0-1\n# columns: a b\n1\t2\n3\t4\n5\t6\n' > "$root/engine/law/tests/data/header.tsv"
printf '# source: jar 26.2 Fixture.member 0-1\n\n#[test]\nfn reads_header() {\n    let t = std::fs::read_to_string("engine/law/tests/data/header.tsv").unwrap();\n    assert!(t.contains("5\\t6"), "the last row");\n}\n' > "$root/engine/law/tests/header.rs"
probe "P9  a table's two header lines are not rows, in the line the docs quote" 0 \
  "$(( $(rows_in_line "$line") + 3 )) rows" scripts/yardstick.sh
probe "P9b and not rows in the table's own count either" 0 'header|3|no' \
  -c 'perl scripts/law-judged.pl | tr "\t" "|"'

# P9c — the defect itself: adding a header line moves nothing, because a header is not a row.
printf '# a third line of prose\n' >> "$root/engine/law/tests/data/header.tsv"
probe "P9c one more header line leaves the line's total where it was" 0 \
  "$(( $(rows_in_line "$line") + 3 )) rows in $(( $(field "$line" 'in' 'tables') + 1 )) tables" scripts/yardstick.sh
probe "P9d and leaves the table's own count where it was" 0 'header|3|no' \
  -c 'perl scripts/law-judged.pl | tr "\t" "|"'

# P10 — a table protected only by a number that is not its rows. The test names the table in the
# failure message and asserts `table.lines().count() == 3`, which is the header-inclusive count the
# old rule accepted; the row total is 2, so nothing protects it and the count does not move.
printf '# source: jar 26.2 Fixture.member 0-1\n7 8\n9 10\n' > "$root/engine/law/tests/data/lonely.tsv"
cat > "$root/engine/law/tests/lonely.rs" <<'EOF'
#[test]
fn reads_lonely() {
    let table = std::fs::read_to_string("engine/law/tests/data/lonely.tsv").unwrap();
    let all_lines = table.lines().count();
    // 3 is every line of the file, the cite included: the coincidence, and the name is in the message.
    assert_eq!(all_lines, 3, "data/lonely.tsv: every line");
}
EOF
probe "P10 a number that only sits beside the table protects nothing" 0 \
  ", $base_protected count-protected" scripts/yardstick.sh
probe "P10b and the report says so, table by table" 0 'lonely|2|no|' \
  -c 'perl scripts/law-judged.pl | tr "\t" "|"'

# P11 — the same table, protected by a row-count assertion that names it and counts it. The pair is
# the proof: the instrument reads which assertion is about the table, not how near its number is.
cat > "$root/engine/law/tests/lonely.rs" <<'EOF'
fn rows_of(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count()
}

#[test]
fn reads_lonely() {
    let table = std::fs::read_to_string("engine/law/tests/data/lonely.tsv").unwrap();
    let all_lines = table.lines().count();
    assert_eq!(all_lines, 3, "data/lonely.tsv: every line");
    assert_eq!(rows_of(include_str!("data/lonely.tsv")), 2, "data/lonely.tsv");
}
EOF
probe "P11 the table's own row count protects it" 0 \
  ", $(( base_protected + 1 )) count-protected" scripts/yardstick.sh
probe "P11b and the report names the assertion that carries it" 0 'lonely|2|yes|engine/law/tests/lonely.rs:' \
  -c 'perl scripts/law-judged.pl | tr "\t" "|"'

# P11c — a count assertion with the wrong number is not protection, and is printed as stale rather
# than counted: a table cannot be pinned to a total it does not have.
perl -i -pe 's/\), 2, "data\/lonely\.tsv"\)/), 3, "data\/lonely.tsv")/' "$root/engine/law/tests/lonely.rs"
probe "P11c an assertion on the wrong total protects nothing" 0 \
  ", $base_protected count-protected" scripts/yardstick.sh
probe "P11d and is named stale, with the total the table has" 0 'lonely has 2 rows; asserts 3 at engine/law/tests/lonely.rs:' \
  -c 'perl scripts/law-judged.pl | tr "\t" "|"'

# P12 — the class, not the instance: if the walker's rule drifts back to counting `#` lines, the two
# instruments disagree and the gate says so instead of quoting one of the two numbers.
rm -f "$root/engine/law/tests/lonely.rs" "$root/engine/law/tests/data/lonely.tsv" \
      "$root/engine/law/tests/header.rs" "$root/engine/law/tests/data/header.tsv"
cp "$root/scripts/law-judged.pl" "$root/law-judged.bak"
perl -0777 -i -pe 's{sub row_lines \{.*?\n\}}{sub row_lines { my \$t = shift; return scalar(() = \$t =~ /\n/g) }}s' "$root/scripts/law-judged.pl"
probe "P12 a walker that counts headers fails as the two rules disagreeing" 1 \
  'the two row rules disagree' scripts/yardstick.sh --check
cp "$root/law-judged.bak" "$root/scripts/law-judged.pl"

# P13 — every planting restored: the fixture is green again, and its line is the one it started with.
probe "P13 the fixture is back to the line it started with" 0 "yardstick: ok — $line" scripts/yardstick.sh --check

echo "yardstick selftest: $pass passed, $fail failed"
[ "$fail" = 0 ]
