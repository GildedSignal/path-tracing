#!/usr/bin/perl
# The denominator: nature's inventory, read from the jar once and then frozen.
#
# One line per mechanism: `kind<TAB>name<TAB>weight`. Six kinds, and each is defined by what the jar
# says, never by what we have ported:
#
#   entity        every entity id `EntityTypes` registers, read from its static initializer (the
#                 name is the field of `EntityTypeIds` that the registering call pushes).
#   block         every concrete block class under `world/level/block` that overrides a behaviour
#                 hook, per HOOKS below. A shape is not behaviour: the shape family is one generator
#                 and is not enumerated.
#   item          every item class that overrides a use, per USE below: a tool is a law input.
#   effect        every `MobEffect` subclass that is not abstract: each changes the body's numbers.
#   blocks_entity every `BlockEntity` subclass that declares `tick`: a machine that acts with no
#                 player.
#   world         the mechanisms that change blocks with no player present. The jar spreads these
#                 over `ServerLevel`, the chunk source and the weather cycle rather than into
#                 classes, so the list is the one `jobs/port-meter/spec.md` names, and it is frozen
#                 with the rest.
#
# The weight is what a bot meets in its first thousand ticks on his server: see WEIGHTS. It is a
# guess with its rule written down, not a measurement, and the map quotes this file rather than
# re-deriving it.
#
# There is no JDK on this machine, so the class files are read here: the constant pool, the
# methods, and the instructions of the static initializer that registers entities. JVMS §4 and
# §6.5. Everything this prints was read from the jar, never recalled.
#
#   perl scripts/port-census.pl                 print the census
#   perl scripts/port-census.pl --jar <path>    read another jar (a bundler jar is unwrapped)
#   perl scripts/port-census.pl --count         one line per kind, for a reader
#   perl scripts/port-census.pl --why <name>    why a name is or is not a row
use strict; use warnings;
use IO::Uncompress::Unzip qw($UnzipError);

# HOOKS — the methods by which a block does something the law must answer. The shape family is
# absent by design: a shape is one generator, behaviour is a mechanism.
my %HOOK = map { $_ => 1 } qw(
    tick randomTick isRandomlyTicking entityInside stepOn fallOn neighborChanged updateShape
    onPlace onRemove useItemOn useWithoutItem triggerEvent getSignal getDirectSignal isSignalSource
    getStateForPlacement playerWillDestroy attack handlePrecipitation isBurning animateTick
);

# USE — the methods by which an item's use writes state.
my %USE = map { $_ => 1 } qw(
    use useOn finishUsingItem onUseTick releaseUsing getUseDuration hurtEnemy mineBlock
    interactLivingEntity postHurtEnemy getUseAnimation
);

# WEIGHTS — the occasions in the first thousand ticks where the mechanism can act on a bot that
# stands at spawn on his server with bare legs, day one. A guess, and its rule: a mechanism that
# acts on a cadence weighs the cadence's count (a section gets three random-tick choices a tick, and
# about one in a hundred lands on a block that answers → 90; rain covers about a seventh of the
# time → 140; a surface spawn cycle puts a pack down about every hundred ticks → 10); a body weighs
# what its pack holds (a herd is 2 to 4, a night's monsters come singly); a block in the world
# weighs 1, because a bot reads one every tick and none is rarer than another without knowing which
# biome it stands in; and an item or an effect weighs 0, because a bot at spawn carries nothing and
# nothing has been applied to it. Those zeros are the meter saying what he asked it to say: a bucket
# is not what the bot meets first.
my %WORLD_WEIGHT = (
    'random-tick'    => 90,
    'scheduled-tick' => 20,
    'spawn-cycle'    => 10,
    'fluid'          => 40,
    'fire'           => 2,
    'weather'        => 140,
    'lightning'      => 1,
);
my @WORLD = qw(random-tick scheduled-tick spawn-cycle fluid fire weather lightning);

# What a body packs to, and which kinds a day-one world holds at all. Read from the game's own
# spawning: a herd is 2 to 4, a night's monsters come singly, and the rest need a structure, an
# item, another dimension or a player's hands.
my %ENTITY_WEIGHT = (
    cow => 4, sheep => 4, pig => 4, chicken => 4, rabbit => 2, bat => 2, squid => 2, horse => 1,
    zombie => 3, skeleton => 3, spider => 3, creeper => 2, slime => 1, enderman => 1,
    item => 8, experience_orb => 8, arrow => 2,
);

