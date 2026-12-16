#!/usr/bin/env perl
# The corpus: scenarios by family, each family with its plain case, its extremes and seeded chaos.
# usage: perl oracles/nature/corpus.pl <out-dir>   (writes <out-dir>/<family>/<name>.txt)
#
# A scenario is a claim about nature we have not checked yet; nature checks it, the judge holds the
# law to it. Families follow what the bot meets first: fluids, gravity, redstone, pistons, bodies.
use strict; use warnings;
my $out = shift or die "usage: corpus.pl <out-dir>\n";
my %n;

sub emit {
  my ($family, $name, $text) = @_;
  mkdir "$out"; mkdir "$out/$family";
  open my $f, '>', "$out/$family/$name.txt" or die;
  print $f $text; close $f; $n{$family}++;
}
# A floor of stone at y=0, and a traced box with a rim of three cells around the floor and two
# below it, so what leaves the floor (a flow off the edge, a body thrown out) is still seen.
sub head { my ($ticks, $seed, $h) = @_; $h //= 15;
  "box -3 -2 -3 18 $h 18\nticks $ticks\nseed $seed\nfill 0 0 0 15 0 15 minecraft:stone\n" }
# A ring of stone one cell outside the floor: the corner cases meet walls, not a drop.
sub walls { "fill -1 0 -1 16 2 -1 minecraft:stone\nfill -1 0 16 16 2 16 minecraft:stone\n"
  . "fill -1 0 -1 -1 2 16 minecraft:stone\nfill 16 0 -1 16 2 16 minecraft:stone\n" }

# ---- fluids --------------------------------------------------------------------------------------
for my $f (['water', 60], ['lava', 200]) {
  my ($k, $t) = @$f;
  emit('fluid', "${k}_source_flat", head($t, 1) . "at 0 set 8 1 8 minecraft:$k\n");
  emit('fluid', "${k}_corner", head($t, 1) . walls() . "at 0 set 0 1 0 minecraft:$k\n");
  emit('fluid', "${k}_off_ledge", head($t, 1) . "fill 0 1 0 15 4 15 minecraft:stone\nfill 6 1 6 15 4 15 minecraft:air\nat 0 set 3 5 3 minecraft:$k\n");
  emit('fluid', "${k}_into_hole", head($t, 1) . "set 9 0 8 minecraft:air\nset 9 -1 8 minecraft:stone\nat 0 set 8 1 8 minecraft:$k\n");
  emit('fluid', "${k}_channel", head($t, 1) . "fill 0 1 0 15 1 15 minecraft:stone\nfill 1 1 7 15 1 7 minecraft:air\nat 0 set 1 1 7 minecraft:$k\n");
  emit('fluid', "${k}_staircase", head($t, 1) . join('', map { "fill $_ 1 0 15 " . (9 - $_) . " 15 minecraft:stone\n" } 1..8) . "at 0 set 1 10 8 minecraft:$k\n");
  emit('fluid', "${k}_falling_column", head($t, 1, 30) . "at 0 set 8 30 8 minecraft:$k\n");
  emit('fluid', "${k}_breaks_flowers", head($t, 1) . "fill 0 1 0 15 1 15 minecraft:dandelion\nfill 7 1 7 9 1 9 minecraft:air\nat 0 set 8 1 8 minecraft:$k\n");
  emit('fluid', "${k}_against_doors", head($t, 1) . "set 8 1 9 minecraft:oak_door[half=lower,facing=north]\nset 8 2 9 minecraft:oak_door[half=upper,facing=north]\nset 9 1 8 minecraft:oak_sign\nset 7 1 8 minecraft:ladder[facing=west]\nat 0 set 8 1 8 minecraft:$k\n");
  emit('fluid', "${k}_removed", head($t, 1) . "at 0 set 8 1 8 minecraft:$k\nat 20 set 8 1 8 minecraft:air\n");
}
emit('fluid', 'water_meets_lava_flowing', head(200, 1) . "at 0 set 2 1 8 minecraft:water\nat 0 set 13 1 8 minecraft:lava\n");
emit('fluid', 'lava_onto_water_source', head(80, 1) . "set 8 1 8 minecraft:water\nfill 0 1 0 15 1 15 minecraft:stone\nset 8 1 8 minecraft:water\nat 0 set 8 3 8 minecraft:lava\n");
emit('fluid', 'water_onto_lava_source', head(80, 1) . "fill 0 1 0 15 1 15 minecraft:stone\nset 8 1 8 minecraft:lava\nat 0 set 8 3 8 minecraft:water\n");
emit('fluid', 'infinite_source', head(60, 1) . "fill 0 1 0 15 1 15 minecraft:stone\nfill 6 1 8 8 1 8 minecraft:air\nat 0 set 6 1 8 minecraft:water\nat 0 set 8 1 8 minecraft:water\n");
emit('fluid', 'water_on_slabs', head(60, 1) . "fill 0 1 0 15 1 15 minecraft:stone_slab[type=bottom]\nat 0 set 8 2 8 minecraft:water\n");
emit('fluid', 'waterlogged_stairs', head(60, 1) . "fill 4 1 4 12 1 12 minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]\nat 0 set 8 2 8 minecraft:water\n");

