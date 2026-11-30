#!/usr/bin/env bash
# Proves the port meter's gate catches what it says it catches.
#
# Eight planted failures, one per rule the spec froze, and every one of them must turn `--check`
# red with the message a reader would need. A gate that only passes is a control; a gate that fails
# where it should is evidence.
#
#   1. a covered line whose test does not exist         (the witness binary is not in the tree)
#   2. a covered line whose test fails                   (a planted witness that fails)
#   3. a census row with no map line                     (the number falls by default)
#   4. a census hash that disagrees with versions.json   (the denominator moved without the jar)
#   5. a silo with no `why-not-a-row:`                   (an un-named knot)
#   6. a kernel with no `folds-when:`                    (a kernel that never folds)
#   7. a `reduced` with no `absorbed-by:`                (a deletion that names nothing)
#   8. a deleted module with no `reduced` row            (the commit edge, judged on a staged diff)
#
# Cases 1 and 3 to 7 run on a fixture tree under $PORT_ROOT, so the meter is never pointed at a
# broken real tree. Case 2 plants a failing witness binary in this tree and restores it on exit,
# because a test that fails is the one thing a fixture cannot fake without a crate. Case 8 builds a
# throwaway git repository and stages the deletion there.
#
#   bash scripts/port-selftest.sh
set -uo pipefail
self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
real=$(cd "$(dirname "$0")/.." && pwd)
cd "$real"

fail=0
ok()   { printf 'selftest: ok   %s\n' "$*"; }
bad()  { printf 'selftest: FAIL %s\n' "$*"; fail=1; }

work=$(mktemp -d)
planted_test="engine/law/tests/zz_port_selftest_fail.rs"
# The two files the planted cases touch are copied before anything runs, and restored from those
# copies on the way out. Never `git checkout`: a lane's uncommitted map is work, and a harness that
# can erase it is a harness that loses a day.
cp scripts/port.map.tsv "$work/map.before" 2>/dev/null || true
cp scripts/port.census "$work/census.before" 2>/dev/null || true
cleanup() {
  rm -f "$real/$planted_test"
  [ -f "$work/map.before" ] && cp "$work/map.before" "$real/scripts/port.map.tsv"
  [ -f "$work/census.before" ] && cp "$work/census.before" "$real/scripts/port.census"
  rm -rf "$work"
}
trap cleanup EXIT

census_hash() { sha256sum "$1" | cut -d' ' -f1; }

# --- the fixture: a small tree with one module, one table, one witness and two census rows.
fx="$work/fx"
mkdir -p "$fx/scripts" "$fx/engine/law/src" "$fx/engine/law/tests/data"
cp scripts/port.sh "$fx/scripts/port.sh"
cp scripts/port.census "$fx/scripts/port.census"
cp scripts/versions.json "$fx/scripts/versions.json"
cat > "$fx/engine/law/src/thing.rs" <<'RS'
pub fn tick() -> u32 { 1 }
RS
printf '# source: derived from engine/law/src/thing.rs:1\nA\tB\n' > "$fx/engine/law/tests/data/thing.tsv"
cat > "$fx/engine/law/tests/thing_witness.rs" <<'RS'
#[test] fn reads_thing() { let _ = include_str!("data/thing.tsv"); }
RS
# The fixture's census holds two rows; the map claims both, one as a silo with its note.
printf '# port.census — the selftest fixture\nworld\talpha\t10\nworld\tbeta\t5\n' > "$fx/scripts/port.census"
cat > "$fx/scripts/port.map.tsv" <<'TSV'
# the fixture's map
alpha	row	table:thing.tsv#thing_witness	a row of the fixture
beta	silo	module:engine/law/src/thing.rs::tick	why-not-a-row: it is a fixture, so it is a knot until it is a row
TSV
cp "$fx/scripts/port.census" "$fx/scripts/port.census.orig"
cp "$fx/scripts/port.map.tsv" "$fx/scripts/port.map.tsv.orig"
hf=$(census_hash "$fx/scripts/port.census")
perl -0pi -e "s/\"26.2\": \{/\"26.2\": {\n    \"portCensusSha256\": \"$hf\",/" "$fx/scripts/versions.json"

