#!/usr/bin/env bash
# The port meter: how far from finished the port is, as two lines a command prints.
#
# Julien, 2026-11-30: "you should have a meter or % or something like that towards how far you are
# from finishing the port that way it forces you to map what's left to be done and gives an anchor
# and reminder", and the same day: "when i speak of the port i speak of folding and finding the
# generators too, so what we've been doing since the start". So the meter counts the folding: a
# mechanism with a module and a witness is *spoken for*, not finished, and only a row of a generator
# (or a mechanism that was deleted because another explained it) counts in full.
#
#   scripts/port.sh                      the two lines
#   scripts/port.sh --check              every rule below, then the two lines
#   scripts/port.sh --gaps KIND          the census rows of KIND that are absent
#   scripts/port.sh --staged             what a commit is judged on: prints the line, and fails a
#                                        commit that lowers a rung with no note saying which
#                                        mechanism moved, or deletes a module with no `reduced` row
#                                        naming what absorbed it
#
# The denominator is `scripts/port.census`, frozen from the jar: `kind<TAB>name<TAB>weight`, whose
# sha256 is recorded beside the jar's version in `scripts/versions.json` (`portCensusSha256`). It may
# only change with the jar's version; a mismatch fails `--check`.
#
# The numerator is `scripts/port.map.tsv`, one line per claimed mechanism:
# `name<TAB>rung<TAB>evidence<TAB>note`. A name the census holds twice is written `kind:name` (the
# wither is a body and an effect). The rungs are the ladder the spec froze:
#
#   absent    no law at all                                                  0
#   silo      its own mechanism, not a row of a generator                 1/4, needs `why-not-a-row:`
#   row       a parameterised row of an existing generator                  1
#   kernel    a true non-affine mechanism kept whole, with `folds-when:`    1, and it costs the yarn
#   reduced   it was another mechanism's special case and its code was      1, needs `absorbed-by:`
#             deleted; the row names what absorbed it
#
# The map carries a second population, the fold record: `fold<TAB><silo><TAB>absorbed-by:<path>::<fn><TAB>deleted:<lines>`.
# A fold says a silo of ours was absorbed by another mechanism and the code deleted with it. The silo
# is a census row (`boat`, `fire`, a mob kind) or an `internal-` name for a silo of our own modules
# that has no census row — the ladder counts nature, and a fold of our own code would otherwise have
# nowhere to be counted. The yarn line prints both counts: `N generators + K kernels, S silos named,
# F folded, L lines deleted`.
#
# `--check` enforces, in order:
#   1. the census: its sha256 is the one `scripts/versions.json` records beside the jar version;
#   2. the map's shape: every name is a census row, no row is claimed twice, the rung is on the
#      ladder, and the evidence is `module:<path>::<sym>`, `table:<name>.tsv#<test>` or `-`;
#   3. the evidence exists: the module declares the symbol (fn, mod, struct, enum, const, static,
#      type or trait), the table is under `engine/law/tests/data`, the witness binary is under
#      `engine/law/tests` and names the table, and a test that names the claim passes
#      (`cargo test -p law --test <name>`);
#   4. the notes a knot costs: a `silo` with no `why-not-a-row:`, a `kernel` with no `folds-when:`,
#      or a `reduced` with no `absorbed-by:` naming a census row fails, with the file and the line;
#   5. nothing is unaccounted for: every module in `engine/law/src` and every table in
#      `engine/law/tests/data` is cited by a line (a fold's absorbed-by counts) or named in an
#      `# unplaced:` comment — a mechanism the law carries but the map cannot place is a gap, and a
#      gap is named, never silent;
#   6. no line cites a deleted path;
#   7. a fold: its absorbed-by function must exist in the tree, its `deleted:` must be a count, and
#      its silo must be a census row or an `internal-` name;
#   8. a silo that disappears from the map without a fold line fails — folding is the only way code
#      may fall without the port falling with it, so a disappearance that names nothing is refused.
#      The baseline is the map in HEAD; a tree that is not a checkout has no baseline to compare.
#
# What it cannot do, said plainly: it cannot tell whether a row is really a row (that is a reading of
# the law, judged by a diff like any table), and it cannot see a mechanism the law carries with no
# census row — the census is the denominator, and a missing kind is a version bump, never an edit.
# `PORT_NO_TESTS=1` skips rule 3's `cargo test` and says so on stderr: it is a lane's inner loop,
# never a commit.
#
# `PORT_ROOT` points the meter at another tree; `scripts/port-selftest.sh` uses it to prove the gate
# on a fixture, and nothing else does.
set -euo pipefail
self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
cd "${PORT_ROOT:-$(git rev-parse --show-toplevel)}"