# ---- gravity -------------------------------------------------------------------------------------
for my $b (qw(sand red_sand gravel anvil chipped_anvil white_concrete_powder suspicious_sand)) {
  for my $h (1, 2, 5, 16, 40) {
    my $top = $h + 1;
    emit('gravity', "${b}_h$h", head($h * 2 + 40, 1, $top + 2) . "at 0 set 8 $top 8 minecraft:$b\n");
  }
}
# The anvil's roll: `0.05 + 0.05 i` with `i` the fall in cells, so heights near ten are near even
# odds, and each height across many seeds is a test of the random itself, not of the fall.
# The seeds are wide: java.util.Random's first nextFloat is nearly the same (about 0.73) for every
# small seed, so small seeds would never test the roll at all.
for my $h (6 .. 13) { for my $s (1 .. 12) {
  my $top = $h + 1;
  my $seed; { use integer; $seed = (-7046029254386353131 * ($s * 1000 + $h)) & 4611686018427387903; }
  emit('random', "anvil_roll_h${h}_s$s", head($h * 2 + 30, $seed, $top + 2) . "at 0 set 8 $top 8 minecraft:anvil\n");
} }
emit('gravity', 'sand_onto_torch', head(60, 1) . "set 8 1 8 minecraft:torch\nat 0 set 8 8 8 minecraft:sand\n");
emit('gravity', 'sand_onto_slab', head(60, 1) . "set 8 1 8 minecraft:stone_slab[type=bottom]\nat 0 set 8 8 8 minecraft:sand\n");
emit('gravity', 'sand_onto_fence', head(60, 1) . "set 8 1 8 minecraft:oak_fence\nat 0 set 8 8 8 minecraft:sand\n");
emit('gravity', 'sand_onto_rail', head(60, 1) . "set 8 1 8 minecraft:rail\nat 0 set 8 8 8 minecraft:sand\n");
emit('gravity', 'sand_tower_10', head(80, 1) . join('', map { "set 8 " . ($_ + 3) . " 8 minecraft:sand\n" } 1..10) . "at 0 set 8 1 8 minecraft:air\nat 0 set 8 2 8 minecraft:air\nat 0 set 8 3 8 minecraft:air\nat 0 set 8 4 8 minecraft:sand\n");
emit('gravity', 'concrete_powder_into_water', head(60, 1) . "fill 0 1 0 15 3 15 minecraft:stone\nfill 6 1 6 10 3 10 minecraft:water\nat 0 set 8 10 8 minecraft:white_concrete_powder\n");
emit('gravity', 'gravel_through_water_column', head(80, 1, 20) . "fill 8 1 8 8 12 8 minecraft:water\nat 0 set 8 15 8 minecraft:gravel\n");
emit('gravity', 'sand_onto_falling_sand', head(80, 1, 30) . "at 0 set 8 10 8 minecraft:sand\nat 3 set 8 28 8 minecraft:sand\n");
emit('gravity', 'anvil_onto_cow', head(80, 1, 20) . "at 0 summon minecraft:cow 8.5 1 8.5 0 0 0 0\nat 5 set 8 15 8 minecraft:anvil\n");
emit('gravity', 'sand_grid_25', head(80, 1, 20) . join('', map { my ($x, $z) = (2 + 3 * ($_ % 5), 2 + 3 * int($_ / 5)); "at 0 set $x " . (5 + $_ % 7) . " $z minecraft:sand\n" } 0..24));