run() { PORT_ROOT="$fx" PORT_NO_TESTS=1 bash "$fx/scripts/port.sh" "$@" 2>&1; }

# The fixture is a checkout, so the rule that a silo may not vanish has a baseline to compare with.
git -C "$fx" init -q 2>/dev/null
git -C "$fx" add -A 2>/dev/null
git -C "$fx" -c user.email=selftest@local -c user.name=selftest commit -qm "the fixture" 2>/dev/null

case_() { # case_ <name> <expected fragment>
  local name=$1 want=$2 out
  out=$(run --check)
  if printf '%s' "$out" | grep -qF -- "$want"; then ok "$name"; else bad "$name: --check did not say '$want'; it said:
$out"; fi
}

# 0. the fixture passes, so every case below is a difference and not a broken fixture.
out=$(run --check)
if printf '%s' "$out" | grep -q '^port ' && ! printf '%s' "$out" | grep -q '^NOTE'; then
  ok "the fixture is green before anything is planted"
else
  bad "the fixture does not pass: $out"
fi

restore_fixture() {
  cp "$fx/scripts/port.census.orig" "$fx/scripts/port.census"
  cp "$fx/scripts/port.map.tsv.orig" "$fx/scripts/port.map.tsv"
}

# 1. a covered line whose test does not exist.
restore_fixture
sed -i 's|^alpha\trow\ttable:thing.tsv#thing_witness|alpha\trow\ttable:thing.tsv#no_such_binary|' "$fx/scripts/port.map.tsv"
case_ "1. a covered line whose test does not exist" "cites the witness binary no_such_binary"

# 3. a census row with no map line: the number falls by default.
restore_fixture
before=$(run | grep '^port ' | sed 's/.*(\([0-9]*\) of.*/\1/')
grep -v '^beta' "$fx/scripts/port.map.tsv" > "$fx/scripts/port.map.tsv.tmp" && mv "$fx/scripts/port.map.tsv.tmp" "$fx/scripts/port.map.tsv"
after=$(run | grep '^port ' | sed 's/.*(\([0-9]*\) of.*/\1/')
if [ -n "$before" ] && [ -n "$after" ] && [ "$after" -lt "$before" ]; then
  ok "3. a census row with no map line falls by default ($before claimed, then $after)"
else
  bad "3. dropping a claimed row did not lower the count ($before → $after)"
fi

# 4. a census hash that disagrees with versions.json.
restore_fixture
printf '# a row added to flatter ourselves\nworld\tgamma\t1\n' >> "$fx/scripts/port.census"
case_ "4. a census hash that disagrees with versions.json" "the census is"

# 5. a silo with no why-not-a-row.
restore_fixture
sed -i 's|^beta\tsilo\tmodule:engine/law/src/thing.rs::tick\twhy-not-a-row: .*|beta\tsilo\tmodule:engine/law/src/thing.rs::tick\ta note that names nothing|' "$fx/scripts/port.map.tsv"
case_ "5. a silo with no why-not-a-row" "is a silo with no 'why-not-a-row:'"

# 6. a kernel with no folds-when.
restore_fixture
sed -i 's|^beta\tsilo\tmodule:engine/law/src/thing.rs::tick\twhy-not-a-row: .*|beta\tkernel\tmodule:engine/law/src/thing.rs::tick\ta note that names nothing|' "$fx/scripts/port.map.tsv"
case_ "6. a kernel with no folds-when" "is a kernel with no 'folds-when:'"

# 7. a reduced row with no absorbed-by.
restore_fixture
sed -i 's|^beta\tsilo\tmodule:engine/law/src/thing.rs::tick\twhy-not-a-row: .*|beta\treduced\tmodule:engine/law/src/thing.rs::tick\ta note that names nothing|' "$fx/scripts/port.map.tsv"
case_ "7. a reduced row with no absorbed-by" "is reduced with no 'absorbed-by:'"

