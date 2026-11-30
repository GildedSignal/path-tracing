#!/usr/bin/perl
# How much of the law do the tables judge?
#
# A counted line of engine/law/src is *judged* when it sits inside a function a test that reads a
# table from engine/law/tests/data/ names. Attribution is by name, and a bare name counts only when
# the law declares it once; a **qualified** name — `items::tick(` — counts when the file whose stem
# is that module declares it once, because the path states which `tick` is meant. A function reached
# only through a wrapper, a trait impl or an alias still scores zero: the number is a floor, never a
# ceiling. It is not executed-line coverage — this tree carries no instrumentation. Method and its
# first reading: jobs/yarn-ball/judged.md; the qualified rule and what it moved: the same file.
#
# A table is *count-protected* when a test that reads it asserts its row total, so deleting a row is
# a red build. Count protection is a control, not evidence: it says a row cannot disappear, not that
# the row's number is right. Both numbers are printed because "good tables" is the pair.
#
#   perl scripts/law-judged.pl            the fraction, per file, and the tables
#   perl scripts/law-judged.pl --names    add the functions that carry the unjudged lines
#   perl scripts/law-judged.pl --line     one line for a reader
#   perl scripts/law-judged.pl --fields   "judged base pct protected tables", for scripts/yardstick.sh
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
        push @out, { name => $name, file => $file, from => $first, to => $last };
    }
    return @out;
}