sub entity_weight {
    my $name = shift;
    return $ENTITY_WEIGHT{$name} if exists $ENTITY_WEIGHT{$name};
    return 0;                                  # needs a player, a structure, an item or a dimension
}

# ---------------------------------------------------------------------------------------------------
# The jar. The server jar is a bundler: the game's classes live in a nested jar under
# META-INF/versions/<version>/. Read that one when it is there.

my $jar = '';
for my $i (0 .. $#ARGV) { $jar = $ARGV[$i + 1] if $ARGV[$i] eq '--jar' }
my %flag = map { $_ => 1 } grep { /^--/ } @ARGV;

if (!$jar) {
    my $manifest = 'scripts/versions.json';
    open my $fh, '<', $manifest or die "port-census: $manifest: $!\n";
    local $/; my $json = <$fh>; close $fh;
    my ($ver) = $json =~ /"(26\.[0-9]+)"\s*:\s*\{/g;
    # The newest version key is the one the law is built for.
    my @keys = $json =~ /"(2[0-9]\.[0-9]+)"\s*:\s*\{/g;
    @keys = sort { $a <=> $b } @keys;
    $ver = $keys[-1];
    my ($jar_name) = $json =~ /"serverJar"\s*:\s*"([^"]+)"/g;
    die "port-census: scripts/versions.json names no server jar\n" unless $jar_name;
    $jar = "/d/path-tracing-deps/$jar_name";
    $jar = $jar_name unless -f $jar;
}
die "port-census: no jar at '$jar'; pass --jar <path>\n" unless -f $jar;

my ($zip, $inner) = open_game_jar($jar);

sub open_game_jar {
    my $path = shift;
    my $outer = IO::Uncompress::Unzip->new($path) or die "port-census: $path: $UnzipError\n";
    my @names;
    my $s;
    for ($s = 1; $s > 0; $s = $outer->nextStream()) { push @names, $outer->getHeaderInfo()->{Name} }
    my ($nested) = grep { m{^META-INF/versions/[^/]+/server-[^/]+\.jar$} } @names;
    return ($path, undef) unless $nested;
    # Carry the nested jar through a temp file: the outer stream cannot be rewound by the inner one.
    my $tmp = "/tmp/port-census-$<.jar";
    open my $out, '>', $tmp or die "port-census: $tmp: $!\n";
    binmode $out;
    my $u = IO::Uncompress::Unzip->new($path) or die "port-census: $path: $UnzipError\n";
    for ($s = 1; $s > 0; $s = $u->nextStream()) {
        next unless $u->getHeaderInfo()->{Name} eq $nested;
        my $chunk;
        while ($u->read($chunk) > 0) { print $out $chunk }
        last;
    }
    close $out;
    return ($tmp, $nested);
}

# ---------------------------------------------------------------------------------------------------
# The class-file reader: constant pool, class and parent, methods, instructions. JVMS §4, §6.5.

my %LEN1 = map { $_ => 1 } (0x00 .. 0x0f, 0x1a .. 0x35, 0x3b .. 0x83, 0x85 .. 0x98, 0xac .. 0xb1, 0xbe, 0xbf, 0xc2, 0xc3);
my %LEN2 = map { $_ => 2 } (0x10, 0x12, 0x15 .. 0x19, 0x36 .. 0x3a, 0xa9, 0xbc);
my %LEN3 = map { $_ => 3 } (0x11, 0x13, 0x14, 0x84, 0x99 .. 0xa8, 0xb2 .. 0xb8, 0xbb, 0xbd, 0xc0, 0xc1, 0xc6, 0xc7);
my %LEN4 = map { $_ => 4 } (0xc5);
my %LEN5 = map { $_ => 5 } (0xb9, 0xba, 0xc8, 0xc9);

sub parse_class {
    my $b = shift;
    my $pos = 0;
    my $u1 = sub { my $v = ord(substr($b, $pos, 1)); $pos += 1; $v };
    my $u2 = sub { my $v = unpack('n', substr($b, $pos, 2)); $pos += 2; $v };
    my $u4 = sub { my $v = unpack('N', substr($b, $pos, 4)); $pos += 4; $v };
    my $magic = $u4->();
    die "port-census: not a class file\n" unless $magic == 0xCAFEBABE;
    $u2->(); $u2->();
    my $n = $u2->();
    my @cp = (undef);
    for (my $i = 1; $i < $n; $i++) {
        my $tag = $u1->();
        if ($tag == 1) { my $len = $u2->(); push @cp, { tag => 1, v => substr($b, $pos, $len) }; $pos += $len }
        elsif ($tag == 3 || $tag == 4) { $u4->(); push @cp, { tag => $tag } }
        elsif ($tag == 5 || $tag == 6) { $u4->(); $u4->(); push @cp, { tag => $tag }, { tag => 0 }; $i++ }
        elsif ($tag == 7) { push @cp, { tag => 7, idx => $u2->() } }
        elsif ($tag == 8) { push @cp, { tag => 8, idx => $u2->() } }
        elsif ($tag == 9 || $tag == 10 || $tag == 11) { my $c = $u2->(); my $nt = $u2->(); push @cp, { tag => $tag, class => $c, nt => $nt } }
        elsif ($tag == 12) { my $a = $u2->(); my $d = $u2->(); push @cp, { tag => 12, name => $a, desc => $d } }
        elsif ($tag == 15) { my $k = $u1->(); push @cp, { tag => 15, kind => $k, idx => $u2->() } }
        elsif ($tag == 16) { push @cp, { tag => 16, idx => $u2->() } }
        elsif ($tag == 17 || $tag == 18) { my $a = $u2->(); my $d = $u2->(); push @cp, { tag => $tag, a => $a, b => $d } }
        elsif ($tag == 19 || $tag == 20) { push @cp, { tag => $tag, idx => $u2->() } }
        else { die "port-census: constant pool tag $tag at $i\n" }
    }
    my $utf8 = sub { my $i = shift; return '' unless $i && $cp[$i] && $cp[$i]{tag} == 1; $cp[$i]{v} };
    my $cname = sub { my $i = shift; return '' unless $i && $cp[$i] && $cp[$i]{tag} == 7; $utf8->($cp[$i]{idx}) };
    my $access = $u2->(); my $this = $u2->(); my $super = $u2->();
    my $ic = $u2->(); $u2->() for 1 .. $ic;
    my @methods;
    for my $kind (1, 2) {
        my $count = $u2->();
        for (1 .. $count) {
            my $acc = $u2->(); my $name = $u2->(); my $desc = $u2->();
            my $ac = $u2->();
            my %attrs;
            for (1 .. $ac) {
                my $an = $u2->(); my $len = $u4->();
                $attrs{ $utf8->($an) } = [ $pos, $len ];
                $pos += $len;
            }
            push @methods, { access => $acc, name => $utf8->($name), desc => $utf8->($desc), attrs => \%attrs } if $kind == 2;
        }
    }
    return { access => $access, this => $cname->($this), super => $cname->($super), methods => \@methods,
             utf8 => $utf8, cname => $cname, cp => \@cp, bytes => $b };
}

sub code_of {
    my ($c, $m) = @_;
    my $a = $m->{attrs}{Code} or return undef;
    my ($start, $len) = @$a;
    my $max_stack = unpack('n', substr($c->{bytes}, $start, 2));
    my $max_locals = unpack('n', substr($c->{bytes}, $start + 2, 2));
    my $clen = unpack('N', substr($c->{bytes}, $start + 4, 4));
    return substr($c->{bytes}, $start + 8, $clen);
}

sub instructions {
    my $code = shift;
    my @ins; my $i = 0; my $n = length($code);
    while ($i < $n) {
        my $op = ord(substr($code, $i, 1));
        my $len;
        if ($op == 0xaa) { my $pad = (4 - (($i + 1) % 4)) % 4; my $p = $i + 1 + $pad;
            my $lo = unpack('N', substr($code, $p + 4, 4)); my $hi = unpack('N', substr($code, $p + 8, 4));
            $len = 1 + $pad + 12 + 4 * ($hi - $lo + 1) }
        elsif ($op == 0xab) { my $pad = (4 - (($i + 1) % 4)) % 4; my $p = $i + 1 + $pad;
            my $np = unpack('N', substr($code, $p + 4, 4)); $len = 1 + $pad + 8 + 8 * $np }
        elsif ($op == 0xc4) { my $nxt = ord(substr($code, $i + 1, 1)); $len = ($nxt == 0x84) ? 6 : 4 }
        elsif (exists $LEN1{$op}) { $len = 1 }
        elsif (exists $LEN2{$op}) { $len = 2 }
        elsif (exists $LEN3{$op}) { $len = 3 }
        elsif (exists $LEN4{$op}) { $len = 4 }
        elsif (exists $LEN5{$op}) { $len = 5 }
        else { die sprintf("port-census: unknown opcode 0x%02x at %d\n", $op, $i) }
        push @ins, [ $i, $op, substr($code, $i, $len) ];
        $i += $len;
    }
    return \@ins;
}

# ---------------------------------------------------------------------------------------------------
# Walk the jar once, keeping the classes the six kinds need.

my (%class_bytes, %entity_fields, %entity_registered);
my @entity_id_field_order;

my $u = IO::Uncompress::Unzip->new($zip) or die "port-census: $zip: $UnzipError\n";
my $s;
for ($s = 1; $s > 0; $s = $u->nextStream()) {
    my $name = $u->getHeaderInfo()->{Name};
    next unless $name =~ /\.class$/;
    next unless $name =~ m{^net/minecraft/(world/entity/EntityType(Ids|s)?\.class$|world/level/block/|world/item/|world/effect/|world/level/block/entity/)};
    my $data = ''; my $chunk;
    while ($u->read($chunk) > 0) { $data .= $chunk }
    $class_bytes{$name} = $data;
}

die "port-census: the jar holds no EntityTypes class\n" unless $class_bytes{'net/minecraft/world/entity/EntityTypes.class'};

# Entity ids: EntityTypeIds' static initializer binds a field to each id string.
my $ids = parse_class($class_bytes{'net/minecraft/world/entity/EntityTypeIds.class'});
for my $m (@{ $ids->{methods} }) {
    next unless $m->{name} eq '<clinit>';
    my $code = code_of($ids, $m) or next;
    my @ins = @{ instructions($code) };
    my $last_string;
    for my $i (@ins) {
        my ($off, $op, $bytes) = @$i;
        if ($op == 0x12) { my $idx = ord(substr($bytes, 1, 1)); my $e = $ids->{cp}[$idx]; $last_string = $ids->{utf8}->($e->{idx}) if $e && $e->{tag} == 8 }
        elsif ($op == 0x13) { my $idx = unpack('n', substr($bytes, 1, 2)); my $e = $ids->{cp}[$idx]; $last_string = $ids->{utf8}->($e->{idx}) if $e && $e->{tag} == 8 }
        elsif ($op == 0xb3) {
            my $idx = unpack('n', substr($bytes, 1, 2)); my $e = $ids->{cp}[$idx];
            my $nt = $ids->{cp}[$e->{nt}]; my $field = $ids->{utf8}->($nt->{name});
            $entity_fields{$field} = $last_string if defined $last_string;
            $last_string = undef;
        }
    }
}

# Entity registrations: EntityTypes' static initializer pushes an EntityTypeIds field, then calls
# register. The order of the calls is the registry's own order.
my $types = parse_class($class_bytes{'net/minecraft/world/entity/EntityTypes.class'});
for my $m (@{ $types->{methods} }) {
    next unless $m->{name} eq '<clinit>';
    my $code = code_of($types, $m) or next;
    my @ins = @{ instructions($code) };
    my $last_field;
    for my $i (@ins) {
        my ($off, $op, $bytes) = @$i;
        if ($op == 0xb2) {                                     # getstatic
            my $idx = unpack('n', substr($bytes, 1, 2)); my $e = $types->{cp}[$idx];
            my $cls = $types->{cname}->($e->{class});
            next unless $cls eq 'net/minecraft/world/entity/EntityTypeIds';
            my $nt = $types->{cp}[$e->{nt}];
            $last_field = $types->{utf8}->($nt->{name});
        } elsif ($op == 0xb8) {                                # invokestatic
            my $idx = unpack('n', substr($bytes, 1, 2)); my $e = $types->{cp}[$idx];
            my $cls = $types->{cname}->($e->{class});
            my $nt = $types->{cp}[$e->{nt}]; my $name = $types->{utf8}->($nt->{name});
            next unless $cls eq 'net/minecraft/world/entity/EntityTypes' && $name eq 'register';
            if ($last_field && defined $entity_fields{$last_field}) {
                my $id = $entity_fields{$last_field};
                $entity_registered{$id} = 1;
                push @entity_id_field_order, $id unless grep { $_ eq $id } @entity_id_field_order;
            }
            $last_field = undef;
        }
    }
}

die "port-census: EntityTypes registers nothing this reader can see\n" unless @entity_id_field_order;

# ---------------------------------------------------------------------------------------------------
# The six kinds.

my @rows;                                                   # [ kind, name, weight ]

for my $id (@entity_id_field_order) { push @rows, [ 'entity', $id, entity_weight($id) ] }

sub short { my $n = shift; $n =~ s{.*::}{}; $n =~ s{.*/}{}; $n }

sub declares_hook {
    my ($c, $hooks) = @_;
    for my $m (@{ $c->{methods} }) { return $m->{name} if $hooks->{ $m->{name} } && $m->{name} ne '<init>' && $m->{name} ne '<clinit>' }
    return undef;
}

my $is_abstract = sub { my $a = shift; ($a & 0x0400) ? 1 : 0 };

# Blocks: concrete classes under world/level/block that override a hook.
for my $name (sort keys %class_bytes) {
    next if $name =~ m{^net/minecraft/world/level/block/(?:entity|state)/};   # their own kind, or a shape
    next unless $name =~ m{^net/minecraft/(?:world/level/block/(?:[^/]+/)?)([^/]+)\.class$};
    my $short = $1;
    next if $short =~ /\$/;                                  # an inner class is a helper, not a mechanism
    my $c = eval { parse_class($class_bytes{$name}) } or next;
    next if $is_abstract->($c->{access});
    next unless $c->{super} =~ m{Block|BlockBehaviour};       # a block class, by its parent
    my $hook = declares_hook($c, \%HOOK) or next;
    push @rows, [ 'block', $short, 1 ];
}

# Items: classes under world/item that override a use.
for my $name (sort keys %class_bytes) {
    next unless $name =~ m{^net/minecraft/world/item/([^/]+)\.class$};
    my $short = $1;
    next if $short =~ /\$/;
    my $c = eval { parse_class($class_bytes{$name}) } or next;
    next if $is_abstract->($c->{access});
    next unless $c->{super} =~ m{(Item|Item\$)|item/};
    next unless declares_hook($c, \%USE);
    push @rows, [ 'item', $short, 0 ];
}

# Effects: `MobEffects` registers each one with its id as a string constant, so the ids are read
# from that initializer. In 26.2 an effect is a `MobEffect` built inline and not a subclass, so
# enumerating subclasses finds almost none: the registry is the inventory, and this is why the
# census reads the registry rather than the class tree.
my $effects = parse_class($class_bytes{'net/minecraft/world/effect/MobEffects.class'});
for my $m (@{ $effects->{methods} }) {
    next unless $m->{name} eq '<clinit>';
    my $code = code_of($effects, $m) or next;
    my $last_string;
    for my $i (@{ instructions($code) }) {
        my ($off, $op, $bytes) = @$i;
        if ($op == 0x12) { my $idx = ord(substr($bytes, 1, 1)); my $e = $effects->{cp}[$idx]; $last_string = $effects->{utf8}->($e->{idx}) if $e && $e->{tag} == 8 && !defined $last_string }
        elsif ($op == 0x13) { my $idx = unpack('n', substr($bytes, 1, 2)); my $e = $effects->{cp}[$idx]; $last_string = $effects->{utf8}->($e->{idx}) if $e && $e->{tag} == 8 && !defined $last_string }
        elsif ($op == 0xb8) {
            my $idx = unpack('n', substr($bytes, 1, 2)); my $e = $effects->{cp}[$idx];
            my $nt = $effects->{cp}[$e->{nt}]; my $name = $effects->{utf8}->($nt->{name});
            next unless $name eq 'register';
            push @rows, [ 'effect', $last_string, 0 ] if defined $last_string;
            $last_string = undef;
        }
    }
}

# Block entities: a machine that acts with no player. Two jar facts put one in the inventory: its
# class declares a method that ticks, or a block class hands out a ticker (`getTicker`) and names
# it in its constant pool. The second half is the one that finds the dispenser, the hopper and the
# comparator, whose tick lives in a `BlockEntityTicker` and not in the class.
my %ticks;
my %parent_of;
for my $name (sort keys %class_bytes) {
    next unless $name =~ m{^net/minecraft/world/level/block/entity/([^/]+)\.class$};
    my $short = $1;
    next if $short =~ /\$/;
    my $c = eval { parse_class($class_bytes{$name}) } or next;
    next unless $c->{super} =~ m{BlockEntity};
    $parent_of{$short} = $c->{super} =~ s{.*/}{}r;
    # A client-only tick (a chest's lid, an enchantment table's book) is not a machine that acts.
    $ticks{$short} = 1 if grep { $_->{name} =~ /tick/i && $_->{name} !~ /client|animate|lid/i } @{ $c->{methods} };
}
# Inheritance: the furnace's tick is the abstract furnace's, so every concrete furnace ticks.
my $changed = 1;
while ($changed) {
    $changed = 0;
    for my $short (keys %parent_of) {
        next if $ticks{$short};
        next unless $ticks{ $parent_of{$short} };
        $ticks{$short} = 1; $changed = 1;
    }
}
for my $short (keys %ticks) {
    my $name = "net/minecraft/world/level/block/entity/$short.class";
    my $c = $class_bytes{$name} ? eval { parse_class($class_bytes{$name}) } : undef;
    delete $ticks{$short} unless $c && !$is_abstract->($c->{access});
}
for my $name (sort keys %class_bytes) {
    next unless $name =~ m{^net/minecraft/(?:world/level/block/(?:[^/]+/)?)([^/]+)\.class$};
    my $c = eval { parse_class($class_bytes{$name}) } or next;
    next unless grep { $_->{name} eq 'getTicker' } @{ $c->{methods} };
    for my $e (@{ $c->{cp} }) {
        next unless defined $e && $e->{tag} == 7;
        my $cls = $c->{cname}->($e->{idx});
        next unless $cls =~ m{^net/minecraft/world/level/block/entity/([^/]+)$};
        my $short = $1;
        next if $short =~ /\$/;
        $ticks{$short} = 1 if $class_bytes{"net/minecraft/world/level/block/entity/$short.class"};
    }
}
push @rows, [ 'blocks_entity', $_, 1 ] for sort keys %ticks;

push @rows, [ 'world', $_, $WORLD_WEIGHT{$_} ] for @WORLD;

# ---------------------------------------------------------------------------------------------------

if ($flag{'--count'}) {
    my %n;
    $n{ $_->[0] }++ for @rows;
    my $total = @rows;
    for my $kind (qw(entity block item effect blocks_entity world)) {
        printf "%-14s %4d\n", $kind, $n{$kind} || 0;
    }
    print "total          $total\n";
    exit 0;
}

if ($flag{'--why'}) {
    my $want = $ARGV[-1];
    for my $r (@rows) { print join("\t", @$r), "\n" if $r->[1] eq $want || $r->[1] =~ /\Q$want\E/ }
    exit 0;
}

my @sorted = sort { $a->[0] cmp $b->[0] || $a->[1] cmp $b->[1] } @rows;
my $from = defined $inner ? "$jar!$inner" : $jar;
print "# port.census — nature's inventory, read once from $from and frozen.
# One line per mechanism: kind<TAB>name<TAB>weight. The census may only change with the jar's
# version: scripts/port.sh --check fails when its hash disagrees with scripts/versions.json.
# Regenerate with scripts/port-census.pl; the kind set and the weights are frozen with it.
";
print join("\t", @$_), "\n" for @sorted;