# 7b. a reduced row naming a mechanism the census does not hold.
restore_fixture
sed -i 's|^beta\tsilo\tmodule:engine/law/src/thing.rs::tick\twhy-not-a-row: .*|beta\treduced\tmodule:engine/law/src/thing.rs::tick\tabsorbed-by: epsilon, which is not a row|' "$fx/scripts/port.map.tsv"
case_ "7b. a reduced row naming a mechanism that is not a census row" "which is not a census row"

# 10. a fold line whose absorbed-by function does not exist: a fold must name where the mechanism went.
restore_fixture
printf 'fold\tbeta\tabsorbed-by:engine/law/src/thing.rs::vanished\tdeleted:12\n' >> "$fx/scripts/port.map.tsv"
case_ "10. a fold line whose absorbed-by function does not exist" "declares no 'vanished'"

# 11. a fold line whose deleted count is not a count.
restore_fixture
printf 'fold\tbeta\tabsorbed-by:engine/law/src/thing.rs::tick\tdeleted:many\n' >> "$fx/scripts/port.map.tsv"
case_ "11. a fold line whose deleted: is not a count" "it takes a count"

# 12. a silo that disappears from the map without a fold line.
restore_fixture
grep -v '^beta' "$fx/scripts/port.map.tsv" > "$fx/scripts/port.map.tsv.tmp" && mv "$fx/scripts/port.map.tsv.tmp" "$fx/scripts/port.map.tsv"
case_ "12. a silo that disappears without a fold line" "is gone without a fold line"

# 12b. the same disappearance, with the fold line that explains it, passes.
restore_fixture
printf 'fold\tbeta\tabsorbed-by:engine/law/src/thing.rs::tick\tdeleted:12\n' >> "$fx/scripts/port.map.tsv"
grep -v '^beta' "$fx/scripts/port.map.tsv" | grep -v '^fold' > "$fx/scripts/port.map.tsv.tmp" && mv "$fx/scripts/port.map.tsv.tmp" "$fx/scripts/port.map.tsv"
printf 'fold\tbeta\tabsorbed-by:engine/law/src/thing.rs::tick\tdeleted:12\n' >> "$fx/scripts/port.map.tsv"
out=$(run --check)
if printf '%s' "$out" | grep -q '^yarn .*1 folded, 12 lines deleted'; then
  ok "12b. a disappearance explained by a fold prints on the yarn line"
else
  bad "12b. the fold did not reach the yarn line: $(printf '%s' "$out" | grep '^yarn')"
fi

restore_fixture

# 2. a covered line whose test fails. This one runs in the real tree, because a failing witness is
# the one thing a fixture cannot fake without building a crate; the trap removes the planted file.
# PORT_SELFTEST_NO_CRATE=1 skips it and says the rule is unproven, for a lane's inner loop only.
if [ "${PORT_SELFTEST_NO_CRATE:-0}" = 1 ]; then
  bad "2. a covered line whose test fails: PORT_SELFTEST_NO_CRATE=1, so this rule was not proven"
elif command -v cargo >/dev/null 2>&1; then
  cat > "$real/$planted_test" <<'RS'
// A witness planted by scripts/port-selftest.sh. It reads the table its claim names, so the claim
// is structurally sound and only the verdict can turn the gate red; then it fails on purpose.
#[test]
fn the_port_meter_catches_a_failing_witness() {
    let _ = include_str!("data/intersections.tsv");
    assert!(false, "planted by the port selftest");
}
RS
  cp scripts/port.map.tsv "$work/map.real"
  # A census row the map does not claim yet, so the planted line adds no duplicate either.
  planted_row=$(scripts/port.sh --gaps entity | head -1 | cut -f2)
  printf 'entity:%s\trow\ttable:intersections.tsv#zz_port_selftest_fail\ta planted claim whose witness fails\n' "$planted_row" >> scripts/port.map.tsv
  out=$(bash scripts/port.sh --check 2>&1 || true)
  cp "$work/map.real" scripts/port.map.tsv
  rm -f "$real/$planted_test"
  if printf '%s' "$out" | grep -q "cargo test -p law --test zz_port_selftest_fail fails"; then
    ok "2. a covered line whose test fails"
  else
    bad "2. a failing witness did not turn the gate red: $(printf '%s' "$out" | tail -5)"
  fi