# ---- redstone ------------------------------------------------------------------------------------
emit('redstone', 'lever_wire_15', head(40, 1) . join('', map { "set $_ 1 8 minecraft:redstone_wire[east=side,west=side,north=none,south=none,power=0]\n" } 1..15) . "set 0 1 8 minecraft:stone\nat 2 set 0 2 8 minecraft:lever[face=floor,facing=east,powered=true]\n");
emit('redstone', 'torch_and_lamp', head(40, 1) . "set 8 1 8 minecraft:redstone_lamp[lit=false]\nat 1 set 9 1 8 minecraft:redstone_torch[lit=true]\n");
for my $d (1..4) {
  emit('redstone', "repeater_delay_$d", head(40, 1) . "set 4 1 8 minecraft:repeater[delay=$d,facing=west,locked=false,powered=false]\nset 5 1 8 minecraft:redstone_lamp[lit=false]\nat 1 set 3 1 8 minecraft:redstone_block\nat 20 set 3 1 8 minecraft:air\n");
}
emit('redstone', 'torch_clock', head(120, 1) . "set 8 1 8 minecraft:stone\nset 8 2 8 minecraft:redstone_wire\nset 9 1 8 minecraft:redstone_wall_torch[facing=east,lit=true]\nset 9 1 9 minecraft:redstone_wire\nset 8 1 9 minecraft:redstone_wire\nat 1 set 7 1 8 minecraft:redstone_wire\n");
emit('redstone', 'observer_clock', head(80, 1) . "set 8 1 8 minecraft:observer[facing=east,powered=false]\nset 9 1 8 minecraft:observer[facing=west,powered=false]\nat 1 set 8 2 8 minecraft:stone\n");
emit('redstone', 'comparator_subtract', head(40, 1) . "set 4 1 8 minecraft:comparator[facing=west,mode=subtract,powered=false]\nset 4 1 7 minecraft:redstone_wire\nset 4 1 6 minecraft:redstone_torch\nset 5 1 8 minecraft:redstone_lamp\nat 1 set 3 1 8 minecraft:redstone_block\n");
emit('redstone', 'door_by_button', head(60, 1) . "set 8 1 8 minecraft:iron_door[half=lower,facing=north,open=false]\nset 8 2 8 minecraft:iron_door[half=upper,facing=north,open=false]\nset 9 1 8 minecraft:stone\nat 1 set 9 1 9 minecraft:stone_button[face=wall,facing=south,powered=false]\nat 2 cmd setblock ~x 1 ~z minecraft:air\n");

# ---- pistons -------------------------------------------------------------------------------------
for my $len (1, 2, 11, 12, 13) {
  emit('piston', "push_$len", head(40, 1) . "set 2 1 8 minecraft:piston[facing=east,extended=false]\n" . join('', map { "set " . (2 + $_) . " 1 8 minecraft:oak_planks\n" } 1..$len) . "at 1 set 1 1 8 minecraft:redstone_block\nat 20 set 1 1 8 minecraft:air\n");
}
emit('piston', 'sticky_pull', head(40, 1) . "set 2 1 8 minecraft:sticky_piston[facing=east,extended=false]\nset 3 1 8 minecraft:stone\nat 1 set 1 1 8 minecraft:redstone_block\nat 12 set 1 1 8 minecraft:air\n");
emit('piston', 'sticky_zero_tick', head(40, 1) . "set 2 1 8 minecraft:sticky_piston[facing=east,extended=false]\nset 3 1 8 minecraft:stone\nat 1 set 1 1 8 minecraft:redstone_block\nat 2 set 1 1 8 minecraft:air\n");
emit('piston', 'obsidian_blocks', head(30, 1) . "set 2 1 8 minecraft:piston[facing=east,extended=false]\nset 3 1 8 minecraft:stone\nset 4 1 8 minecraft:obsidian\nat 1 set 1 1 8 minecraft:redstone_block\n");
emit('piston', 'slime_structure', head(40, 1) . "set 2 1 8 minecraft:sticky_piston[facing=east,extended=false]\nfill 3 1 7 4 2 9 minecraft:slime_block\nset 5 1 8 minecraft:sand\nset 3 3 8 minecraft:gravel\nat 1 set 1 1 8 minecraft:redstone_block\nat 15 set 1 1 8 minecraft:air\n");
emit('piston', 'slime_honey_split', head(40, 1) . "set 2 1 8 minecraft:sticky_piston[facing=east,extended=false]\nset 3 1 8 minecraft:slime_block\nset 3 1 9 minecraft:honey_block\nset 3 2 8 minecraft:stone\nat 1 set 1 1 8 minecraft:redstone_block\nat 15 set 1 1 8 minecraft:air\n");
emit('piston', 'pushes_torch_breaks', head(30, 1) . "set 2 1 8 minecraft:piston[facing=east,extended=false]\nset 3 1 8 minecraft:torch\nat 1 set 1 1 8 minecraft:redstone_block\n");
emit('piston', 'pushes_cow', head(40, 1) . "set 2 1 8 minecraft:piston[facing=east,extended=false]\nat 0 summon minecraft:cow 3.5 1 8.5 0 0 0 0\nat 1 set 1 1 8 minecraft:redstone_block\n");
emit('piston', 'up_under_sand', head(40, 1) . "set 8 1 8 minecraft:piston[facing=up,extended=false]\nset 8 2 8 minecraft:sand\nset 8 3 8 minecraft:sand\nat 1 set 7 1 8 minecraft:redstone_block\nat 10 set 7 1 8 minecraft:air\n");

