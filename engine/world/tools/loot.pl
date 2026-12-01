#!/usr/bin/perl
# The loot table, as the jar writes it: one row per block, the stacks `Block.dropResources` pays.
#
# usage: perl engine/world/tools/loot.pl <unpacked jar>/data/minecraft/loot_table/blocks > engine/world/data/loot.tsv
#
# Why a generator: a block's drop is a loot table, and the tables are the jar's own data
# (`data/minecraft/loot_table/blocks/*.json`), 1113 of them. The law asks one question of a table —
# how many stacks it makes when the world destroys the block, no tool and no explosion — and the
# answer is a row here:
#
#   <block>\t<stacks>\t<items>
#
#   stacks  the `Block.popResource` calls the table makes, in order: each draws three jitter doubles
#           from the level's random and spawns the stack when it is not empty (an empty one still
#           draws), so this count is what the level's random sees.
#   items   the item names the table can make, `|`-joined. Which one it is, is drawn by the table's
#           own stream (`random_sequence`, `RandomSequences`), never by the level's, so the row keeps
#           the candidates and the judge counts `Item.id` as unjudged until a lane ports the sequence.
#
# A table whose number of stacks depends on its own draws — a `random_chance` that decides between a
# stack and nothing, a `set_count` with a `uniform` — is not a row: it is a `# ?` line naming the block
# and why, so the surface is counted and never passed over.
#
# What a destroy means, from the jar (26.2): `Block.dropResources` builds `LootParams` with TOOL =
# `ItemStack.EMPTY`, no explosion and no block entity, so `survives_explosion` passes and `match_tool`
# fails (`ItemStack.EMPTY` matches no predicate, silk touch included); `entity_properties` has no
# entity and fails. `location_check` and `block_state_property` read the world and are not modelled
# here. Each pool rolls once (`rolls` is the constant 1), an entry's conditions are tested in order
# and short-circuit, a pool and an `alternatives` take the first passing arm, a `group` takes them
# all. The functions are `set_count` (a constant count is a stack; a drawn count is refused),
# `explosion_decay` and `apply_bonus` (no explosion, no enchantment: no count), and `copy_components`,
# `copy_state` and `limit_count` (identity and clamping: no count).
use strict;
use warnings;
use JSON::PP;

my $dir = shift // die "usage: loot.pl <loot_table/blocks dir>\n";
opendir(my $dh, $dir) or die "loot.pl: $dir: $!\n";
my @files = sort grep { /\.json$/ } readdir($dh);
closedir $dh;

my $draws = 0;                    # draws read so far in the table being read
my @rows;
my @refused;
for my $file (@files) {
    (my $block = $file) =~ s/\.json$//;
    $block = "minecraft:$block";
    open(my $fh, '<', "$dir/$file") or die "loot.pl: $file: $!\n";
    local $/;
    my $json = eval { JSON::PP->new->decode(<$fh>) };
    close $fh;
    if (!$json) { push @refused, "$block\tnot json"; next; }
    $draws = 0;
    my ($table, $why) = read_table($json);
    if (!$table) { push @refused, "$block\t$why"; next; }
    my ($stacks, $items, $moves) = begin($table);
    if ($moves) { push @refused, "$block\t$moves"; next; }
    push @rows, join("\t", $block, $stacks, $items);
}

print "# the jar's block loot tables as a world destroy pays them: <block> <stacks> <items>\n";
print "# " . scalar(@rows) . " rows, " . scalar(@refused) . " named unmodelled\n";
print "# ? $_\n" for @refused;
print "$_\n" for @rows;

# ---------------------------------------------------------------- the table as a small tree

# A table is its pools, each rolled once; a pool's entries are arms, the first passing one taken.
sub read_table {
    my ($json) = @_;
    my $pools = $json->{pools};
    return (undef, 'no pools') if ref($pools) ne 'ARRAY';
    my @rolls;
    for my $pool (@$pools) {
        my $rolls = $pool->{rolls};
        if (defined $rolls) {
            return (undef, 'rolls is not the constant one') if ref $rolls || $rolls != 1;
        }
        my ($gate, $why) = read_gate($pool->{conditions});
        return (undef, "pool condition: $why") if $why;
        my $entries = $pool->{entries};
        return (undef, 'no entries') if ref($entries) ne 'ARRAY';
        my ($arms, $why2) = read_arms($entries);
        return (undef, $why2) if $why2;
        push @rolls, { k => 'first', gate => $gate, arms => $arms };
    }
    return ({ k => 'all', gate => { k => 'pass' }, arms => \@rolls }, undef);
}

sub read_gate {
    my ($list) = @_;
    return ({ k => 'pass' }, undef) if !defined $list;
    return (undef, 'conditions is not a list') if ref($list) ne 'ARRAY';
    my @terms;
    for my $condition (@$list) {
        my ($gate, $why) = read_condition($condition);
        return (undef, $why) if $why;
        push @terms, $gate;
    }
    return ({ k => 'pass' }, undef) if !@terms;
    return ($terms[0], undef) if @terms == 1;
    return ({ k => 'and', terms => \@terms }, undef);
}