else
  bad "2. a covered line whose test fails: cargo is not on PATH, so this rule was not proven"
fi

# 8. a deleted module with no reduced row, judged on a staged diff in a throwaway repository.
repo="$work/repo"
mkdir -p "$repo/scripts" "$repo/engine/law/src" "$repo/engine/law/tests/data"
cp scripts/port.sh "$repo/scripts/port.sh"
cp "$fx/scripts/port.census.orig" "$repo/scripts/port.census"
cp "$fx/scripts/port.map.tsv.orig" "$repo/scripts/port.map.tsv"
cp "$fx/scripts/versions.json" "$repo/scripts/versions.json"
cp "$fx/engine/law/src/thing.rs" "$repo/engine/law/src/thing.rs"
cp "$fx/engine/law/tests/data/thing.tsv" "$repo/engine/law/tests/data/thing.tsv"
cp "$fx/engine/law/tests/thing_witness.rs" "$repo/engine/law/tests/thing_witness.rs"
git -C "$repo" init -q 2>/dev/null
git -C "$repo" add -A 2>/dev/null
git -C "$repo" -c user.email=selftest@local -c user.name=selftest commit -qm "the fixture" 2>/dev/null
git -C "$repo" rm -q engine/law/src/thing.rs 2>/dev/null
out=$(cd "$repo" && PORT_ROOT="$repo" PORT_NO_TESTS=1 bash scripts/port.sh --staged 2>&1 || true)
if printf '%s' "$out" | grep -q "is deleted and"; then
  ok "8. a deleted module with no reduced row"
else
  bad "8. a staged module deletion went unnoticed: $out"
fi

# 8b. the same commit with a `reduced` row naming what absorbed it passes.
printf 'beta\treduced\ttable:thing.tsv#thing_witness\tabsorbed-by: alpha, which is the row that explains it\n' > "$repo/scripts/port.map.tsv"
sed -i '1i # the fixture, with the deletion explained' "$repo/scripts/port.map.tsv"
grep -v '^beta\tsilo' "$repo/scripts/port.map.tsv" > "$repo/scripts/port.map.tsv.tmp" && mv "$repo/scripts/port.map.tsv.tmp" "$repo/scripts/port.map.tsv"
git -C "$repo" add -A 2>/dev/null
out=$(cd "$repo" && PORT_ROOT="$repo" PORT_NO_TESTS=1 bash scripts/port.sh --staged 2>&1 || true)
if printf '%s' "$out" | grep -q "is deleted and"; then
  bad "8b. a deletion explained by a reduced row was still refused: $out"
else
  ok "8b. a deletion explained by a reduced row passes"
fi

# 9 (the amendment's other half). A rung that falls with no note naming the mechanism must fail.
repo2="$work/repo2"
cp -r "$repo" "$repo2"
cp "$fx/scripts/port.map.tsv.orig" "$repo2/scripts/port.map.tsv"
git -C "$repo2" add -A 2>/dev/null
git -C "$repo2" -c user.email=selftest@local -c user.name=selftest commit -qm "restore the map" 2>/dev/null
grep -v '^alpha' "$repo2/scripts/port.map.tsv" > "$repo2/scripts/port.map.tsv.tmp" && mv "$repo2/scripts/port.map.tsv.tmp" "$repo2/scripts/port.map.tsv"
git -C "$repo2" add -A 2>/dev/null
out=$(cd "$repo2" && PORT_ROOT="$repo2" PORT_NO_TESTS=1 bash scripts/port.sh --staged 2>&1 || true)
if printf '%s' "$out" | grep -q "falls from"; then
  ok "9. a rung that falls with no note naming the mechanism"
else
  bad "9. a rung fell and the staged gate said nothing: $out"
fi

if [ "$fail" = 0 ]; then
  printf 'selftest: the port meter catches every failure it names, and the clean fixture passes.\n'
else
  printf 'selftest: the gate did not catch what it claims.\n' >&2
fi
exit "$fail"
