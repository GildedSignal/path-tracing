#!/usr/bin/env perl
# Worlds sampled from the jar's registries, so nature and the judge find defects by sampling
# instead of by hand.
#
# usage: perl oracles/nature/worldgen.pl <seed> <n> [out-dir]
#        writes <out-dir>/gen/w<seed>-<i>.txt for i = 1..n, each a pure function of (seed, i);
#        prints "<n> worlds\t<sha256 of every world's text>".
#        <out-dir> defaults to D:/path-tracing-target/worldgen/<seed> (generated worlds are never
#        kept in git: the seed regenerates them).
#
# The vocabulary is the corpus's own (`oracles/nature/README.md`): `box`, `ticks`, `seed`, `set`,
# `fill`, `summon`, `at T set|fill|summon`. What is drawn is the game's own registry, through the
# tables the law already holds:
#
#   blocks    engine/world/data/defaults.txt (each block's default state) and states.tsv (each
#             state's property values), so a wild draw is a state the table declares, never an
#             invented one; rules.tsv says which block is a signal source, holds a block entity,
#             pushes, blocks motion or is replaceable - that is the weighting, not a hand list.
#   entities  the kinds the judge has a row for: the summoned living kinds in
#             engine/law/src/bin/judge.rs, the `*_boat`/`*_raft` rows it plays as boats, and
#             `ender_pearl`; the boat names come from the law's own item table (use-effects.tsv).
#
# A world is one scene: a stone floor, a subject block, then the relations that make mechanisms
# meet - a block above it (gravity falls onto it), a block beside it, a fluid flooding it, a piston
# facing it, a body summoned on or over it, a support that goes away at tick T. The rest of the
# op budget is noise from the whole registry, weighted so a fluid or a redstone block turns up
# often. Every world carries at least one thing that moves, so its trace is not inert.
use strict; use warnings;
use Digest::SHA qw(sha256_hex);
use File::Path qw(make_path);
use File::Spec;

my ($seed, $n, $out) = @ARGV;
usage() unless defined $seed && defined $n && $n =~ /^[0-9]+$/;
$out = "D:/path-tracing-target/worldgen/$seed" unless defined $out;
sub usage { die "usage: worldgen.pl <seed> <n> [out-dir]\n" }

my $here = File::Spec->rel2abs(__FILE__);
$here =~ s{[/\\][^/\\]+$}{};
my $root = File::Spec->rel2abs("$here/../..");
my $data = "$root/engine/world/data";
-d $data or die "worldgen: no law tables at $data\n";

# ---- the tables ---------------------------------------------------------------------------------