sub read_condition {
    my ($c) = @_;
    my $name = $c->{condition} // '';
    $name =~ s/^minecraft://;
    return ({ k => 'pass' }, undef) if $name eq 'survives_explosion';
    return ({ k => 'fail' }, undef) if $name eq 'match_tool' || $name eq 'entity_properties';
    if ($name eq 'random_chance' || $name eq 'table_bonus') {
        my $chance = $name eq 'random_chance' ? $c->{chance} : ($c->{chances} // [])->[0];
        return (undef, "$name without a chance") if !defined $chance;
        return ({ k => 'draw', idx => $draws++, chance => $chance }, undef);
    }
    if ($name eq 'any_of') {
        my @terms;
        for my $child (@{ $c->{terms} // [] }) {
            my ($gate, $why) = read_condition($child);
            return (undef, $why) if $why;
            push @terms, $gate;
        }
        return (undef, 'empty any_of') if !@terms;
        return ({ k => 'or', terms => \@terms }, undef);
    }
    if ($name eq 'inverted') {
        my ($gate, $why) = read_condition($c->{term} // {});
        return (undef, $why) if $why;
        return ({ k => 'not', term => $gate }, undef);
    }
    return (undef, "condition $name");
}

sub read_arms {
    my ($entries) = @_;
    my @arms;
    for my $entry (@$entries) {
        my ($arm, $why) = read_entry($entry);
        return (undef, $why) if $why;
        push @arms, $arm;
    }
    return ([], undef) if !@arms;
    return (\@arms, undef);
}

sub read_entry {
    my ($e) = @_;
    my $type = $e->{type} // '';
    $type =~ s/^minecraft://;
    my ($gate, $why) = read_gate($e->{conditions});
    return (undef, $why) if $why;
    if ($type eq 'item') {
        my $name = $e->{name};
        return (undef, 'item without a name') if !defined $name;
        my ($count, $why2) = read_functions($e->{functions});
        return (undef, $why2) if $why2;
        return (undef, 'an empty count') if $count == 0;
        return ({ k => 'stack', gate => $gate, item => $name }, undef);
    }
    if ($type eq 'alternatives' || $type eq 'group' || $type eq 'sequence') {
        my ($arms, $why2) = read_arms($e->{children} // []);
        return (undef, $why2) if $why2;
        return (undef, "$type without children") if !@$arms;
        my $kind = $type eq 'alternatives' ? 'first' : 'all';
        return ({ k => $kind, gate => $gate, arms => $arms }, undef);
    }
    return (undef, "entry $type");
}

# `set_count` with a constant is that count: a stack of it; a drawn count is refused because it
# decides whether the stack is empty.
sub read_functions {
    my ($functions) = @_;
    my $count = 1;
    return ($count, undef) if !defined $functions;
    return (undef, 'functions is not a list') if ref($functions) ne 'ARRAY';
    for my $f (@$functions) {
        my $name = $f->{function} // '';
        $name =~ s/^minecraft://;
        if ($name eq 'set_count') {
            my $spec = $f->{count};
            return (undef, 'set_count draws') if ref $spec;
            return (undef, 'set_count without a number') if !defined $spec;
            $count = $spec;
            next;
        }
        next if $name eq 'explosion_decay' || $name eq 'apply_bonus' || $name eq 'copy_components'
            || $name eq 'copy_state' || $name eq 'limit_count' || $name eq 'set_name'
            || $name eq 'set_damage' || $name eq 'enchant_randomly' || $name eq 'set_stew_effect';
        return (undef, "function $name");
    }
    return ($count, undef);
}

# ---------------------------------------------------------------- what the table pays

# Every draw is a free boolean: the row is a row only when no assignment changes the stack count.
sub begin {
    my ($table) = @_;
    my %items;
    my $stacks;
    for my $assignment (0 .. (1 << $draws) - 1) {
        my $made = chosen($table, $assignment);
        $stacks //= scalar @$made;
        return (undef, undef, 'its draws decide whether a stack pops') if $stacks != @$made;
        $items{ $_->{item} } = 1 for @$made;
    }
    my @names = sort keys %items;
    return ($stacks, @names ? join('|', @names) : '-', undef);
}

# The stacks a node makes, or undef when its own gate fails: `first` takes the first arm that passes
# (even one that makes nothing), `all` takes every arm that passes.
sub chosen {
    my ($node, $assignment) = @_;
    return undef if !passes($node->{gate}, $assignment);
    return [ { item => $node->{item} } ] if $node->{k} eq 'stack';
    if ($node->{k} eq 'first') {
        for my $arm (@{ $node->{arms} }) {
            my $made = chosen($arm, $assignment);
            return $made if defined $made;
        }
        return [];
    }
    my @made;
    for my $arm (@{ $node->{arms} }) {
        my $one = chosen($arm, $assignment);
        push @made, @$one if defined $one;
    }
    return \@made;
}

sub passes {
    my ($gate, $assignment) = @_;
    my $kind = $gate->{k};
    return 1 if $kind eq 'pass';
    return 0 if $kind eq 'fail';
    return ($assignment >> $gate->{idx}) & 1 if $kind eq 'draw';
    if ($kind eq 'and') { for (@{ $gate->{terms} }) { return 0 if !passes($_, $assignment) } return 1 }
    if ($kind eq 'or') { for (@{ $gate->{terms} }) { return 1 if passes($_, $assignment) } return 0 }
    if ($kind eq 'not') { return passes($gate->{term}, $assignment) ? 0 : 1 }
    return 0;
}
