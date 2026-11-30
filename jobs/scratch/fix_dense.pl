#!/usr/bin/env perl
# Re-point dense.rs's composite at one world: `MobWorld` is gone, the cow is a
# column of `SimWorld`.
use strict; use warnings;
my $f = 'engine/law/tests/dense.rs';
open my $in, '<', $f or die $!;
my @l = <$in>; close $in;
my @out;
for my $line (@l) {
    if ($line =~ /^use law::mob::\{self, Draw, Mob, MobWorld, COW\};/) {
        push @out, "use law::mob::{self, Draw, Mob, COW};\n";
        next;
    }
    if ($line =~ /^\s*let mut mobs = MobWorld::new\(&base\);/) {
        push @out, "    // The cow rides the same world's calendar: `Class::Mob` is a column of `SimWorld` beside\n";
        push @out, "    // the cell's and the fluid's, so one `step_tick` carries the bot, the line and the cow.\n";
        next;
    }
    if ($line =~ /^\s*let cow = mobs\.spawn\(&COW, Vec3::new\(COW_AT\[0\], COW_AT\[1\], COW_AT\[2\]\), 0, &record\);/) {
        push @out, "    let cow = sim.spawn(&COW, Vec3::new(COW_AT[0], COW_AT[1], COW_AT[2]), 0, &record);\n";
        next;
    }
    if ($line =~ /^\s*let start_cow = cow_fields\(mobs\.mob\(cow\)\);/) {
        push @out, "    let start_cow = cow_fields(sim.mob(cow));\n";
        next;
    }
    if ($line =~ /^\s*let start_draws = mobs\.draws_taken\(cow\);/) {
        push @out, "    let start_draws = sim.draws_taken(cow);\n";
        next;
    }
    if ($line =~ /^\s*if mobs\.step_tick\(\)\.turns > 0 \{/) {
        push @out, "        if tick.mob_ticks_ran > 0 {\n";
        next;
    }
    if ($line =~ /^\s*woken \+= mobs\.edit\(\[COW_AT\[0\] as i32, -1, COW_AT\[2\] as i32\]\)\.len\(\);/) {
        push @out, "            woken += sim\n";
        push @out, "                .player_edit([COW_AT[0] as i32, -1, COW_AT[2] as i32], soul_sand())\n";
        push @out, "                .len();\n";
        next;
    }
    if ($line =~ /^\s*let cow_now = cow_fields\(mobs\.mob\(cow\)\);/) {
        push @out, "        let cow_now = cow_fields(sim.mob(cow));\n";
        next;
    }
    if ($line =~ /^\s*assert_eq!\(mobs\.draws_taken\(cow\), start_draws \+ turns,/) {
        push @out, "        assert_eq!(sim.draws_taken(cow), start_draws + turns,\n";
        next;
    }
    if ($line =~ /^\s*assert_eq!\(mobs\.calendar\(\)\.wakes\(\), 1,/) {
        push @out, "    assert_eq!(sim.calendar().wakes(), 1,\n";
        next;
    }
    if ($line =~ /^\s*assert_eq!\(mobs\.calendar\(\)\.consulted\(\), TICKS, "one column a tick, whatever the world holds"\);/) {
        push @out, "    assert_eq!(sim.calendar().consulted(), 3 * TICKS, \"three columns a tick: the cells', the fluid's, the mobs'\");\n";
        next;
    }
    if ($line =~ /^\s*assert_eq!\(mobs\.calendar\(\)\.looked\(\), turn_ticks\.len\(\) as u64, "one look per turn, and none to find out"\);/) {
        push @out, "    assert_eq!(sim.calendar().looked(), 4 + turn_ticks.len() as u64, \"four line turns and one look per cow turn\");\n";
        next;
    }
    if ($line =~ /^\s*assert_eq!\(sim\.calendar\(\)\.looked\(\), 4, "the line's four turns, and nothing else"\);/) {
        next;
    }
    if ($line =~ /^\s*assert_eq!\(sim\.calendar\(\)\.consulted\(\), 2 \* TICKS, "two columns a tick, whatever the world holds"\);/) {
        next;
    }
    if ($line =~ /which is the half of an edit that world owns \(the write is the caller's — `MobWorld::edit`\)\./) {
        $line =~ s/which is the half of an edit that world owns \(the write is the caller's — `MobWorld::edit`\)\./through the world's own `player_edit`, which names the cells it woke./;
    }
    push @out, $line;
}
open my $o, '>', $f or die $!;
print $o @out; close $o;
print "rewritten\n";
