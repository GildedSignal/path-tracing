#!/usr/bin/perl
# Lines of the law: non-blank, non-comment.
#   perl scripts/law-lines.pl [files...]        every .rs under engine/law/src; prints "code / total"
#   perl scripts/law-lines.pl --with-tests      prints "counted code test"
#   perl scripts/law-lines.pl --test-spans      prints one "START:END" per #[cfg(test)] item
# `code` leaves out #[cfg(test)] items; `counted` includes them, per map/principles.md 21: lines are
# counted with the tests, so moving a test out of src cannot shrink the number. `total` still counts
# every line, test or not, blank and comment included.
#
# A #[cfg(test)] item is removed by finding its extent, not by watching the next line: the
# attribute may be followed by further attributes, a blank line, or a multi-line signature.
# Braces inside strings, char literals and comments are blanked first, so they cannot unbalance
# the match.
use strict; use warnings; use File::Find;

my %flag = map { $_ => 1 } grep { /^--/ } @ARGV;
@ARGV = grep { !/^--/ } @ARGV;

sub blanked {
    # Same length as the input, with string/char/comment contents replaced by spaces, so that
    # byte offsets stay valid for the caller.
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
        # Skip any further attribute lines that belong to the same item.
        my $p = $at + length('#[cfg(test)]');
        while (1) {
            $p++ while $p < length($blank) && substr($blank, $p, 1) =~ /\s/;
            last unless substr($blank, $p, 2) eq '#[';
            my $close = index($blank, ']', $p);
            last if $close < 0;
            $p = $close + 1;
        }
        # The item ends at the first ';' at depth 0, or at the matching '}' of its body.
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

my @files = @ARGV;
find(sub { push @files, $File::Find::name if /\.rs$/ }, 'engine/law/src') unless @files;
my ($code, $total, $counted) = (0, 0, 0);
for my $file (sort @files) {
    open my $fh, '<', $file or die "$file: $!";
    local $/;
    my $src = <$fh>;
    close $fh;
    my $raw = () = $src =~ /\n/g;
    $raw++ if length($src) && $src !~ /\n\z/;
    $total += $raw;

    my @spans = strip_test_items($src);
    my @line_starts = (0);
    while ($src =~ /\n/g) { push @line_starts, pos($src) }
    my ($c, $all) = (0, 0);
    for my $i (0 .. $#line_starts) {
        my $start = $line_starts[$i];
        my $end = $i < $#line_starts ? $line_starts[$i + 1] - 1 : length($src);
        my $in_test = 0;
        for my $s (@spans) {
            if ($start <= $s->[1] && $end > $s->[0]) { $in_test = 1; last }
        }
        my $line = substr($src, $start, $end - $start);
        next if $line =~ /^\s*$/;
        next if $line =~ m{^\s*//};
        $all++;
        $c++ unless $in_test;
    }
    if ($flag{'--test-spans'}) {
        for my $s (@spans) {
            my $first = 1 + scalar grep { $_ <= $s->[0] } @line_starts;
            my $last  = 1 + scalar grep { $_ <= $s->[1] } @line_starts;
            print "$first:$last\n";
        }
    }
    $code += $c;
    $counted += $all;
    print "$c\t$file\n" if $ENV{PER_FILE};
}
print "$counted $code " . ($counted - $code) . "\n" if $flag{'--with-tests'};
print "$code / $total\n" unless $flag{'--with-tests'} || $flag{'--test-spans'};
