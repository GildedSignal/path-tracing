#!/usr/bin/perl
# How much of the law do the tables judge?
#
# A counted line of engine/law/src is *judged* when it sits inside a function whose name a test that
# reads a table from engine/law/tests/data/ calls. Attribution is by name, and only for a name the
# law declares once, so a function reached through a wrapper, a trait impl or an alias scores zero:
# the number is a floor, never a ceiling. It is not executed-line coverage — this tree carries no
# instrumentation. Method and its first reading: jobs/yarn-ball/judged.md.
#
# A table's rows are counted by the walker's own rule (engine/law/tests/support/walk.rs): a row is a
# line that is not blank and does not open with `#`. A cite is not a row, so adding a header line
# moves nothing, and an assertion written against the true total matches it instead of missing it by
# the number of headers.
#
# A table is *count-protected* when a `#[test]` asserts a literal against its row total in one
# assertion that names the table and counts it, so deleting a row is a red build:
#
#   assert_eq!(rows_of(include_str!("data/x.tsv")), 12)      a counter handed the table's own bytes
#   assert_eq!(walk::rows!("data/x.tsv", kinds).len(), 12)   the walk's length
#
# A number that merely sits in a test naming the table protects nothing: it is a coincidence, and a
# coincidence that moves when a header is added is not a control. A count assertion whose number is
# not the table's total is printed as `stale` rather than counted, because an instrument that hides a
# wrong assertion would be the defect it exists to catch. Count protection is still a control, not
# evidence: it says a row cannot disappear, not that the row's number is right. Both numbers are
# printed because "good tables" is the pair.
#
#   perl scripts/law-judged.pl            the fraction, per file, and the tables
#   perl scripts/law-judged.pl --names    add the functions that carry the unjudged lines
#   perl scripts/law-judged.pl --line     one line for a reader
#   perl scripts/law-judged.pl --fields   "judged base pct protected tables rows", for scripts/yardstick.sh
use strict; use warnings;

my %flag = map { $_ => 1 } grep { /^--/ } @ARGV;
my @SRC = (glob('engine/law/src/*.rs'), glob('engine/law/src/*/*.rs'));
my @TESTDIR = (glob('engine/law/tests/*.rs'), glob('engine/law/tests/*/*.rs'));
my @TABLES = glob('engine/law/tests/data/*.tsv');

sub slurp { open my $fh, '<', $_[0] or die "$_[0]: $!"; local $/; my $s = <$fh>; close $fh; $s }