# ---- bodies --------------------------------------------------------------------------------------
for my $k (qw(cow pig zombie)) {
  emit('body', "${k}_drop_3", head(40, 1) . "at 0 summon minecraft:$k 8.5 4 8.5 0 0 0 0\n");
  emit('body', "${k}_fling", head(60, 1, 20) . "at 0 summon minecraft:$k 3.5 1 8.5 0.9 0.6 -0.2 90\n");
  emit('body', "${k}_into_water", head(80, 1) . "fill 0 1 0 15 3 15 minecraft:water\nat 0 summon minecraft:$k 8.5 6 8.5 0 0 0 0\n");
}
emit('body', 'cow_on_ice', head(40, 1) . "fill 0 0 0 15 0 15 minecraft:packed_ice\nat 0 summon minecraft:cow 3.5 1 8.5 0.5 0 0 0\n");
emit('body', 'cow_on_soul_sand', head(40, 1) . "fill 0 0 0 15 0 15 minecraft:soul_sand\nat 0 summon minecraft:cow 3.5 1 8.5 0.5 0 0 0\n");
emit('body', 'cow_onto_slime', head(80, 1, 20) . "fill 0 0 0 15 0 15 minecraft:slime_block\nat 0 summon minecraft:cow 8.5 12 8.5 0 0 0 0\n");
emit('body', 'cow_onto_hay', head(60, 1, 20) . "fill 0 0 0 15 0 15 minecraft:hay_block\nat 0 summon minecraft:cow 8.5 12 8.5 0 0 0 0\n");
emit('body', 'cows_crammed', head(60, 1) . join('', map { "at 0 summon minecraft:cow 8." . (4 + $_) . " 1 8.5 0 0 0 0\n" } 0..4));
emit('body', 'boat_drop', head(40, 1) . "at 0 summon minecraft:oak_boat 8.5 5 8.5 0 0 0 0\n");
emit('body', 'boat_on_water', head(60, 1) . "fill 0 1 0 15 1 15 minecraft:water\nat 0 summon minecraft:oak_boat 8.5 2 8.5 0.4 0 0 0\n");
# A pearl thrown at 1.2 flies about 56 cells east, so its box holds the whole flight: nature simulates a
# box plus 16 cells rounded out to chunks, and a body leaving that freezes where it was (at tick 49 here,
# with the law still flying), which reads as a parting and is not one.
emit('body', 'pearl_throw', "box -3 -2 -3 80 20 18\nticks 60\nseed 1\nfill 0 0 0 15 0 15 minecraft:stone\n"
  . "at 0 summon minecraft:ender_pearl 2.5 3 8.5 1.2 0.5 0 0\n");
emit('body', 'tnt_primed', head(100, 1) . "fill 4 1 4 12 3 12 minecraft:oak_planks\nat 0 summon minecraft:tnt 8.5 4 8.5 0 0 0 0\n");
emit('body', 'item_on_ice', head(80, 1) . "fill 0 0 0 15 0 15 minecraft:ice\nat 0 cmd summon minecraft:item ~x 1 ~z {Item:{id:\"minecraft:stone\",count:1},Motion:[0.3d,0.2d,0.1d]}\n");
emit('body', 'minecart_on_rail', head(60, 1) . join('', map { "set $_ 1 8 minecraft:rail[shape=east_west]\n" } 1..14) . "at 0 summon minecraft:minecart 2.5 1 8.5 0.4 0 0 0\n");

# ---- chaos: a seeded box of active blocks, then one edit -----------------------------------------
my @palette = qw(air air air air stone sand gravel water lava redstone_block redstone_wire oak_planks
  slime_block torch oak_fence glass red_sand white_concrete_powder ice);
for my $seed (1..40) {
  srand($seed);
  my $t = head(100, $seed, 10);
  for my $x (2..13) { for my $y (1..8) { for my $z (2..13) {
    next if rand() < 0.75;
    $t .= "set $x $y $z minecraft:$palette[int rand @palette]\n";
  } } }
  $t .= "at 1 set 7 9 7 minecraft:sand\nat 1 set 2 1 2 minecraft:water\n";
  emit('chaos', sprintf("box_%02d", $seed), $t);
}
printf "%s %d\n", $_, $n{$_} for sort keys %n;
