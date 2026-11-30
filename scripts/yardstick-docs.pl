#!/usr/bin/perl
# Reads the docs and prints every number in them that no command produces.
#
#   perl scripts/yardstick-docs.pl <readings> <doc>...
#
# <readings> holds one `source<TAB>key<TAB>text` line per recorded value (scripts/yardstick.sh
# writes it from scripts/meters/*). <doc> is a doc this instrument guards: README.md and every file
# under map/. The output is one violation per line, tab-separated, so the caller decides what is
# fatal and what is debt:
#
#   SPAN   file  line  message   a `<!-- meter:source:key -->text<!-- /meter -->` span whose text is
#                                not what the command recorded, or a span naming a reading that does
#                                not exist, or a span not closed on its line. Always fatal.
#   CLAIM  file  line  line      a numeric claim outside every span and without `<!-- proposal -->`
#                                on its line: a number that no command here produces and no author
#                                has claimed. Fatal in a converted doc, counted as debt elsewhere.
#
# Two shapes are legal for a number, and no others:
#   quoted     inside a span, byte-equal to the recorded reading — the command's own text;
#   proposal   the line carries <!-- proposal -->: no command produces this number, and the author
#              keeps it true (a Fermi floor, a flight's clock, another job's figure).
#
# Lines inside a `<!-- yardstick -->` … `<!-- /yardstick -->` block are the instrument's own line
# and are compared by scripts/yardstick.sh, not re-audited here.
#
# The audited units are the ones the map quotes work, time, size and speed in: ticks, µs/ms/ns/s,
# orders, m/s, bytes (B, B/entry, B/bot, bytes, KB, MB, GB), and the law's own counts (lines, code
# lines, raw, files, rows, tables, witnesses). `T = 583` is audited too: T is the one currency. A
# unit outside this list is not audited — percentages, block counts, coordinates — and that gap is
# named in `scripts/yardstick.sh`'s header rather than hidden here.
use strict; use warnings;

my ($readings_file, @docs) = @ARGV;
die "usage: yardstick-docs.pl <readings> <doc>...\n" unless $readings_file && @docs;

# A measurement: a number (or a range of them) followed by a unit the map prices work in.
my $unit = qr{(?:ticks?|µs|us|ns|ms|s|orders?|m/s|B/entry|B/bot|bytes|KB|MB|GB|code lines|raw|files|lines|rows|tables|witnesses?)};
my $number = qr{[0-9][0-9,._]*(?:\s*[–—-]\s*[0-9][0-9,._]*)?};
my $claim = qr{(?:(?<![A-Za-z0-9_])$number\s*(?:\s+B(?![A-Za-z0-9])|$unit)(?![A-Za-z0-9_])|\bT\s*=\s*[0-9])};

my %reading;
open my $rf, '<', $readings_file or die "$readings_file: $!\n";
while (<$rf>) {
    chomp; my @f = split /\t/, $_, 3;
    next unless @f == 3;
    $reading{"$f[0]:$f[1]"} = $f[2];
}
close $rf;

sub trim { my $s = shift; $s =~ s/^\s+//; $s =~ s/\s+$//; $s }

for my $doc (@docs) {
    open my $fh, '<', $doc or die "$doc: $!\n";
    my @lines = <$fh>;
    close $fh;
    my $in_block = 0;
    my $port_block = 0;
    for my $i (0 .. $#lines) {
        my $n = $i + 1;
        my $line = $lines[$i];
        $line =~ s/\r?\n$//;
        # The instrument's own line: the shell compares it byte for byte.
        if ($line =~ /<!--\s*yardstick\s*-->/) { $in_block = 1; next }
        if ($line =~ /<!--\s*\/yardstick\s*-->/) { $in_block = 0; next }
        next if $in_block;
        # The port's own two lines: scripts/yardstick.sh compares them with scripts/port.sh, so the
        # meter and the instrument cannot disagree about a number either doc prints.
        if ($line =~ /<!--\s*port\s*-->/) { $port_block = 1; next }
        if ($line =~ /<!--\s*\/port\s*-->/) { $port_block = 0; next }
        next if $port_block;

        # 1. Every span must quote its command exactly, and name a reading that exists.
        my $masked = $line;
        while ($masked =~ /<!--\s*meter:([A-Za-z0-9._-]+):([A-Za-z0-9._-]+)\s*-->/g) {
            my ($source, $key, $from, $after) = ($1, $2, $-[0], $+[0]);
            my $close = index($masked, '<!-- /meter -->', $after);
            if ($close < 0) {
                print "SPAN\t$doc\t$n\topens meter:$source:$key but never closes it with <!-- /meter --> on the same line\n";
                $masked = substr($masked, 0, $from) . (' ' x (length($masked) - $from));
                last;
            }
            my $text = trim(substr($masked, $after, $close - $after));
            my $want = $reading{"$source:$key"};
            if (!defined $want) {
                print "SPAN\t$doc\t$n\tnames meter:$source:$key, which no command records; known readings: ",
                    join(' ', map { s/:/./r } sort keys %reading), "\n";
            } elsif ($text ne $want) {
                print "SPAN\t$doc\t$n\tprints \"$text\" for meter:$source:$key, but the command recorded \"$want\"\n";
            }
            my $end = $close + length('<!-- /meter -->');
            substr($masked, $from, $end - $from) = ' ' x ($end - $from);
            pos($masked) = $end;
        }

        # 2. A number outside every span is either a proposal or a defect.
        next if $line =~ /<!--\s*proposal\s*-->/;
        next unless $masked =~ $claim;
        print "CLAIM\t$doc\t$n\t", trim($line), "\n";
    }
}