sub modules {
    # Every `pub mod NAME {…}` of a file, as { name, from, to }: the first and last line of the
    # block, so a function can be asked whether it sits inside one.
    my ($src) = @_;
    my $blank = blanked($src);
    my @starts = (0);
    while ($src =~ /\n/g) { push @starts, pos($src) }
    my @out;
    while ($blank =~ /\bpub\s+mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{/g) {
        my $name = $1;
        my $open = index($blank, '{', $-[0]);
        next if $open < 0;
        my ($depth, $end) = (0, undef);
        for (my $i = $open; $i < length($blank); $i++) {
            my $ch = substr($blank, $i, 1);
            if ($ch eq '{') { $depth++ }
            elsif ($ch eq '}') { $depth--; if ($depth == 0) { $end = $i; last } }
        }
        next unless defined $end;
        push @out, {
            name => $name,
            from => 1 + scalar(grep { $_ <= $open } @starts),
            to   => 1 + scalar(grep { $_ <= $end } @starts),
        };
    }
    return @out;
}

# 1. The tests that read a table: their text decides which names carry a verdict.
my (%reads, %test_src);
my $judged_text = '';
for my $t (@TESTDIR) {
    my $src = slurp($t);
    next unless $src =~ m{data/[A-Za-z0-9_]+\.(?:tsv|txt)};
    $test_src{$t} = $src;
    $judged_text .= $src;
    for my $fn (functions($t, $src)) {
        my $body = join "\n", (split /\n/, $src, -1)[$fn->{from} - 1 .. $fn->{to} - 1];
        push @{ $reads{$1} }, $fn while $body =~ m{data/([A-Za-z0-9_]+\.tsv)}g;
    }
}
my %called = map { $_ => 1 } ($judged_text =~ /\b([A-Za-z_][A-Za-z0-9_]*)\s*\(/g);
my (%qualified, %path);    # `module::name(` and `file::module::name(`, which say which one is meant
{   # A name in a comment is not a call. Strings stay: they carry the table paths read above.
    my $uncommented = $judged_text;
    $uncommented =~ s{//[^\n]*}{' ' x length $&}ge;
    %called = map { $_ => 1 } ($uncommented =~ /\b([A-Za-z_][A-Za-z0-9_]*)\s*\(/g);
    while ($uncommented =~ /\b([A-Za-z_][A-Za-z0-9_]*)::([A-Za-z_][A-Za-z0-9_]*)\s*\(/g) {
        $qualified{"$1::$2"} = 1;
    }
    while ($uncommented =~ /\b([A-Za-z_][A-Za-z0-9_]*)::([A-Za-z_][A-Za-z0-9_]*)::([A-Za-z_][A-Za-z0-9_]*)\s*\(/g) {
        $path{"$1::$2::$3"} = 1;
    }
}

# 2. The law's functions, and the names it declares once.
my (%declared, @fns, %src_of, %stem_of, %in_file, %nested_in, %mod_file);
my $src_counted = 0;
for my $f (@SRC) {
    my $src = slurp($f);
    $src_of{$f} = $src;
    $src_counted += counted_lines($src);
    (my $stem = $f) =~ s{^.*/}{}; $stem =~ s{\.rs$}{};
    $stem_of{$f} = $stem;
    my @mod_spans = modules($src);
    $mod_file{ $_->{name} }{ $f } = 1 for @mod_spans;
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
        $in_file{$stem}{ $fn->{name} }++ unless $inside;
        # A `pub mod sub { … }` block in this file: a function inside one is named `sub::name(`
        # by a test, and that path is as good a name as the file stem is.
        for my $m (@mod_spans) {
            next unless $fn->{from} >= $m->{from} && $fn->{to} <= $m->{to};
            $fn->{nest}{ $m->{name} } = 1;
            next if $inside;
            $nested_in{$f}{$m->{name}}{ $fn->{name} }++ ;
        }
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
        my $stem = $stem_of{$f};
        my $named = ($called{ $fn->{name} } && ($declared{ $fn->{name} } || 0) == 1)
            || ($qualified{"${stem}::$fn->{name}"} && ($in_file{$stem}{ $fn->{name} } || 0) == 1);
        if (!$named && $fn->{nest}) {
            for my $mod (sort keys %{ $fn->{nest} }) {
                # A three-segment path — `certificate::daylight::at(` — names the file and the
                # module, so it disambiguates on its own. A two-segment path, `daylight::at(`,
                # needs the whole law to declare one module of that name. Either way the module
                # must declare the function once, or the path would still be a guess.
                my $declares_once = ($nested_in{$f}{$mod}{ $fn->{name} } || 0) == 1;
                next unless $declares_once;
                $named = 1, last if $path{"${stem}::${mod}::$fn->{name}"};
                $named = 1, last if $qualified{"${mod}::$fn->{name}"}
                    && scalar(keys %{ $mod_file{$mod} || {} }) == 1;
            }
        }
        if ($named) {
            $judged += $n;
            $per_file{$f}{judged} += $n;
        } else {
            push @unjudged, [ $n, $fn->{name}, $f ];
        }
    }
    $per_file{$f}{all} = counted_lines($src_of{$f});
}

# 3. Which tables a count assertion protects.
my ($protected, @tables);
for my $t (sort @TABLES) {
    my ($base) = $t =~ m{([^/]+)\.tsv$};
    my $rows = counted_lines(slurp($t));
    my $ok = 0;
    for my $fn (@{ $reads{"$base.tsv"} || [] }) {
        my $test = $test_src{ $fn->{file} };
        my $body = join "\n", (split /\n/, $test, -1)[ $fn->{from} - 1 .. $fn->{to} - 1 ];
        for my $n ($rows, $rows - 1) {
            $ok = 1 if $body =~ /assert_eq!\([^;]*?[\s,(]$n\b/s;
        }
    }
    $protected += $ok;
    push @tables, [ $base, $rows, $ok ];
}

my $pct = $src_counted ? sprintf('%.1f', 100 * $judged / $src_counted) : '0.0';
if ($flag{'--line'}) {
    printf "judged %d of %d src lines (%s%%); %d of %d tables count-protected\n",
        $judged, $src_counted, $pct, $protected, scalar(@TABLES);
    exit 0;
}
if ($flag{'--fields'}) {
    printf "%d %d %s %d %d\n", $judged, $src_counted, $pct, $protected, scalar(@TABLES);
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

print "\ntable\trows\tcount-protected\n";
for my $r (sort { $a->[0] cmp $b->[0] } @tables) {
    printf "%s\t%d\t%s\n", $r->[0], $r->[1], $r->[2] ? 'yes' : 'no';
}
printf "count-protected %d of %d tables (a control, not evidence)\n", $protected, scalar(@TABLES);

if ($flag{'--names'}) {
    print "\nunjudged functions, by lines\n";
    for my $r ((sort { $b->[0] <=> $a->[0] } @unjudged)[0 .. 39]) {
        printf "%6d  %-36s %s\n", $r->[0], $r->[1], $r->[2];
    }
}
