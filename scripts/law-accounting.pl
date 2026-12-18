#!/usr/bin/perl
# Honest Phase 0 code & data accounting for engine/law:
# Reports kernel SLOC (pure generators/logic, no Mojang names), sim.rs, harness bin/,
# embedded literal table rows, generated jar-data tables, witness TSVs, and test code separately.
use strict;
use warnings;
use File::Find;

sub blanked {
    my $s = shift;
    $s =~ s{(//[^\n]*)}{' ' x length $1}ge;
    $s =~ s{("(?:\\.|[^"\\])*")}{' ' x length $1}ge;
    $s =~ s{('(?:\\.|[^'\\])')}{' ' x length $1}ge;
    return $s;
}

sub strip_test_items {
    my $src = shift;
    my $blank = blanked($src);
    my @spans;
    my $from = 0;
    while (1) {
        my $at = index($blank, '#[cfg(test)]', $from);
        last if $at < 0;
        my $p = $at + length('#[cfg(test)]');
        while (1) {
            $p++ while $p < length($blank) && substr($blank, $p, 1) =~ /\s/;
            last unless substr($blank, $p, 2) eq '#[';
            my $close = index($blank, ']', $p);
            last if $close < 0;
            $p = $close + 1;
        }
        my $depth = 0;
        my $finish;
        for (my $i = $p; $i < length($blank); $i++) {
            my $ch = substr($blank, $i, 1);
            if ($ch eq '{') { $depth++ }
            elsif ($ch eq '}') {
                $depth--;
                if ($depth == 0) { $finish = $i; last }
            } elsif ($ch eq ';' && $depth == 0) { $finish = $i; last }
        }
        $finish = length($blank) - 1 if !defined $finish;
        push @spans, [$at, $finish];
        $from = $finish + 1;
    }
    return @spans;
}

# Pure literal jar-data lines inside .rs files (e.g. RESISTANCE_BITS hex rows, ITEM_MAX_STACK tuples,
# trading OFFERS tuples, static array literal data rows) — counted separately so they aren't masked as logic
# nor hidden from total footprint.
sub is_embedded_data_line {
    my ($file, $line) = @_;
    return 1 if $line =~ /^\s*(?:0x[0-9a-fA-F]+,\s*)+$/;
    return 1 if $line =~ /^\s*\("minecraft:[^"]+",\s*[-0-9.]+\),?\s*$/;
    if ($file =~ m{(?:^|/)trading\.rs$}) {
        return 1 if $line =~ /^\s*Offer\s*\{/;
    }
    return 0;
}

sub analyze_rs {
    my @files = @_;
    my ($raw_lines, $bytes, $code_sloc, $data_sloc, $test_sloc) = (0, 0, 0, 0, 0);
    for my $f (sort @files) {
        open my $fh, '<:raw', $f or die "$f: $!";
        local $/;
        my $src = <$fh>;
        close $fh;
        $bytes += length($src);
        my $raw = () = $src =~ /\n/g;
        $raw++ if length($src) && $src !~ /\n\z/;
        $raw_lines += $raw;

        my @spans = strip_test_items($src);
        my @starts = (0);
        while ($src =~ /\n/g) { push @starts, pos($src) }
        for my $i (0 .. $#starts) {
            my $start = $starts[$i];
            my $end = $i < $#starts ? $starts[$i + 1] - 1 : length($src);
            my $line = substr($src, $start, $end - $start);
            $line =~ s/\r$//;
            next if $line =~ /^\s*$/;
            next if $line =~ m{^\s*//};
            my $in_test = 0;
            for my $s (@spans) {
                if ($start <= $s->[1] && $end > $s->[0]) { $in_test = 1; last }
            }
            if ($in_test) {
                $test_sloc++;
            } elsif (is_embedded_data_line($f, $line)) {
                $data_sloc++;
            } else {
                $code_sloc++;
            }
        }
    }
    return ($raw_lines, $bytes, $code_sloc, $data_sloc, $test_sloc);
}

my (@basis_files, @sim_files, @module_files, @bin_files, @all_src);
find(sub {
    return unless /\.rs$/;
    my $p = $File::Find::name;
    $p =~ s{\\}{/}g;
    push @all_src, $p;
    if ($p =~ m{^engine/law/src/basis/}) { push @basis_files, $p }
    elsif ($p =~ m{^engine/law/src/bin/}) { push @bin_files, $p }
    elsif ($p eq 'engine/law/src/sim.rs') { push @sim_files, $p }
    else { push @module_files, $p }
}, 'engine/law/src');

my @test_files;
find(sub {
    return unless /\.rs$/;
    my $p = $File::Find::name;
    $p =~ s{\\}{/}g;
    push @test_files, $p;
}, 'engine/law/tests');
@test_files = sort @test_files;

my @b = analyze_rs(@basis_files);
my @s = analyze_rs(@sim_files);
my @m = analyze_rs(@module_files);
my @n = analyze_rs(@bin_files);
my @t = analyze_rs(@test_files);

my $src_raw   = $b[0] + $s[0] + $m[0] + $n[0];
my $src_bytes = $b[1] + $s[1] + $m[1] + $n[1];
my $kernel_sloc = $b[2] + $m[2]; # basis + non-sim law modules (excluding bin & embedded literal rows)
my $law_code_sloc = $kernel_sloc + $s[2];
my $src_data_sloc = $b[3] + $s[3] + $m[3] + $n[3];
my $src_test_sloc = $b[4] + $s[4] + $m[4] + $n[4];
my $all_test_sloc = $src_test_sloc + $t[2] + $t[4];

# Generated jar data tables (engine/world/data top-level files for 26.2)
my ($jar_files, $jar_lines, $jar_bytes) = (0, 0, 0);
for my $f (sort glob('engine/world/data/*')) {
    next unless -f $f;
    $jar_files++;
    $jar_bytes += -s $f;
    open my $fh, '<', $f or die "$f: $!";
    $jar_lines++ while <$fh>;
    close $fh;
}

# Binary lookup tables embedded via include_bytes! in engine/law/src
my ($bin_tbl_files, $bin_tbl_bytes) = (0, 0);
for my $f (sort glob('engine/law/src/*.bin')) {
    next unless -f $f;
    $bin_tbl_files++;
    $bin_tbl_bytes += -s $f;
}

# Witness TSV tables in engine/law/tests/data
my ($wit_files, $wit_rows, $wit_bytes) = (0, 0, 0);
for my $f (sort glob('engine/law/tests/data/*.tsv')) {
    next unless -f $f;
    $wit_files++;
    $wit_bytes += -s $f;
    open my $fh, '<', $f or die "$f: $!";
    while (<$fh>) {
        next if /^\s*$/ || /^\s*#/;
        $wit_rows++;
    }
    close $fh;
}

printf "=== engine/law Honest Code vs. Table Accounting (Phase 0 Baseline) ===\n";
printf "src/ total (%d files)     : %6d raw lines, %8d B (~%d est. tokens bytes/4)\n",
    scalar(@all_src), $src_raw, $src_bytes, int($src_bytes / 4);
printf "  basis/ (%2d files)       : %6d logic SLOC, %4d inline-test SLOC (%7d B)\n",
    scalar(@basis_files), $b[2], $b[4], $b[1];
printf "  modules (%2d files)      : %6d logic SLOC, %4d literal-data, %4d inline-test SLOC (%7d B)\n",
    scalar(@module_files), $m[2], $m[3], $m[4], $m[1];
printf "  sim.rs (%2d file)        : %6d logic SLOC, %4d inline-test SLOC (%7d B)\n",
    scalar(@sim_files), $s[2], $s[4], $s[1];
printf "  src/bin/ (%2d files)     : %6d harness SLOC (%7d B)\n",
    scalar(@bin_files), $n[2], $n[1];
printf "Summary SLOC:\n";
printf "  Kernel + module logic   : %6d SLOC (basis %d + modules %d)\n", $kernel_sloc, $b[2], $m[2];
printf "  sim.rs coordinator      : %6d SLOC\n", $s[2];
printf "  Total non-bin law logic : %6d SLOC\n", $law_code_sloc;
printf "  Literal data in src/    : %6d lines\n", $src_data_sloc;
printf "  Harness src/bin/        : %6d SLOC\n", $n[2];
printf "  Tests total             : %6d SLOC (inline %d + tests/ %d across %d test files, %d B)\n",
    $all_test_sloc, $src_test_sloc, $t[2] + $t[4], scalar(@test_files), $t[1];
printf "Data & Witnesses (separate from SLOC):\n";
printf "  Jar data tables (26.2)  : %2d files, %6d lines, %7d B\n", $jar_files, $jar_lines, $jar_bytes;
printf "  Binary LUTs in src/*.bin: %2d files, %7d B\n", $bin_tbl_files, $bin_tbl_bytes;
printf "  Witness tables (.tsv)   : %2d files, %6d rows,  %7d B\n", $wit_files, $wit_rows, $wit_bytes;