# defaults.txt: one line per registry block, its default state (`name` or `name[k=v,...]`).
# states.tsv:   `name<TAB>id<TAB>prop:v,v,v<TAB>...`: the states the law knows, per property.
# rules.tsv:    `name<TAB>hardness<TAB>tool<TAB>conductor<TAB>sturdy<TAB>push<TAB>motion<TAB>
#               water<TAB>lava<TAB>replaceable<TAB>signal<TAB>entity<TAB>container` (no namespace).
my (@names, %props, %defaults, %rules);
open my $fh, '<', "$data/defaults.txt" or die "worldgen: $data/defaults.txt: $!\n";
while (<$fh>) {
  s/\r?\n//; next unless length;
  my ($name, $rest) = /^(\S+?)(?:\[(.*)\])?$/ or next;
  push @names, $name;
  $defaults{$name} = [map { my ($k, $v) = split /=/, $_, 2; [$k, $v] } split /,/, ($rest // '')];
}
close $fh;
open $fh, '<', "$data/states.tsv" or die "worldgen: states.tsv: $!\n";
while (<$fh>) {
  s/\r?\n//; next unless length; next if /^#/;
  my ($name, undef, @cols) = split /\t/;
  my @p;
  for my $c (@cols) {
    my ($k, $v) = split /:/, $c, 2;
    push @p, [$k, [split /,/, $v]];
  }
  $props{$name} = \@p if @p;
}
close $fh;
open $fh, '<', "$data/rules.tsv" or die "worldgen: rules.tsv: $!\n";
while (<$fh>) {
  s/\r?\n//; next unless length; next if /^#/;
  my ($name, $hard, undef, undef, undef, $push, $motion, undef, undef, $replace, $signal, $entity, $container) = split /\t/;
  $rules{$name} = { hardness => $hard + 0, push => $push // 'NORMAL', motion => $motion // 'false',
                    replaceable => $replace // 'false', signal => $signal // 'false',
                    entity => $entity // 'n', container => $container // '' };
}
close $fh;

# The entities the judge plays (`judge.rs`): its summoned living kinds, its boat and raft rows, and
# the pearl. Parsed from the file, so the day the judge grows a row the generator draws it.
my @entities;
{
  open $fh, '<', "$root/engine/law/src/bin/judge.rs" or die "worldgen: judge.rs: $!\n";
  my $text = do { local $/; <$fh> };
  close $fh;
  my ($living) = $text =~ /\(width, height, eye\) = match kind \{(.*?)\n\s*\};/s;
  my %kind;
  $kind{$1} = 1 while ($living // '') =~ /"([a-z_]+)" => \(/g;
  $kind{'ender_pearl'} = 1 if $text =~ /kind == "ender_pearl"/;
  # A boat or a raft is any `*_boat` / `*_raft` name the law's item table knows.
  if ($text =~ /ends_with\("_boat"\)/) {
    open $fh, '<', "$data/use-effects.tsv" or die "worldgen: use-effects.tsv: $!\n";
    while (<$fh>) { $kind{$1} = 1 while /minecraft:([a-z_]+_(?:boat|raft))\b/g }
    close $fh;
  }
  push @entities, sort keys %kind;
}
@entities or die "worldgen: the judge names no summoned kind\n";

# ---- the families, weighted toward the mechanics that meet each other ----------------------------
# Not a hand-written block list: `rules.tsv`'s own columns plus the registry names' own words.
my %family_of;
my %weight = (fluid => 6, gravity => 5, redstone => 6, shape => 4, plant => 3, container => 3, solid => 4, pushable => 3);
my %palette;    # family -> [names]
for my $name (@names) {
  my $b = $name; $b =~ s/^minecraft://; $b =~ s/\[.*//;
  next if $b =~ /^(air|cave_air|void_air|structure_void|moving_piston|piston_head|light|barrier|debug_stick)$/;
  my $r = $rules{$b};
  my $f = 'solid';
  $f = 'fluid' if $b eq 'water' || $b eq 'lava';
  $f = 'gravity' if $b =~ /^(sand|red_sand|gravel|anvil|suspicious_sand|suspicious_gravel)$/ || $b =~ /_concrete_powder$/;
  $f = 'redstone' if $f eq 'solid' && (($r && $r->{signal} eq 'true')
      || $b =~ /(redstone|piston|repeater|comparator|observer|dispenser|dropper|lamp|lever|button|pressure_plate|tripwire|target|daylight_detector|sculk_sensor|copper_bulb|lightning_rod|hopper|rail|note_block|^tnt$)/);
  $f = 'plant' if $f eq 'solid' && $b =~ /(sapling|flower|_bush|cactus|sugar_cane|bamboo|kelp|seagrass|vine|lily_pad|mushroom|fungus|crop|carrots|potatoes|beetroots|wheat|melon|pumpkin|sweet_berry|glow_lichen|hanging_roots|azalea|fern|grass|dripleaf|spore_blossom|torchflower|pitcher|moss|propagule|cocoa|nether_wart|chorus|roots|leaves|_stem$)/;
  $f = 'shape' if $f eq 'solid' && $b =~ /(slab|stairs|fence|pane|door|trapdoor|grindstone|ladder|scaffolding|chain|lantern|_wall$)/;
  $f = 'container' if $f eq 'solid' && $r && $r->{entity} eq 'y';
  $family_of{$name} = $f;
  push @{$palette{$f}}, $name;
  # What a piston may push: `rules.tsv`'s own push reaction, so the column a piston must refuse is
  # made of the blocks the jar would move.
  push @{$palette{pushable}}, $name if $r && $r->{push} eq 'NORMAL' && $r->{motion} eq 'true';
}
for my $f (keys %weight) { delete $weight{$f} unless @{$palette{$f} // []} }
my @noise = qw(fluid gravity redstone shape plant container solid);   # `drawn`: never `pushable`, a subset

# ---- the random: a 32-bit LCG, so a (seed, i) pair is a stream, whatever perl is built for ------
package Rng;
sub new {
  my ($class, $seed, $i) = @_;
  my $s = 0;
  $s = ($s * 131 + ord $_) % 4294967296 for split //, "$seed#" . ($i + 1);
  my $self = bless { x => $s }, $class;
  $self->step for 1 .. 8;
  $self;
}
sub step { my $self = shift; $self->{x} = (1664525 * $self->{x} + 1013904223) % 4294967296 }
sub below { my ($self, $n) = @_; return 0 if $n < 1; $self->step; ($self->{x} >> 16) % $n }
sub one_in { my ($self, $n) = @_; $self->below($n) == 0 }
sub pick { my ($self, @v) = @_; $v[$self->below(scalar @v)] }
# A wide seed for the scenario's `seed` line: eighteen digits, inside a Java long.
sub wide { my $self = shift; sprintf '%d%09d', 100000000 + $self->below(900000000), $self->below(1000000000) }
package main;

# ---- a block, as one of the table's states -------------------------------------------------------

# One state string: the default, or - one draw in three - a wild state whose every property comes
# from states.tsv's own list for it (so it is a state the law declares).
sub state {
  my ($r, $name) = @_;
  my $base = $defaults{$name} // [];
  my @p = map { [@$_] } @$base;
  if ($props{$name} && $r->one_in(3)) {
    # the table's order, so the same state always prints the same way
    @p = map { my ($k, $vals) = @$_; [$k, $r->pick(@$vals)] } @{$props{$name}};
  }
  return $name unless @p;
  return $name . '[' . join(',', map { "$_->[0]=$_->[1]" } @p) . ']';
}

sub block { my ($r, @families) = @_; my @f = grep { $palette{$_} } @families;
  my $total = 0; $total += $weight{$_} for @f;
  my $k = $r->below($total); my $f = $f[0];
  for (@f) { $k -= $weight{$_}; $f = $_ if $k < 0; last if $k < 0 }
  return state($r, $r->pick(@{$palette{$f}}));
}

sub drawn { my ($r) = @_; block($r, @noise) }

# ---- a redstone gadget: two mechanisms meeting in one place --------------------------------------
# Each builder is 3..6 ops and names the mistake it is there to catch, in the jar's own terms: a
# piston that must refuse a column longer than twelve (`PistonStructureResolver`), a repeater whose
# delay is not one tick (`RepeaterBlock`), two sources reaching one wire line in an order
# (`DefaultRedstoneWireBlock`'s neighbour walk), an observer watching what a piston moves, and a
# piston whose head has a body where it goes (`PistonMovingBlockEntity`'s contact).
sub gadget {
  my ($r, $side, $op, $x, $z, $entities, $top) = @_;
  my $e = $side - 1;
  my $axis = $r->below(2);                       # the gadget runs along x or along z
  my $dir = $r->one_in(2) ? 1 : -1;
  my $facing = $axis ? ($dir == 1 ? 'south' : 'north') : ($dir == 1 ? 'east' : 'west');
  my $back = $axis ? ($dir == 1 ? 'north' : 'south') : ($dir == 1 ? 'west' : 'east');
  my $cell = sub { my $k = shift; $axis ? [$x, $z + $dir * $k] : [$x + $dir * $k, $z] };
  my $fits = sub { my $c = shift; $c->[0] >= 0 && $c->[0] <= $e && $c->[1] >= 0 && $c->[1] <= $e };
  my $lever = sub { my ($p) = @_; "minecraft:lever[face=floor,facing=$facing,powered=$p]" };
  # The switch goes beside the machine, never on the subject's own cell: a lever on the floor powers
  # the block it stands on and every redstone part next to it.
  my $switch = sub { my ($k) = @_;   # beside cell $k, perpendicular to the gadget's axis
    my $c = $cell->($k);
    for my $d ([0, 1], [0, -1], [1, 0], [-1, 0]) {
      my $p = [$c->[0] + $d->[0], $c->[1] + $d->[1]];
      next unless $fits->($p);
      next if $p->[0] == $x && $p->[1] == $z;
      return $p;
    }
    return undef;
  };
  my $kind = $r->pick(qw(piston_row piston_row repeater sources observer body_push body_push));

  if ($kind eq 'piston_row') {                   # a column longer than the twelve a piston may move
    my $c = $cell->(1);
    return unless $fits->($c);
    # Exactly twelve: the most a piston may move, so a law that moves eleven parts here and one that
    # moves thirteen does too (`PistonStructureResolver.MAX_PUSH_DEPTH`).
    my $n = $top - 2 < 12 ? $top - 2 : 12;
    $n = 3 if $n < 3;
    $op->("set $c->[0] 1 $c->[1] minecraft:piston[facing=up,extended=false]");
    $op->("fill $c->[0] 2 $c->[1] $c->[0] " . (1 + $n) . " $c->[1] " . block($r, 'pushable'));
    my $s = $switch->(1);
    if ($s) {
      $op->("set $s->[0] 1 $s->[1] " . $lever->('false'));
      $op->("at 1 set $s->[0] 1 $s->[1] " . $lever->('true'));
    }
    return;
  }
  if ($kind eq 'body_push') {                    # a body where the head goes, and one in front of it
    my $p = $cell->(1); my $b1 = $cell->(2); my $b2 = $cell->(3);
    return unless $fits->($p) && $fits->($b1);
    $op->("set $p->[0] 1 $p->[1] minecraft:piston[facing=$facing,extended=false]");
    $op->("at 0 summon minecraft:" . $r->pick(@$entities) . ' ' . ($b1->[0] + 0.5) . ' 1 ' . ($b1->[1] + 0.5) . ' 0 0 0 0');
    $op->("at 0 summon minecraft:" . $r->pick(@$entities) . ' ' . ($b2->[0] + 0.5) . ' 1 ' . ($b2->[1] + 0.5) . ' 0 0 0 0')
      if $fits->($b2) && $r->one_in(2);
    my $s = $switch->(1);
    if ($s) {
      $op->("set $s->[0] 1 $s->[1] " . $lever->('false'));
      $op->("at 1 set $s->[0] 1 $s->[1] " . $lever->('true'));
    }
    return;
  }
  if ($kind eq 'repeater') {                     # a delay that is not one tick, switched mid-run
    my $d = 1 + $r->below(4);
    my $l0 = $cell->(1); my $rep = $cell->(2); my $lamp = $cell->(3);
    return unless $fits->($l0) && $fits->($rep) && $fits->($lamp);
    $op->("set $rep->[0] 1 $rep->[1] minecraft:repeater[delay=$d,facing=$facing,locked=false,powered=false]");
    $op->("set $l0->[0] 1 $l0->[1] " . $lever->('false'));
    $op->("set $lamp->[0] 1 $lamp->[1] minecraft:redstone_lamp[lit=false]");
    my $t = 1 + $r->below(12);
    $op->("at $t set $l0->[0] 1 $l0->[1] " . $lever->('true'));
    $op->("at " . ($t + 1 + $r->below(8)) . " set $l0->[0] 1 $l0->[1] " . $lever->('false')) if $r->one_in(2);
    return;
  }
  if ($kind eq 'sources') {                      # two sources reaching one wire line, one late
    my ($a, $w1, $w2, $b) = map { $cell->($_) } 1 .. 4;
    return unless $fits->($a) && $fits->($w2) && $fits->($b);
    $op->("set $a->[0] 1 $a->[1] " . $lever->('true'));
    $op->("fill $w1->[0] 1 $w1->[1] $w2->[0] 1 $w2->[1] minecraft:redstone_wire");
    $op->("at " . (1 + $r->below(14)) . " set $b->[0] 1 $b->[1] " . $lever->('true'));
    return;
  }
  # observer: what a piston moves, seen by an observer, and the lamp that answers it a tick later
  my ($obs, $blk, $pis) = map { $cell->($_) } 1 .. 3;
  return unless $fits->($obs) && $fits->($blk) && $fits->($pis);
  $op->("set $obs->[0] 1 $obs->[1] minecraft:observer[facing=$facing,powered=false]");
  $op->("set $blk->[0] 1 $blk->[1] " . block($r, 'pushable'));
  $op->("set $pis->[0] 1 $pis->[1] minecraft:piston[facing=$back,extended=false]");
  my $s = $switch->(3);
  if ($s) {
    $op->("set $s->[0] 1 $s->[1] " . $lever->('false'));
    $op->("at 1 set $s->[0] 1 $s->[1] " . $lever->('true'));
  }
}
# ---- a world ------------------------------------------------------------------------------------

sub world {
  my ($seed, $i) = @_;
  my $r = Rng->new($seed, $i);
  my $side = 5 + $r->below(5);            # the floor is $side x $side cells, 0..$side-1
  my $top = 12 + $r->below(7);            # headroom: twelve pushed blocks and the piston under them
  my $ticks = 20 + $r->below(181);        # the corpus's own span: 20..200
  my $wide = $r->wide;
  my $lo = -3; my $hi = $side + 2;
  my @lines = (
    "# worldgen: seed $seed, world $i (every line a function of that pair)",
    "box $lo -2 $lo $hi $top $hi",
    "ticks $ticks",
    "seed $wide",
    "fill 0 0 0 " . ($side - 1) . " 0 " . ($side - 1) . ' minecraft:stone',
  );
  my @ops;        # each op is one line: a set, a fill or a summon (an `at T` op is one line too)
  my $op = sub { push @ops, @_ };

  # A rim on one random side: the corner cases meet a wall, not a drop (corpus.pl's `walls`).
  if ($r->one_in(2)) {
    my $e = $side - 1;
    $op->($r->one_in(2) ? "fill 0 1 0 $e 2 0 minecraft:stone" : "fill 0 1 0 0 2 $e minecraft:stone");
  }

  # The subject: a mechanism-weighted block in a cell of the floor, sometimes above it to fall.
  my $x = 1 + $r->below($side - 2);
  my $z = 1 + $r->below($side - 2);
  my $drop = $r->one_in(3);
  my $sy = $drop ? 2 + $r->below(5) : 1;
  my $subject = drawn($r);
  $subject = block($r, 'gravity') if $drop && $r->one_in(2);
  $op->("set $x $sy $z $subject");

  # The relations: what makes two mechanisms meet. Each is one op, drawn without repeats.
  my %did;
  my @order = qw(above beside slip gadget summon timed support);
  my %rw = (above => 4, beside => 4, slip => 3, gadget => 9, summon => 6, timed => 4, support => 3);
  my $k = 1 + $r->below(4);
  while ($k-- > 0) {
    my @pool = grep { !$did{$_} } @order;
    last unless @pool;
    my $total = 0; $total += $rw{$_} for @pool;
    my $pick = $r->below($total); my $rel = $pool[0];
    for (@pool) { $pick -= $rw{$_}; $rel = $_ if $pick < 0; last if $pick < 0 }
    $did{$rel} = 1;
    if ($rel eq 'above') {                       # what falls onto, flows onto, or sits on the subject
      $op->("set $x " . ($sy + 1) . " $z " . block($r, 'gravity', 'gravity', 'fluid', 'plant', 'container', 'solid'));
    } elsif ($rel eq 'beside') {                 # what pushes, powers, holds or breaks beside it
      my @d = ([1, 0], [-1, 0], [0, 1], [0, -1]);
      my $d = $r->pick(@d);
      my $bx = $x + $d->[0]; my $bz = $z + $d->[1];
      next if $bx < 0 || $bz < 0 || $bx > $side - 1 || $bz > $side - 1;
      $op->("set $bx $sy $bz " . block($r, 'fluid', 'redstone', 'shape', 'plant', 'container', 'solid'));
    } elsif ($rel eq 'support') {                # the floor cell under it: a shape, a fluid, a hole
      my $what = $r->below(3);
      $op->("set $x 0 $z " . ($what == 0 ? "minecraft:water" : $what == 1 ? block($r, 'shape') : "minecraft:air"));
    } elsif ($rel eq 'flood') {                  # a fluid beside it, at the level it sits on
      my $fx = $x + 1; $fx = $x - 2 if $fx > $side - 2;
      $op->("fill $fx 1 $z $fx 1 $z " . ($r->one_in(3) ? 'minecraft:lava' : 'minecraft:water'));
    } elsif ($rel eq 'slip') {                   # a surface a body slides on, and the body sliding
      my @slip = qw(ice packed_ice blue_ice slime_block honey_block soul_sand);
      my $b = $r->pick(@slip);
      my $x1 = $x + $r->below(3); $x1 = $x if $x1 > $side - 1;
      $op->("fill $x 0 $z $x1 0 $z minecraft:$b");
      my $vx = $r->one_in(2) ? sprintf('%.2f', ($r->below(7) + 2) / 10) : '0.0';
      my $vz = $vx eq '0.0' ? sprintf('%.2f', ($r->below(7) + 2) / 10) : '0.0';
      $op->("at 0 summon minecraft:" . $r->pick(@entities) . ' ' . ($x1 + 0.5) . " 1 " . ($z + 0.5) . " $vx 0.0 $vz 0");
    } elsif ($rel eq 'gadget') {                 # a piston, a repeater, two sources: the machines
      gadget($r, $side, $op, $x, $z, \@entities, $top);
    } elsif ($rel eq 'summon') {                 # a body on it, over it, or in what it holds
      my $n = $r->one_in(4) ? 2 : 1;             # a pair pushes each other
      my $ey = $sy + $r->pick(0, 0, 1, 2);
      for my $p (0 .. $n - 1) {
        my @move = $r->one_in(2)
          ? ('0.0', '-0.2', '0.0')
          : (sprintf('%.2f', ($r->below(7) - 3) / 10), '0.0', sprintf('%.2f', ($r->below(7) - 3) / 10));
        $op->("at 0 summon minecraft:" . $r->pick(@entities) . ' ' . ($x + 0.5 + $p) . " $ey " . ($z + 0.5) . ' ' . join(' ', @move) . ' 0');
      }
    } elsif ($rel eq 'timed') {                  # the world edited while it runs
      my $cap = $ticks - 1 < 40 ? $ticks - 1 : 40;
      my $t = 1 + $r->below($cap > 0 ? $cap : 1);
      my $what = $r->below(5);
      if ($what == 0) { $op->("at $t set $x 1 $z minecraft:air") }                              # the support block goes
      elsif ($what == 1) { $op->("at $t set $x 0 $z minecraft:air") }                           # the floor opens
      elsif ($what == 2) { $op->("at $t set $x " . ($sy + 2) . " $z minecraft:" . ($r->one_in(4) ? 'lava' : 'water')) }
      elsif ($what == 3) { $op->("at $t summon minecraft:" . $r->pick(@entities) . ' ' . ($x + 0.5) . ' ' . ($sy + 3) . ' ' . ($z + 0.5) . ' 0 -0.2 0 0') }
      else { $op->("at $t set $x 1 $z " . drawn($r)) }
    }
    last if @ops >= 10;                          # leave the budget for noise, never cut a gadget
  }

  # The rest of the budget: noise from the whole registry, so the subject is not the only thing.
  my $want = 2 + $r->below(11);            # 2..12 ops, the corpus's own range
  while (@ops < $want) {
    if ($r->one_in(3)) {                   # a small platform or a column
      my $px = $r->below($side); my $pz = $r->below($side);
      my $b = drawn($r);
      $op->("fill $px 1 $pz $px " . (1 + $r->below($top > 4 ? 3 : 1)) . " $pz $b");
    } else {
      $op->("set " . $r->below($side) . ' ' . (1 + $r->below($top > 5 ? 3 : 1)) . ' ' . $r->below($side) . ' ' . drawn($r));
    }
  }
  splice @ops, 12 if @ops > 12;

  # Nothing that moves is a world that proves nothing: one is added when the scene drew none.
  unless ($did{gadget} || $did{slip} || $did{summon} || $did{timed} || $drop
          || grep { /water|lava/ } @ops) {
    my $fx = 1 + $r->below($side - 2);
    splice @ops, 11 if @ops >= 12;
    $op->("at 1 set $fx 2 " . (1 + $r->below($side - 2)) . ' minecraft:water');
  }

  return join("\n", @lines, @ops) . "\n";
}
# ---- write them ---------------------------------------------------------------------------------

make_path("$out/gen");
my @texts;
for my $i (1 .. $n) {
  my $text = world($seed, $i);
  push @texts, $text;
  my $path = "$out/gen/w$seed-$i.txt";
  open my $f, '>', $path or die "worldgen: $path: $!\n";
  binmode $f;
  print $f $text;
  close $f;
}
printf "%d worlds\t%s\n", $n, sha256_hex(join('', @texts));