sub counted_lines {
    # The same rule as scripts/law-lines.pl: non-blank, non-`//`, optionally inside one span.
    my ($src, $from, $to) = @_;
    my @l = split /\n/, $src, -1;
    my $c = 0;
    for my $i (0 .. $#l) {
        next if defined $from && ($i + 1 < $from || $i + 1 > $to);
        next if $l[$i] =~ /^\s*$/;
        next if $l[$i] =~ m{^\s*//};
        $c++;
    }
    return $c;
}

sub blanked {
    # Strings, chars and comments become spaces of the same length, so a brace inside one cannot
    # unbalance the span search and byte offsets stay usable.
    my $s = shift;
    $s =~ s{(//[^\n]*)}{' ' x length $1}ge;
    $s =~ s{("(?:\\.|[^"\\])*")}{' ' x length $1}ge;
    $s =~ s{('(?:\\.|[^'\\])')}{' ' x length $1}ge;
    return $s;
}

sub functions {
    # Every `fn NAME(...) {…}`, as { name, file, from, to }: the first and last line of the body.
    my ($file, $src) = @_;
    my $blank = blanked($src);
    my @starts = (0);
    while ($src =~ /\n/g) { push @starts, pos($src) }
    my @out;
    while ($blank =~ /\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*[(<]/g) {
        my $name = $1;
        my $at = $-[0];
        my $after = pos($blank);
        my $brace = index($blank, '{', $after);
        my $semi = index($blank, ';', $after);
        next if $brace < 0;
        next if $semi >= 0 && $semi < $brace;      # `fn f();` in a trait: no body
        my ($depth, $end) = (0, undef);
        for (my $i = $brace; $i < length($blank); $i++) {
            my $ch = substr($blank, $i, 1);
            if ($ch eq '{') { $depth++ }
            elsif ($ch eq '}') { $depth--; if ($depth == 0) { $end = $i; last } }
        }
        next unless defined $end;
        my $first = 1 + scalar grep { $_ <= $brace } @starts;
        my $last = 1 + scalar grep { $_ <= $end } @starts;
        push @out, { name => $name, file => $file, from => $first, to => $last,
                     at => scalar(grep { $_ <= $at } @starts) };
    }
    return @out;
}

sub row_lines {
    # The walker's rule, so the two instruments cannot disagree about what a row is: not blank, and
    # not a line that opens with `#`. A carriage return is not content.
    my $src = shift;
    my $rows = 0;
    for my $line (split /\n/, $src, -1) {
        $line =~ s/\r\z//;
        next if $line =~ /^\s*$/;
        next if $line =~ /^\s*#/;
        $rows++;
    }
    return $rows;
}

sub is_test {
    # `#[test]`, or an attribute path ending in `test` (`#[tokio::test]`). `#[cfg(test)]` is not one,
    # and neither is `#[test_case]`: the word has to end there.
    my ($src, $from) = @_;
    my @line = split /\n/, $src, -1;
    my $test = 0;
    for (my $i = $from - 2; $i >= 0; $i--) {
        my $l = $line[$i];
        if ($l =~ m{^\s*#\[\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*test\s*[\](]}) { $test = 1; next }
        next if $l =~ /^\s*#\[/;      # another attribute of the same item
        next if $l =~ m{^\s*///};     # its doc comment
        last;
    }
    return $test;
}

sub split_top {
    # A call's arguments, split where its own commas are: a comma inside a nested call or a string is
    # not a separator.
    my $inner = shift;
    my @out;
    my $cur = '';
    my $depth = 0;
    my @ch = split //, $inner;
    for (my $i = 0; $i < @ch; $i++) {
        my $c = $ch[$i];
        if ($c eq '"') {
            my $from = $i;
            $i++;
            while ($i < @ch) {
                if ($ch[$i] eq '\\') { $i += 2; next }
                last if $ch[$i] eq '"';
                $i++;
            }
            $cur .= substr($inner, $from, $i - $from + 1);
            next;
        }
        if ($c eq '(' || $c eq '[' || $c eq '{') { $depth++; $cur .= $c; next }
        if ($c eq ')' || $c eq ']' || $c eq '}') { $depth--; $cur .= $c; next }
        if ($c eq ',' && $depth == 0) { push @out, $cur; $cur = ''; next }
        $cur .= $c;
    }
    push @out, $cur;
    return @out;
}

sub assert_args {
    # Every `assert_eq!` in a body: its top-level arguments and the offset it starts at. Comments are
    # blanked (a name in a comment is not an assertion); strings keep their text, because a table's
    # path lives in one, and a `)` inside either cannot close the call.
    my $src = shift;
    my $seen = $src;
    $seen =~ s{(//[^\n]*)}{' ' x length $1}ge;
    my @out;
    while ($seen =~ /\bassert_eq!\s*\(/g) {
        my $open = pos($seen) - 1;
        my ($depth, $end) = (0, undef);
        for (my $i = $open; $i < length($seen); $i++) {
            my $c = substr($seen, $i, 1);
            if ($c eq '"' || ($c eq q{'} && substr($seen, $i) =~ /^'(?:\\.|[^'\\])'/)) {
                my $close = $c;
                $i++;
                while ($i < length($seen)) {
                    my $d = substr($seen, $i, 1);
                    if ($d eq '\\') { $i += 2; next }
                    last if $d eq $close;
                    $i++;
                }
                next;
            }
            if ($c eq '(') { $depth++ }
            elsif ($c eq ')') { $depth--; if ($depth == 0) { $end = $i; last } }
        }
        last unless defined $end;
        my $inner = substr($seen, $open + 1, $end - $open - 1);
        push @out, [ [ split_top($inner) ], $open ];
        pos($seen) = $end + 1;
    }
    return @out;
}

sub table_counted {
    # The table whose row total one side of an assertion is, or nothing. It has to name the table and
    # count a walk of that table's own bytes: the walk's length, or a counter handed its
    # `include_str!`. A failure message is never read, so naming the table in a message while
    # counting something else — the coincidence this rule exists to refuse — cannot pass.
    my $expr = shift // '';
    my %named;
    while ($expr =~ m{"(?:tests/)?data/([A-Za-z0-9_]+\.tsv)"}g) { $named{$1} = 1 }
    return undef unless keys %named == 1;
    my ($file) = keys %named;
    return $file if $expr =~ /\.len\(\)\s*$/ && $expr =~ /\b(?:rows!|Table::)/;
    return $file
        if $expr =~ /^\s*[A-Za-z_][A-Za-z0-9_:]*\s*\(\s*include_str!\(\s*"(?:tests\/)?data\/\Q$file\E"\s*\)\s*\)\s*$/;
    return undef;
}

# 1. The tests that read a table: their text decides which names carry a verdict.
my (%reads, %test_src, %all_test_src);
my $judged_text = '';
for my $t (@TESTDIR) {
    my $src = slurp($t);
    $all_test_src{$t} = $src;
    next unless $src =~ m{data/[A-Za-z0-9_]+\.(?:tsv|txt)};
    $test_src{$t} = $src;
    $judged_text .= $src;
    for my $fn (functions($t, $src)) {
        my $body = join "\n", (split /\n/, $src, -1)[$fn->{from} - 1 .. $fn->{to} - 1];
        push @{ $reads{$1} }, $fn while $body =~ m{data/([A-Za-z0-9_]+\.tsv)}g;
    }
}
my %called = map { $_ => 1 } ($judged_text =~ /\b([A-Za-z_][A-Za-z0-9_]*)\s*\(/g);
{   # A name in a comment is not a call. Strings stay: they carry the table paths read above.
    my $uncommented = $judged_text;
    $uncommented =~ s{//[^\n]*}{' ' x length $&}ge;
    %called = map { $_ => 1 } ($uncommented =~ /\b([A-Za-z_][A-Za-z0-9_]*)\s*\(/g);
}

# 2. The law's functions, and the names it declares once.
my (%declared, @fns, %src_of);
my $src_counted = 0;
for my $f (@SRC) {
    my $src = slurp($f);
    $src_of{$f} = $src;
    $src_counted += counted_lines($src);
    my @in_test;
    open my $sp, '-|', 'perl', 'scripts/law-lines.pl', '--test-spans', $f or die;
    while (<$sp>) { chomp; my ($a, $b) = split /:/; push @in_test, [ $a, $b ] }
    close $sp;
    for my $fn (functions($f, $src)) {
        # A test item's own helpers are not the law: nothing in tests/ can call them.
        my $inside = 0;
        for my $s (@in_test) { $inside = 1 if $fn->{from} >= $s->[0] && $fn->{from} <= $s->[1] }
        $fn->{in_test} = $inside;
        $declared{ $fn->{name} }++ unless $inside;
        push @fns, $fn;
    }
}

my ($body_lines, $judged) = (0, 0);
my (%per_file, @unjudged);
for my $f (@SRC) {
    my $covered_to = 0;    # a nested fn's lines are already the outer fn's
    for my $fn (sort { $a->{from} <=> $b->{from} } grep { $_->{file} eq $f } @fns) {
        next if $fn->{in_test};
        next if $fn->{from} <= $covered_to;
        $covered_to = $fn->{to};
        my $n = counted_lines($src_of{$f}, $fn->{from}, $fn->{to});
        $body_lines += $n;
        if ($called{ $fn->{name} } && ($declared{ $fn->{name} } || 0) == 1) {
            $judged += $n;
            $per_file{$f}{judged} += $n;
        } else {
            push @unjudged, [ $n, $fn->{name}, $f ];
        }
    }
    $per_file{$f}{all} = counted_lines($src_of{$f});
}

# 3. Which tables a count assertion protects, read from the tests themselves: the literal, the table
# it counts, and where it stands. A `#[test]` is where an assertion runs; a helper nothing calls is
# not read as protection, and the report prints what it skipped rather than counting it.
my %asserted;
for my $t (sort keys %all_test_src) {
    my $src = $all_test_src{$t};
    for my $fn (functions($t, $src)) {
        next unless is_test($src, $fn->{at});
        my $body = join "\n", (split /\n/, $src, -1)[ $fn->{from} - 1 .. $fn->{to} - 1 ];
        for my $found (assert_args($body)) {
            my ($args, $offset) = @$found;
            next if @$args < 2;
            my ($left, $right) = ($args->[0], $args->[1]);
            my ($n, $expr);
            if    ($left  =~ /^\s*([0-9][0-9_]*)\s*$/) { ($n, $expr) = ($1, $right) }
            elsif ($right =~ /^\s*([0-9][0-9_]*)\s*$/) { ($n, $expr) = ($1, $left) }
            next unless defined $n;
            my $file = table_counted($expr);
            next unless defined $file;
            $n =~ s/_//g;
            my $line = $fn->{from} + (() = substr($body, 0, $offset) =~ /\n/g);
            push @{ $asserted{$file} }, { n => $n, at => "$t:$line" };
        }
    }
}

my ($protected, $walked, @tables, @stale);
for my $t (sort @TABLES) {
    my ($base) = $t =~ m{([^/]+)\.tsv$};
    my $rows = row_lines(slurp($t));
    $walked += $rows;
    my @claims = @{ $asserted{"$base.tsv"} || [] };
    my ($ok, $where) = (0, '');
    for my $claim (@claims) {
        if ($claim->{n} == $rows) { ($ok, $where) = (1, $claim->{at}) unless $ok }
    }
    push @stale, [ $base, $rows, join(' ', map { "$_->{n} at $_->{at}" } @claims) ] if @claims && !$ok;
    $protected += $ok;
    push @tables, [ $base, $rows, $ok, $ok ? $where : (@claims ? 'stale' : '') ];
}

my $pct = $src_counted ? sprintf('%.1f', 100 * $judged / $src_counted) : '0.0';
if ($flag{'--line'}) {
    printf "judged %d of %d src lines (%s%%); witnesses %d rows in %d tables, %d count-protected\n",
        $judged, $src_counted, $pct, $walked, scalar(@TABLES), $protected;
    exit 0;
}
if ($flag{'--fields'}) {
    printf "%d %d %s %d %d %d\n", $judged, $src_counted, $pct, $protected, scalar(@TABLES), $walked;
    exit 0;
}

printf "judged %d of %d counted src lines = %s%%\n", $judged, $src_counted, $pct;
printf "in a function body %d lines; the judging tests %d lines in %d files\n\n",
    $body_lines, counted_lines(join("\n", values %test_src)), scalar(keys %test_src);

print "file\tcounted\tjudged\tpercent\n";
for my $f (sort { $per_file{$b}{all} <=> $per_file{$a}{all} } grep { $per_file{$_}{all} } keys %per_file) {
    my $j = $per_file{$f}{judged} || 0;
    printf "%s\t%d\t%d\t%.0f%%\n", $f, $per_file{$f}{all}, $j, 100 * $j / $per_file{$f}{all};
}

print "\ntable\trows\tcount-protected\tasserted at\n";
for my $r (sort { $a->[0] cmp $b->[0] } @tables) {
    printf "%s\t%d\t%s\t%s\n", $r->[0], $r->[1], $r->[2] ? 'yes' : 'no', $r->[3];
}
printf "count-protected %d of %d tables (a control, not evidence); the walker counts %d rows\n",
    $protected, scalar(@TABLES), $walked;
if (@stale) {
    print "\nstale: an assertion names the table's total and the number is not the table's\n";
    for my $r (sort { $a->[0] cmp $b->[0] } @stale) {
        printf "  %s has %d rows; asserts %s\n", $r->[0], $r->[1], $r->[2];
    }
}

if ($flag{'--names'}) {
    print "\nunjudged functions, by lines\n";
    for my $r ((sort { $b->[0] <=> $a->[0] } @unjudged)[0 .. 39]) {
        printf "%6d  %-36s %s\n", $r->[0], $r->[1], $r->[2];
    }
}