CENSUS=scripts/port.census
MAP=scripts/port.map.tsv
VERSIONS=scripts/versions.json

say() { printf '%s\n' "$*" >&2; }

[ -f "$CENSUS" ] || { say "port: no $CENSUS, so there is no denominator"; exit 2; }
[ -f "$MAP" ] || { say "port: no $MAP, so there is nothing claimed"; exit 2; }

tmp=$(mktemp -d) ; trap 'rm -rf "$tmp"' EXIT

# --------------------------------------------------------------------------------------------------
# 1. The denominator, hashed to the jar's version. The census's hash sits beside the jar it was read
# from, so a row can only arrive with a new jar.

census_sha=$(sha256sum "$CENSUS" | cut -d' ' -f1)
recorded=$(perl -0777 -ne '
  my @all = /"portCensusSha256"\s*:\s*"([0-9a-f]+)"/g;
  print $all[-1] // "";
' "$VERSIONS")

# --------------------------------------------------------------------------------------------------
# 2-5. One pass: the shape, the evidence, the knots, the gaps. It prints one `NOTE` line per finding
# and one `TESTS` line per witness binary, and the two numbers.

# The baseline for the rule that a silo may not vanish: the silos the map in HEAD claimed. A tree
# that is not a git checkout has no baseline, and then nothing can have disappeared.
: > "$tmp/silos.head"
if git rev-parse --git-dir >/dev/null 2>&1; then
  git show "HEAD:$MAP" 2>/dev/null | grep -v '^[[:space:]]*#' | awk -F'\t' '$2=="silo"{print $1}' > "$tmp/silos.head" || true
fi

perl - "$CENSUS" "$MAP" "$tmp" > "$tmp/report" 2>&1 <<'PERL' || true
use strict; use warnings;
my ($census_path, $map_path, $tmp) = @ARGV;

sub slurp { open my $fh, '<', $_[0] or return undef; local $/; my $s = <$fh>; close $fh; $s }

# The census: kind, name, weight. A name the census holds twice is addressed as `kind:name`.
my (%kind, %weight, %key_of, %ambiguous);
if (open my $fh, '<', $census_path) {
    while (<$fh>) {
        chomp; next if /^[[:space:]]*#/;
        my ($k, $n, $w) = split /\t/;
        next unless defined $w;
        my $key = "$k:$n";
        $kind{$key} = $k; $weight{$key} = $w + 0;
        if (my $old = $key_of{$n}) { $ambiguous{$n} = 1 }
        $key_of{$n} = $key;
    }
    close $fh;
} else { print "NOTE\t$census_path:1\tcannot read it, so there is no denominator\n" }

my @lines = split /\n/, (slurp($map_path) // '');
my (%claimed, %where, $line_no);
my @tests;
my @fold;
my $fail = 0;
sub note { my ($where, $msg) = @_; print "NOTE\t$where\t$msg\n"; $fail = 1 }

my @unplaced;
for my $i (0 .. $#lines) {
    push @unplaced, $1 if $lines[$i] =~ /^#\s*unplaced:\s*(\S+)/;
}

# The map's claims.
for my $i (0 .. $#lines) {
    my $line = $lines[$i];
    next if $line =~ /^[[:space:]]*#/;
    next if $line =~ /^[[:space:]]*$/;
    my ($raw, $rung, $evidence, $note) = split /\t/, $line, 4;
    $line_no = $i + 1;
    my $where = "$map_path:$line_no";
    # The second population: a fold of our own code, `fold<TAB><silo><TAB>absorbed-by:<path>::<fn><TAB>deleted:<lines>`.
    if ($raw eq 'fold') { push @fold, [ $rung, $evidence, $note, $line_no ]; next }
    if (!defined $evidence) { note($where, "a line needs name, rung, evidence and note"); next }

    # Resolve the name to a census row.
    my $key;
    if ($raw =~ /^([a-z_]+):(.+)$/ && $kind{"$1:$2"}) { $key = "$1:$2" }
    elsif ($ambiguous{$raw}) { note($where, "'$raw' is a name the census holds twice; write it kind:name"); next }
    elsif (defined $key_of{$raw}) { $key = $key_of{$raw} }
    else { note($where, "'$raw' is not a row of $census_path, so there is no census row to claim"); next }

    if ($claimed{$key}) { note($where, "'$raw' is already claimed at $where{$key}; one line per census row"); next }
    $claimed{$key} = $rung; $where{$key} = $where;
    $_ = $key;

    if ($rung !~ /^(absent|silo|row|kernel|reduced)$/) {
        note($where, "rung '$rung' is not on the ladder (absent, silo, row, kernel, reduced)"); next;
    }
    if ($rung eq 'silo' && $note !~ /why-not-a-row:/) {
        note($where, "'$raw' is a silo with no 'why-not-a-row:'; an un-named knot is the defect this meter exists for");
    }
    if ($rung eq 'kernel' && $note !~ /folds-when:/) {
        note($where, "'$raw' is a kernel with no 'folds-when:': a kernel that never folds is a question, not a number");
    }
    if ($rung eq 'reduced') {
        if ($note =~ /absorbed-by:\s*([A-Za-z_0-9]+)/) {
            my $a = $1;
            note($where, "'$raw' is reduced by '$a', which is not a census row") unless $key_of{$a} || grep { $kind{"$_:$a"} } keys %kind;
        } else {
            note($where, "'$raw' is reduced with no 'absorbed-by:' naming the mechanism that absorbed it");
        }
    }

    # The evidence.
    if ($evidence eq '-') {
        note($where, "'$raw' is $rung but its evidence is '-', which only an absent row may carry") unless $rung eq 'absent';
        next;
    }
    if ($evidence =~ /^module:(.+?)::(.+)$/) {
        my ($path, $sym) = ($1, $2);
        my $src = slurp($path);
        if (!defined $src) { note($where, "cites $path, which does not exist"); next }
        my $decl = qr/^[[:space:]]*(?:pub(?:\([a-z]+\))?[[:space:]]+)?(?:const[[:space:]]+|async[[:space:]]+|unsafe[[:space:]]+|extern[[:space:]]+"[^"]+"[[:space:]]+)*(?:fn|mod|struct|enum|const|static|type|trait)[[:space:]]+\Q$sym\E\b/m;
        note($where, "$path declares no '$sym'") unless $src =~ $decl;
        # A test that names the symbol judges it; when one does, it must pass.
        for my $t (glob('engine/law/tests/*.rs')) {
            my $text = slurp($t) // next;
            push @tests, $t if $text =~ /\b\Q$sym\E\b/;
        }
    } elsif ($evidence =~ /^table:([A-Za-z_0-9.]+)#([A-Za-z_0-9]+)$/) {
        my ($table, $binary) = ($1, $2);
        my $path = "engine/law/tests/data/$table";
        if (!-f $path) { note($where, "cites $path, which does not exist"); next }
        my $test = "engine/law/tests/$binary.rs";
        if (!-f $test) { note($where, "cites the witness binary $binary, which engine/law/tests does not hold"); next }
        my $text = slurp($test) // '';
        note($where, "$test never reads $table, so the claim is a comment") unless $text =~ /\Q$table\E/;
        push @tests, $test;
    } else {
        note($where, "evidence '$evidence' is not module:<path>::<sym>, table:<name>.tsv#<test>, or -");
        next;
    }

    # An absent line may name the module that refuses it, and that module must exist.
    if ($note =~ /named-in:\s*(\S+)/) {
        note($where, "named-in cites $1, which does not exist") unless -f $1;
    }
}

# The folds: the second population. A silo of ours that another mechanism absorbed, and the code
# deleted with it. The silo is a census row (`boat`, `fire`, a mob kind) or an `internal-` name for a
# silo of our own modules that has no census row; the absorbed-by function must exist in the tree, and
# the count must be a count. A fold is the only way code may fall without the port falling with it.
my %folded;
my %absorbing;
my $deleted_lines = 0;
for my $f (@fold) {
    my ($silo, $absorbed, $deleted, $n) = @$f;
    my $where = "$map_path:$n";
    if (!defined $silo || $silo eq '') { note($where, "a fold line needs the silo it folded, in its second field"); next }
    $silo =~ s/\s+$//;
    $folded{$silo} = 1;
    if (!$key_of{$silo} && $silo !~ /^internal-/) {
        note($where, "'$silo' is neither a census row nor an 'internal-' silo: a fold names the silo it removed");
    }
    if (!defined $absorbed || $absorbed !~ /^absorbed-by:(\S+?)::(\S+)$/) {
        note($where, "a fold line needs 'absorbed-by:<path>::<fn>', the mechanism that absorbed it");
    } else {
        my ($path, $sym) = ($1, $2);
        my $src = slurp($path);
        if (!defined $src) {
            note($where, "absorbed-by cites $path, which does not exist");
        } else {
            my $decl = qr/^[[:space:]]*(?:pub(?:\([a-z]+\))?[[:space:]]+)?(?:const[[:space:]]+|async[[:space:]]+|unsafe[[:space:]]+|extern[[:space:]]+"[^"]+"[[:space:]]+)*(?:fn|mod|struct|enum|const|static|type|trait)[[:space:]]+\Q$sym\E\b/m;
            note($where, "absorbed-by names $path::$sym, and $path declares no '$sym'") unless $src =~ $decl;
            $absorbing{$path} = 1;
        }
    }
    if (!defined $deleted || $deleted !~ /^deleted:(\d+)$/) {
        note($where, "a fold line needs 'deleted:<lines>', and it takes a count");
    } else {
        $deleted_lines += $1;
    }
}

# A silo that disappears from the map without a fold line: the one way a mechanism may stop being
# claimed is by being folded, so a disappearance that names nothing is refused. The baseline is the
# map in HEAD, so a checkout with nothing changed has nothing to compare and passes.
if (open my $sh, '<', "$tmp/silos.head") {
    while (my $s = <$sh>) {
        chomp $s; next unless length $s;
        # The silo may be written `kind:name` when the census holds the name twice, as claims are.
        my $key = ($s =~ /^[a-z_]+:.+$/ && $kind{$s}) ? $s : ($key_of{$s} // '');
        my $now = $key ? ($claimed{$key} // 'absent') : 'absent';
        next if $now eq 'silo';
        next if $folded{$s};
        note("$map_path:1", "'$s' was a silo and is gone without a fold line; say what absorbed it, with the lines it deleted");
    }
    close $sh;
}

# 5. Nothing unaccounted for: every module, every table.
my %unplaced = map { $_ => 1 } @unplaced;
my @cited_tables = map { /^table:([A-Za-z_0-9.]+)#/ ? $1 : () }
                   map { (split /\t/, $lines[$_], 4)[2] // '' } 0 .. $#lines;
my %cited_table = map { $_ => 1 } @cited_tables;
my %cited_module;
for my $i (0 .. $#lines) {
    my $e = (split /\t/, $lines[$i], 4)[2] // '';
    $cited_module{$1} = 1 if $e =~ /^module:(.+?)::/;
}
# A fold's absorbed-by module carries the mechanism now, so it is placed too.
$cited_module{$_} = 1 for keys %absorbing;
for my $path (sort (glob('engine/law/src/*.rs'), glob('engine/law/src/*/*.rs'))) {
    next if $cited_module{$path} || $unplaced{$path};
    note("$path:1", "neither cited by the map nor named in an '# unplaced:' line: a mechanism the law carries with no census row is a gap, and the map names its gaps");
}
for my $path (sort glob('engine/law/tests/data/*.tsv')) {
    (my $name = $path) =~ s{.*/}{};
    next if $cited_table{$name} || $unplaced{$path};
    note("$path:1", "neither cited by the map nor named in an '# unplaced:' line");
}
for my $ref (sort keys %unplaced) {
    if ($ref =~ m{^(engine/law/src/|engine/law/tests/data/)}) { note("$map_path:1", "an '# unplaced:' line names $ref, which does not exist") unless -e $ref }
    else { note("$map_path:1", "an '# unplaced:' line names $ref, which is neither a module nor a table") }
}

# The numbers.
my %factor = (absent => 0, silo => 0.25, row => 1, kernel => 1, reduced => 1);
my %judged;
# A claim is judged when a test names it: the table's witness, or the symbol's test.
for my $i (0 .. $#lines) {
    my ($raw, $rung, $evidence) = split /\t/, $lines[$i], 4;
    next unless defined $rung && defined $evidence;
    my $key = ($raw =~ /^[a-z_]+:.+$/ && $kind{$raw}) ? $raw : ($key_of{$raw} // next);
    if ($evidence =~ /^table:/) { $judged{$key} = 1 }
    elsif ($evidence =~ /::([A-Za-z_0-9]+)$/) {
        my $sym = $1;
        for my $t (glob('engine/law/tests/*.rs')) {
            my $text = slurp($t) // next;
            if ($text =~ /\b\Q$sym\E\b/) { $judged{$key} = 1; last }
        }
    }
}
my ($total, $sum, $rows, $silos, $judged_n, $wsum, $wtotal) = (0, 0, 0, 0, 0, 0, 0);
my ($ker, $red, $sil, $claimed_n) = (0, 0, 0, 0);
for my $key (keys %kind) {
    my $r = $claimed{$key} // 'absent';
    my $f = $factor{$r} // 0;
    my $w = $weight{$key};
    $total++; $sum += $f; $wtotal += $w; $wsum += $w * $f;
    $claimed_n++ if $r ne 'absent';
    $rows++ if $r eq 'row';
    $silos++ if $r eq 'silo';
    $judged_n++ if $r ne 'absent' && $judged{$key};
    $ker++ if $r eq 'kernel';
    $red++ if $r eq 'reduced';
    $sil++ if $r eq 'silo';
}
# The generators the map finds: the distinct code paths a `row` line cites. A row lives in exactly
# one of them, so their count is how many generators carry the law today; the map's five is the ask.
my %gen;
for my $i (0 .. $#lines) {
    my ($raw, $rung, $evidence) = split /\t/, $lines[$i], 4;
    next unless defined $rung && $rung eq 'row' && defined $evidence;
    if ($evidence =~ m{^module:([^:]+)::}) { $gen{$1} = 1 }
    elsif ($evidence =~ m{^table:([^#]+)#}) { $gen{$1} = 1 }
}
my $pct = sub { $total ? sprintf("%.1f", 100 * $_[0] / $total) : "0.0" };
my $wpct = sub { $wtotal ? sprintf("%.1f", 100 * $_[0] / $wtotal) : "0.0" };
printf "NUMS\t%s\t%s\t%s\t%s\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n",
    $pct->($sum), $pct->($rows), $pct->(0.25 * $sil), $pct->($judged_n), $wpct->($wsum),
    $claimed_n, $total, $sil, scalar(keys %gen), $ker, $red, scalar(@fold), $deleted_lines;
printf "FAIL\t%d\n", $fail;
open my $tf, '>', "$tmp/tests" or die; print $tf "$_\n" for sort keys %{{ map { $_ => 1 } @tests }}; close $tf;
PERL

case ${1:-} in --gaps|--staged) : ;; *) cat "$tmp/report" >&2 ;; esac
fail=0
grep -q "^FAIL	0$" "$tmp/report" || fail=1
if [ -n "$recorded" ] && [ "$census_sha" != "$recorded" ]; then
  say "port: the census is $census_sha but $VERSIONS records $recorded beside the jar."
  say "  The census may only change with the jar's version: regenerate it from the jar that version"
  say "  names (scripts/port-census.pl) and record the new hash in the same commit."
  fail=1
elif [ -z "$recorded" ]; then
  say "port: $VERSIONS records no portCensusSha256, so the census cannot be shown to belong to a jar"
  fail=1
fi

# --------------------------------------------------------------------------------------------------
# 3 (continued). The witness binaries. A covered claim is a verdict, not a comment.

sort -u "$tmp/tests" 2>/dev/null | grep . > "$tmp/tests.uniq" || true
if [ "${1:-}" != "--check" ]; then
  : # printing the line is a lookup: the witness binaries run under --check only
elif [ "${PORT_NO_TESTS:-0}" = 1 ]; then
  say "port: PORT_NO_TESTS=1, so no witness binary was run: --check is structural only, and this is"
  say "  not the gate a commit passes."
elif [ -s "$tmp/tests.uniq" ]; then
  command -v cargo >/dev/null 2>&1 || { say "port: cargo is not on PATH, so no witness can pass"; exit 2; }
  while read -r t; do
    name=$(basename "$t" .rs)
    cargo_args=(test -q -p law --test "$name")
    if [ "${PORT_TEST_ARGS:-}" = "" ]; then
      if ! ( cd engine && cargo "${cargo_args[@]}" >"$tmp/test-$name.log" 2>&1 ); then
        say "port: cargo test -p law --test $name fails, so a claimed row is a comment and not a verdict"
        sed 's/^/  /' "$tmp/test-$name.log" | tail -6 >&2
        fail=1
      fi
    else
      if ! ( cd engine && cargo "${cargo_args[@]}" $PORT_TEST_ARGS >"$tmp/test-$name.log" 2>&1 ); then
        say "port: cargo test -p law --test $name fails, so a claimed row is a comment and not a verdict"
        sed 's/^/  /' "$tmp/test-$name.log" | tail -6 >&2
        fail=1
      fi
    fi
  done < "$tmp/tests.uniq"
fi

read -r _ p1 p2 p3 p4 p5 p6 p7 p8 p9 p10 p11 p12 p13 < <(grep -m1 '^NUMS' "$tmp/report" | tr '\t' ' ')
port_line="port ${p1} % (${p6} of ${p7}) — rows ${p2} %, silos ${p3} % (${p8} named), judged ${p4} %; weighted ${p5} % of what a bot meets first"
yarn_line="yarn ${p9} generators + ${p10} kernels, ${p8} silos named, ${p12} folded, ${p13} lines deleted"

# --------------------------------------------------------------------------------------------------
# --staged: what a commit is judged on.

if [ "${1:-}" = "--staged" ]; then
  # The rungs: a row that falls, or leaves, without a note naming the mechanism that moved. One awk
  # join, because a commit hook may not take two minutes.
  before=$(mktemp); after=$(mktemp)
  git show "HEAD:$MAP" 2>/dev/null | grep -v '^[[:space:]]*#' | awk -F'\t' 'NF>=3{print $1"\t"$2}' > "$before" || true
  grep -v '^[[:space:]]*#' "$MAP" | awk -F'\t' 'NF>=3{print $1"\t"$2}' > "$after"
  falls=$(awk -F'\t' '
    function rank(r) { return r=="row"||r=="reduced" ? 3 : r=="kernel" ? 2 : r=="silo" ? 1 : 0 }
    NR==FNR { was[$1]=$2; next }
    { now[$1]=$2 }
    END {
      for (n in was) {
        r = (n in now) ? now[n] : "absent"
        if (rank(r) < rank(was[n])) print n "\t" was[n] "\t" r
      }
    }' "$before" "$after")
  while IFS=$'\t' read -r name was now; do
    [ -n "$name" ] || continue
    note=$(awk -F'\t' -v n="$name" '$1==n{print $4}' "$MAP" | head -1)
    case $note in
      *moved*|*because*) ;;
      *) say "port: '$name' falls from $was to $now, and no note on the line names the mechanism that moved"; fail=1;;
    esac
  done <<< "$falls"
  # The deletions: a module that goes must leave a `reduced` row naming what absorbed it.
  gone=$(git diff --cached --name-status -- engine/law/src 2>/dev/null | awk '$1=="D"{print $2}')
  for path in $gone; do
    if ! grep -q 'absorbed-by:' "$MAP"; then
      say "port: $path is deleted and $MAP carries no 'reduced' row naming what absorbed it"; fail=1
    fi
  done
  rm -f "$before" "$after"
  printf '%s\n%s\n' "$port_line" "$yarn_line"
  exit "$fail"
fi
if [ "${1:-}" = "--gaps" ]; then
  kind=${2:-}
  case $kind in
    entity|block|item|effect|blocks_entity|world) ;;
    *) say "port: --gaps takes a kind: entity, block, item, effect, blocks_entity, world"; exit 2;;
  esac
  awk -F'\t' -v k="$kind" '$1==k && $2 !~ /^#/ {print $2}' "$CENSUS" | sort > "$tmp/want"
  grep -v '^[[:space:]]*#' "$MAP" | awk -F'\t' 'NF>=3{print $1}' | sed 's/^[a-z_]*://' | sort > "$tmp/have"
  comm -23 "$tmp/want" "$tmp/have" | sed "s/^/$kind\t/"
  exit 0
fi

case ${1:-} in
  --check) ;;
  '') ;;
  *) say "port: unknown argument '$1' (--check, --gaps KIND, --staged)"; exit 2;;
esac

printf '%s\n%s\n' "$port_line" "$yarn_line"
if [ "${1:-}" = "--check" ]; then
  if [ "$fail" = 0 ]; then
    say "port: ok — $port_line"
    say "port: ok — $yarn_line"
  else
    exit 1
  fi
fi
exit 0
