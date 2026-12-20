// Development-time extraction only. Cargo and the reader need no JVM or game jar.
import java.nio.file.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import com.google.gson.JsonParser;
import net.minecraft.tags.TagKey;
import net.minecraft.resources.Identifier;
import java.util.*;
import java.util.stream.Collectors;
import java.util.stream.DoubleStream;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.core.*;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.tags.BlockTags;
import net.minecraft.tags.EntityTypeTags;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.entity.*;
import net.minecraft.world.entity.ai.attributes.AttributeSupplier;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.attributes.DefaultAttributes;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.*;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.*;
import net.minecraft.world.level.block.state.properties.*;
import net.minecraft.world.level.material.*;
import net.minecraft.world.phys.shapes.*;

public final class ModelTable {
    /** A state the law does not model, and why. */
    static final class Refused extends RuntimeException {
        Refused(String reason) { super(reason, null, false, false); }
    }
    // The player-movement hooks the tick calls on a block (Entity.move: stepOn; Entity.checkFallDamage:
    // fallOn; Entity.checkInsideBlocks: entityInside), keyed by the class that implements each, with
    // what the law makes of it. Friction, speed, jump and bounce are getters read below; climbing is
    // the CLIMBABLE tag. "world:<family>": the implementation only changes the world, never the player,
    // this tick (26.2 bytecode), and `<family>` is the row `hooks.tsv` carries — the class whose body
    // runs, so a rule reads a row instead of a name. An implementation missing here refuses every
    // state of its blocks.
    static final Map<String,Map<Class<?>,String>> HOOKS = Map.of(
        "entityInside", Map.ofEntries(
            Map.entry(BlockBehaviour.class, "none"),
            Map.entry(WebBlock.class, "cobweb"),
            Map.entry(PowderSnowBlock.class, "powderSnow"),
            Map.entry(HoneyBlock.class, "honey"),
            Map.entry(BubbleColumnBlock.class, "bubbleColumn"),
            Map.entry(CactusBlock.class, "cactus"),
            Map.entry(CampfireBlock.class, "campfire"),
            Map.entry(BaseFireBlock.class, "fire"),
            Map.entry(SweetBerryBushBlock.class, "berryBush"),
            Map.entry(LayeredCauldronBlock.class, "extinguish"),
            Map.entry(LavaCauldronBlock.class, "lava"),
            Map.entry(EndPortalBlock.class, "endPortal"),
            Map.entry(EndGatewayBlock.class, "endPortal"),
            Map.entry(NetherPortalBlock.class, "netherPortal"),
            Map.entry(WitherRoseBlock.class, "witherRose"),
            Map.entry(BigDripleafBlock.class, "world:big_dripleaf"),
            Map.entry(BasePressurePlateBlock.class, "world:pressure_plate"),
            Map.entry(TripWireBlock.class, "world:tripwire"),
            Map.entry(ButtonBlock.class, "world:button"),
            Map.entry(DetectorRailBlock.class, "world:detector_rail"),
            Map.entry(CropBlock.class, "world:crop"),
            Map.entry(PitcherCropBlock.class, "world:pitcher_crop"),
            Map.entry(EyeblossomBlock.class, "world:eyeblossom"),
            Map.entry(LilyPadBlock.class, "world:lily_pad"),
            Map.entry(FrogspawnBlock.class, "world:frogspawn"),
            Map.entry(HopperBlock.class, "world:hopper")),
        "stepOn", Map.of(
            Block.class, "none",
            SlimeBlock.class, "none",
            MagmaBlock.class, "hotFloor",
            SculkSensorBlock.class, "world:sculk_sensor",
            SculkShriekerBlock.class, "world:sculk_shrieker",
            RedStoneOreBlock.class, "world:redstone_ore",
            TurtleEggBlock.class, "world:turtle_egg"),
        "fallOn", Map.of(
            Block.class, "none",
            HayBlock.class, "none",
            HoneyBlock.class, "none",
            BedBlock.class, "none",
            SlimeBlock.class, "none",
            PowderSnowBlock.class, "none",
            FarmlandBlock.class, "world:farmland",
            TurtleEggBlock.class, "world:turtle_egg",
            PointedDripstoneBlock.class, "dripstone"));
    static final Map<String,Class<?>> HOOK_BASE = Map.of("entityInside",BlockBehaviour.class, "stepOn",Block.class, "fallOn",Block.class);
    static final BlockGetter LOCAL = new BlockGetter() {
        public BlockState getBlockState(BlockPos p) { throw new Refused("non-local shape"); }
        public FluidState getFluidState(BlockPos p) { throw new Refused("non-local shape"); }
        // A shape read off the block entity is the one the block makes at rest (a closed shulker box's
        // lid, `newBlockEntity`): the model is that state's. A block that makes none (a moving piston,
        // whose entity a stroke makes) has no shape of its own here.
        public BlockEntity getBlockEntity(BlockPos p) {
            if (PROBING != null && PROBING.getBlock() instanceof EntityBlock e) { var be=e.newBlockEntity(p,PROBING); if (be!=null) return be; }
            throw new Refused("non-local shape");
        }
        public int getHeight() { return 384; }
        public int getMinY() { return -64; }
    };
    static final class Context extends EntityCollisionContext {
        Context(boolean descending, double feet) { super(descending, false, feet, ItemStack.EMPTY, false, null); }
    }
    // Empty, above, below, descending above, and feet at the cell's bottom plane.
    static final CollisionContext[] CONTEXTS = {CollisionContext.empty(), new Context(false,1), new Context(false,-2), new Context(true,1), new Context(false,0)};
    // Bootstrap does not bind datapack tags. Resolve the vanilla jar resources
    // explicitly instead of treating its initially empty tag sets as answers.
    static final Map<String,Set<String>> TAGS = new HashMap<>();
    static final Set<String> RESOLVING = new HashSet<>();
    static Set<String> loadTag(String name) { return loadTag("block",name); }
    // `registry` is the tag directory: `block`, or `entity_type` for the mob table.
    static Set<String> loadTag(String registry, String name) {
        String key=registry+"/"+name;
        if(TAGS.containsKey(key)) return TAGS.get(key);
        if(!RESOLVING.add(key)) throw new AssertionError("cyclic tag "+key);
        var id=Identifier.parse(name);
        var values=new TreeSet<String>();
        try(var input=ModelTable.class.getResourceAsStream("/data/"+id.getNamespace()+"/tags/"+registry+"/"+id.getPath()+".json")) {
            if(input==null) throw new AssertionError("missing tag "+name);
            var json=JsonParser.parseReader(new InputStreamReader(input,StandardCharsets.UTF_8)).getAsJsonObject();
            for(var entry:json.getAsJsonArray("values")) {
                String value=entry.isJsonPrimitive()?entry.getAsString():entry.getAsJsonObject().get("id").getAsString();
                if(value.startsWith("#")) values.addAll(loadTag(registry,value.substring(1)));
                else values.add(Identifier.parse(value).toString());
            }
        } catch(IOException e) { throw new UncheckedIOException(e); }
        RESOLVING.remove(key); TAGS.put(key,values); return values;
    }
    static boolean tag(BlockState state, TagKey<Block> key) {
        return loadTag(key.location().toString()).contains(BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString());
    }
    static Class<?> owner(Block b, String method, Class<?> base) {
        for (Class<?> c=b.getClass(); c != base; c=c.getSuperclass()) {
            for (var m:c.getDeclaredMethods()) if (m.getName().equals(method)) return c;
        }
        return base;
    }
    static String hook(Block b, String name) {
        Class<?> c=owner(b,name,HOOK_BASE.get(name));
        String effect=HOOKS.get(name).get(c);
        if (effect==null) throw new Refused("hook "+name+" "+c.getSimpleName());
        return effect;
    }
    static String shape(VoxelShape s) {
        return s.toAabbs().stream().map(b -> b.minX+","+b.minY+","+b.minZ+","+b.maxX+","+b.maxY+","+b.maxZ).collect(Collectors.joining(";"));
    }
    static String fp(float f) { return Integer.toHexString(Float.floatToRawIntBits(f)); }
    @SuppressWarnings({"rawtypes", "unchecked"})
    static String property(BlockState s, Property p) { return p.getName(s.getValue(p)); }
    @SuppressWarnings({"rawtypes", "unchecked"})
    static BlockState with(BlockState s, Property p, Comparable v) { return s.setValue(p,v); }
    static String state(BlockState s) {
        String name=BuiltInRegistries.BLOCK.getKey(s.getBlock()).toString();
        var props=s.getProperties().stream().sorted(Comparator.comparing(Property::getName))
            .map(p -> p.getName()+"="+property(s,p)).collect(Collectors.joining(","));
        return name+(props.isEmpty()?"":"["+props+"]");
    }
    static String resolveEntityInside(BlockState s, Block b, String base) {
        return switch (base) {
            case "bubbleColumn" -> s.getValue(BubbleColumnBlock.DRAG_DOWN) ? "bubbleColumnDown" : "bubbleColumnUp";
            case "campfire" -> !s.getValue(CampfireBlock.LIT) ? "none" : (b == Blocks.SOUL_CAMPFIRE ? "soulCampfire" : "campfire");
            case "fire" -> {
                if (b instanceof SoulFireBlock) yield "soulFire";
                if (b instanceof FireBlock) yield "fire";
                throw new Refused("hook entityInside " + b.getClass().getSimpleName());
            }
            case "berryBush" -> s.getValue(SweetBerryBushBlock.AGE) > 0 ? "berryBushHurt" : "berryBush";
            default -> base;
        };
    }
    // The state `model` is reading, for LOCAL's block entity at rest; null outside it.
    static BlockState PROBING;
    static String model(BlockState s) {
        PROBING=s;
        try { return modelOf(s); } finally { PROBING=null; }
    }
    static String modelOf(BlockState s) {
        Block b=s.getBlock();
        String inside=resolveEntityInside(s, b, hook(b,"entityInside")), step=hook(b,"stepOn"), fall=hook(b,"fallOn");
        // A "world:<family>" answer names the class whose body changes the world and not the player:
        // the family is the row `hooks.tsv` carries, and only the fact that it is a world hook is a bit.
        boolean world=inside.startsWith("world:")||step.startsWith("world:")||fall.startsWith("world:");
        var fluid=s.getFluidState();
        boolean isLava = fluid.getType().isSame(Fluids.LAVA);
        boolean isWater = fluid.getType().isSame(Fluids.WATER);
        if (!fluid.isEmpty() && !isWater && !isLava) throw new Refused("fluid other than water or lava");
        var collision=Arrays.stream(CONTEXTS).map(c -> s.getCollisionShape(LOCAL,BlockPos.ZERO,c)).toList();
        String offset="none";
        if (s.hasOffsetFunction() && collision.stream().anyMatch(c -> !c.isEmpty())) {
            if (b instanceof BambooStalkBlock) {
                offset = "bamboo";
            } else if (b instanceof SpeleothemBlock) {
                offset = "speleothem:" + s.getValue(SpeleothemBlock.THICKNESS).getSerializedName()
                    + ":" + s.getValue(SpeleothemBlock.TIP_DIRECTION).getSerializedName();
            } else {
                throw new Refused("offset collision");
            }
        }
        // Entity.getOnPos tests the FENCES and WALLS tags and FenceGateBlock. The suffocating answer
        // goes through JarRules: 26.3's default predicate reads a runtime tag the unbound extractor
        // cannot see, so each version answers it the way its jar means it.
        boolean[] flags={s.isAir(),JarRules.suffocating(s,LOCAL,BlockPos.ZERO),b instanceof LiquidBlock && isWater,
            tag(s,BlockTags.CLIMBABLE),b instanceof ScaffoldingBlock,b instanceof SlimeBlock,JarRules.halvesFallDistance(b),
            tag(s,BlockTags.FENCES),tag(s,BlockTags.WALLS)||b instanceof FenceGateBlock,tag(s,BlockTags.SUPPRESSES_BOUNCE),
            tag(s,BlockTags.FALL_DAMAGE_RESETTING),b instanceof EndPortalBlock || b instanceof EndGatewayBlock,world};
        int bits=0; for(int i=0;i<flags.length;i++) if(flags[i]) bits|=1<<i;
        int faces=0; int i=0;
        for(var d:new Direction[]{Direction.NORTH,Direction.EAST,Direction.SOUTH,Direction.WEST}) {
            if (!(b instanceof IceBlock) && s.isFaceSturdy(LOCAL,BlockPos.ZERO,d)) faces|=1<<i; i++;
        }
        int ladder=b instanceof LadderBlock?s.getValue(LadderBlock.FACING).get3DDataValue():-1;
        int trap=b instanceof TrapDoorBlock && s.getValue(TrapDoorBlock.OPEN)?s.getValue(TrapDoorBlock.FACING).get3DDataValue():-1;
        float fallMult = (b instanceof HayBlock || b instanceof HoneyBlock) ? 0.2f
            : (fall.equals("dripstone") && s.getValue(PointedDripstoneBlock.TIP_DIRECTION) == Direction.UP
                && s.getValue(PointedDripstoneBlock.THICKNESS) == SpeleothemThickness.TIP ? 2.0f : 1f);
        String fluidKind = fluid.isEmpty() ? "0" : (isLava ? "2" : "1");
        return String.join("\t",fp(b.getFriction()),fp(b.getSpeedFactor()),fp(b.getJumpFactor()),fp(b.getBounceRestitution()),
            fp(fallMult),Integer.toString(bits),Integer.toString(ladder),Integer.toString(trap),
            fluidKind,fluid.isEmpty()?"0":Integer.toString(fluid.getAmount()),
            fluid.isEmpty()?"false":fluid.getValue(FlowingFluid.FALLING).toString(),Boolean.toString(JarRules.blocksFluidFlow(s)),Integer.toString(faces),
            inside.startsWith("world:")?"none":inside, step.equals("hotFloor")?"hotFloor":"none",
            shape(collision.get(0)),
            // PowderSnowBlock returns Shapes.block when the unbooted collision shape is empty (26.2 bytecode).
            shape(b instanceof PowderSnowBlock?Shapes.block():s.getEntityInsideCollisionShape(LOCAL,BlockPos.ZERO,null)),
            shape(collision.get(1)),shape(collision.get(2)),shape(collision.get(3)),shape(collision.get(4)),offset);
    }
    // The jar's collision boxes for named states, in each law context, as exact double bits.
    static void shapes(Path out, String[] states) throws Exception {
        var lines=new ArrayList<String>();
        for (String raw:states) {
            BlockState s=BlockStateParser.parseForBlock(BuiltInRegistries.BLOCK,raw,false).blockState();
            for (int c=0;c<CONTEXTS.length;c++) {
                lines.add(raw+"\t"+c+"\t"+s.getCollisionShape(LOCAL,BlockPos.ZERO,CONTEXTS[c]).toAabbs().stream()
                    .map(b -> DoubleStream.of(b.minX,b.minY,b.minZ,b.maxX,b.maxY,b.maxZ).mapToObj(v -> Long.toHexString(Double.doubleToRawLongBits(v)))
                    .collect(Collectors.joining(","))).collect(Collectors.joining(";")));
            }
        }
        Files.write(out,lines);
    }
    // states.tsv: every block in registry order (its row is its id), its default state's index, then
    // each property with its values, in the StateDefinition's order. A state's id is the block's first
    // id plus the mixed-radix index of its values, the first property the most significant.
    static void states(Path out) throws Exception {
        var lines=new ArrayList<String>(); int base=0;
        for(Block b:BuiltInRegistries.BLOCK) {
            if (BuiltInRegistries.BLOCK.getId(b)!=lines.size()) throw new AssertionError("registry order");
            var props=new ArrayList<>(b.getStateDefinition().getProperties());
            var states=b.getStateDefinition().getPossibleStates();
            for (BlockState s:states) {
                int local=0;
                for (Property p:props) local=local*p.getPossibleValues().size()+p.getPossibleValues().indexOf(s.getValue(p));
                if (Block.BLOCK_STATE_REGISTRY.getId(s)!=base+local) throw new AssertionError(state(s)+" has id "+Block.BLOCK_STATE_REGISTRY.getId(s)+", not "+(base+local));
            }
            int dflt=Block.BLOCK_STATE_REGISTRY.getId(b.defaultBlockState())-base;
            var line=new StringBuilder(BuiltInRegistries.BLOCK.getKey(b)+"\t"+dflt);
            for (Property p:props) {
                var values=new ArrayList<String>();
                for (Object v:p.getPossibleValues()) values.add(p.getName((Comparable)v));
                line.append("\t"+p.getName()+":"+String.join(",",values));
            }
            lines.add(line.toString());
            base+=states.size();
        }
        if (base!=Block.BLOCK_STATE_REGISTRY.size()) throw new AssertionError(base+" states");
        Files.write(out,lines);
    }

    // A rule row contains only facts visible without a world. A dash marks a getter
    // that reads a neighbour or block entity. The index is in exact StateId order.
    static List<String> cellRules(BlockState state) {
        Block block=state.getBlock();
        String conductor="-", sturdy="-", waterContainer="no";
        try { conductor=Boolean.toString(state.isRedstoneConductor(LOCAL,BlockPos.ZERO)); }
        catch (Refused ignored) {}
        try {
            int mask=0;
            for (Direction dir:Direction.values()) {
                if (state.isFaceSturdy(LOCAL,BlockPos.ZERO,dir)) mask|=1<<dir.get3DDataValue();
            }
            sturdy=Integer.toString(mask);
        } catch (Refused ignored) {}
        if (block instanceof LiquidBlockContainer container) {
            boolean accepts=container.canPlaceLiquid(null,LOCAL,BlockPos.ZERO,state,Fluids.WATER);
            if (container.canPlaceLiquid(null,LOCAL,BlockPos.ZERO,state,Fluids.LAVA))
                throw new AssertionError("unmodeled lava container: "+state);
            if (block instanceof SimpleWaterloggedBlock) {
                waterContainer=accepts ? "accepts" : "rejects";
            } else {
                if (accepts) throw new AssertionError("unmodeled liquid container: "+state);
                waterContainer="other";
            }
        }
        return List.of(
            Integer.toHexString(Float.floatToRawIntBits(state.getDestroySpeed(LOCAL,BlockPos.ZERO))),
            Boolean.toString(state.requiresCorrectToolForDrops()), conductor, sturdy,
            state.getPistonPushReaction().name(), Boolean.toString(JarRules.blocksMotion(state)),
            Boolean.toString(state.canBeReplaced(Fluids.WATER)), Boolean.toString(state.canBeReplaced(Fluids.LAVA)),
            Boolean.toString(state.canBeReplaced()), Boolean.toString(state.isSignalSource()),
            Boolean.toString(state.hasBlockEntity()), Boolean.toString(state.isAir()), waterContainer,
            JarRules.hasFluidAdmissionTag() ? JarRules.washedAway(state)+":"+state.isSolid() : "");
    }

    // Keep the columns read by the kit projection in place. The same rows serve
    // its block defaults and the simulator's full state index.
    static String cellRuleLine(String name, List<String> row) {
        float hardness=Float.intBitsToFloat(Integer.parseUnsignedInt(row.get(0),16));
        String line=String.join("\t", name, Float.toString(hardness), row.get(1).equals("true")?"y":"n",
            row.get(2), row.get(3), row.get(4), row.get(5), row.get(6), row.get(7), row.get(8),
            row.get(9), row.get(10).equals("true")?"y":"n", row.get(11)+":"+row.get(12));
        return row.get(13).isEmpty() ? line : line+"\t"+row.get(13);
    }

    static void writeCellRules(Path out, Path rules) throws IOException {
        var ids=new LinkedHashMap<List<String>,Integer>();
        var index=new ArrayList<String>();
        var rows=new ArrayList<String>();
        int blocks=0, states=0, previous=-1;
        for (Block block:BuiltInRegistries.BLOCK) {
            if (BuiltInRegistries.BLOCK.getId(block)!=blocks++) throw new AssertionError("registry order");
            var defaults=cellRules(block.defaultBlockState());
            ids.putIfAbsent(defaults,rows.size());
            rows.add(cellRuleLine(BuiltInRegistries.BLOCK.getKey(block).getPath(),defaults));
        }
        for (Block block:BuiltInRegistries.BLOCK) {
            for (BlockState state:block.getStateDefinition().getPossibleStates()) {
                if (Block.getId(state)!=states) throw new AssertionError("state order: "+state);
                int id=ids.computeIfAbsent(cellRules(state), row -> {
                    int next=rows.size();
                    rows.add(cellRuleLine("@"+next,row));
                    return next;
                });
                if (id!=previous && previous!=-1) index.add(states+"\t"+previous);
                previous=id;
                states++;
            }
        }
        if (blocks!=BuiltInRegistries.BLOCK.size() || states!=Block.BLOCK_STATE_REGISTRY.size())
            throw new AssertionError(blocks+" blocks, "+states+" states");
        index.add(states+"\t"+previous);
        index.addFirst("# state id (exclusive end)\trule row");
        rows.addFirst("# block default or variant\thardness\tcorrect tool\tconductor\tsturdy faces\tpush reaction\tblocks motion\treplaceable by water\treplaceable by lava\treplaceable\tsignal source\tblock entity\tair:water container"
            + (JarRules.hasFluidAdmissionTag() ? "\twashed away by fluids:solid" : ""));
        Files.write(rules,rows);
        Files.write(out.resolve("cell_rule_index.tsv"),index);
    }

    // hooks.tsv: the three per-tick hooks' answers that change only the world, one row per block,
    // naming the class family whose body runs. A block with no row answers none of them in the world
    // — the state's own `inside` and `step` columns answer the hooks that move the body — so this is
    // the column the model row cannot carry: a family is a class, and a model is a shape.
    static void writeHooks(Path out) throws Exception {
        var lines=new ArrayList<String>(List.of(
            "# the three per-tick hooks' answers that change only the world, one row per block: the class",
            "# family whose body runs (`Entity.move` stepOn, `checkFallDamage` fallOn, `checkInsideBlocks`",
            "# entityInside). A block with no row answers none of them in the world; the state's own inside",
            "# and step columns answer the rest. Generated by tools/ModelTable.java from HOOKS.",
            "# block\tentityInside\tstepOn\tfallOn"));
        var rows=new TreeMap<String,String>();
        for(Block b:BuiltInRegistries.BLOCK) {
            String inside,step,fall;
            try { inside=hook(b,"entityInside"); step=hook(b,"stepOn"); fall=hook(b,"fallOn"); }
            catch (Refused r) { continue; } // a refused block has no row to carry the answer
            if (!(inside.startsWith("world:")||step.startsWith("world:")||fall.startsWith("world:"))) continue;
            // Registry order is not a file's order: a sorted table diffs by the block it names.
            rows.put(BuiltInRegistries.BLOCK.getKey(b).toString(),inside+"\t"+step+"\t"+fall);
        }
        for (var entry:rows.entrySet()) lines.add(entry.getKey()+"\t"+entry.getValue());
        Files.write(out,lines);
        System.out.println(rows.size()+" blocks answer a hook only by changing the world");
    }

    // burn.tsv: `FireBlock.bootStrap`'s registrations, per block: the odds a fire catches it and the
    // odds it burns. A block's answer and not a model's — two blocks share a shape and not a fire
    // (an oak fence and a nether brick fence are the same model and 5/20 against 0/0).
    static void writeBurn(Path out) throws Exception {
        var lines=new ArrayList<String>(List.of(
            "# what a fire takes to catch a block and to burn it: `FireBlock.bootStrap`'s registrations, one",
            "# row per block. A block's answer, not a model's: two blocks share a shape and not a fire. A block",
            "# with no row is (0, 0) — a waterlogged cell and a block the table never named both refuse fire.",
            "# Generated by tools/ModelTable.java: FireBlock.getIgniteOdds / getBurnOdds of the default state.",
            "# block\tignite\tburn"));
        var rows=new TreeMap<String,String>();
        for(Block b:BuiltInRegistries.BLOCK) {
            int[] odds=JarRules.fireOdds(b.defaultBlockState());
            if (odds[0]==0 && odds[1]==0) continue;
            rows.put(BuiltInRegistries.BLOCK.getKey(b).toString(),odds[0]+"\t"+odds[1]);
        }
        for (var entry:rows.entrySet()) lines.add(entry.getKey()+"\t"+entry.getValue());
        Files.write(out,lines);
        System.out.println(rows.size()+" blocks carry fire odds");
    }

    // block-props.tsv: the properties a block's own `BlockBehaviour.Properties` carry, one row per
    // block. A model row is a shape and a cell row is a state: neither can carry what the game reads
    // before it asks anything else — how long the block takes, what an explosion spends on it, what a
    // body slides and jumps on, whether lava lights it, whether a fire takes to it. Every float is its
    // raw bits, and the two fire columns are `JarRules.fireOdds`, the reader `burn.tsv` prints, so the
    // two tables cannot disagree.
    static void writeBlockProps(Path out) throws Exception {
        var lines=new ArrayList<String>(List.of(
            "# what a block's own `BlockBehaviour.Properties` say about it, one row per block, sorted by id:",
            "# the facts the game reads before it asks a state anything, and no model row carries (a model is",
            "# a shape, a cell row is a state). Every float is its raw bits in hex, so a row compares bit for",
            "# bit. destroy time `Block.defaultDestroyTime()` (-1 = unbreakable); explosion resistance",
            "# `getExplosionResistance()`; friction, speed factor, jump factor `getFriction()`, `getSpeedFactor()`,",
            "# `getJumpFactor()`; ignited by lava `BlockState.ignitedByLava()` of the default state; ignite and",
            "# burn odds `FireBlock.bootStrap`'s registrations, the reader `burn.tsv` prints, 0 where that table",
            "# has no row. Generated by tools/ModelTable.java.",
            "# block\tdestroy time\texplosion resistance\tfriction\tspeed factor\tjump factor\tignited by lava\tignite odds\tburn odds"));
        var rows=new TreeMap<String,String>();
        int ignited=0, flammable=0;
        for(Block b:BuiltInRegistries.BLOCK) {
            BlockState s=b.defaultBlockState();
            int[] odds=JarRules.fireOdds(s);
            boolean lava=s.ignitedByLava();
            if (lava) ignited++;
            if (odds[0]!=0 || odds[1]!=0) flammable++;
            rows.put(BuiltInRegistries.BLOCK.getKey(b).toString(),String.join("\t",
                fp(b.defaultDestroyTime()),fp(b.getExplosionResistance()),fp(b.getFriction()),
                fp(b.getSpeedFactor()),fp(b.getJumpFactor()),Boolean.toString(lava),
                Integer.toString(odds[0]),Integer.toString(odds[1])));
        }
        for (var entry:rows.entrySet()) lines.add(entry.getKey()+"\t"+entry.getValue());
        Files.write(out,lines);
        System.out.println(rows.size()+" blocks carry properties; "+ignited+" are ignited by lava, "+flammable+" carry fire odds");
    }

    // mob-effect-props.tsv: what each `MobEffect` carries, one row per effect. The attributes are the
    // modifiers the effect creates at amplifier 0 through `MobEffect.createModifiers` — the game's own
    // amounts and operations, so a rule reads a row instead of a class, and an amplifier scales it.
    static void writeMobEffects(Path out) throws Exception {
        var lines=new ArrayList<String>(List.of(
            "# what each `MobEffect` carries, one row per effect, sorted by id: the category, the colour (RGB",
            "# hex), whether it is instantaneous, its blend durations in ticks, and the attribute modifiers it",
            "# creates at amplifier 0 (`MobEffect.createModifiers`, the game's own numbers). `attributes` is",
            "# empty, or entries `attribute id:modifier id:operation:amount hex` joined by a space, sorted by",
            "# attribute id. Generated by tools/ModelTable.java.",
            "# effect\tcategory\tcolour\tinstantaneous\tblend in\tblend out\tblend out advance\tattributes"));
        var rows=new TreeMap<String,String>();
        int modifiers=0;
        for(MobEffect effect:BuiltInRegistries.MOB_EFFECT) {
            var created=new TreeMap<String,String>();
            effect.createModifiers(0,(attribute,modifier) -> {
                Identifier key=BuiltInRegistries.ATTRIBUTE.getKey(attribute.value());
                if (key==null) throw new AssertionError("unregistered attribute "+attribute);
                created.put(key+":"+modifier.id(),modifier.operation().getSerializedName()+":"
                    +Long.toHexString(Double.doubleToRawLongBits(modifier.amount())));
            });
            modifiers+=created.size();
            rows.put(BuiltInRegistries.MOB_EFFECT.getKey(effect).toString(),String.join("\t",
                effect.getCategory().name(),String.format("%06x",effect.getColor()&0xFFFFFF),
                Boolean.toString(effect.isInstantaneous()),Integer.toString(effect.getBlendInDurationTicks()),
                Integer.toString(effect.getBlendOutDurationTicks()),Integer.toString(effect.getBlendOutAdvanceTicks()),
                created.entrySet().stream().map(e -> e.getKey()+":"+e.getValue()).collect(Collectors.joining(" "))));
        }
        for (var entry:rows.entrySet()) lines.add(entry.getKey()+"\t"+entry.getValue());
        Files.write(out,lines);
        System.out.println(rows.size()+" effects carry properties, "+modifiers+" attribute modifiers between them");
    }

    // mob_kinds.tsv (the law's `mob::KINDS`): one row per kind `DefaultAttributes` holds a supplier
    // for whose supplier carries `FOLLOW_RANGE`, in registry order — every kind a mob's AI runs, and
    // only those: `Mob.createMobAttributes` puts `FOLLOW_RANGE` on each `Mob` subclass, and a `MISC`
    // kind that carries one (`villager`, the three golems) is a `Mob` too. Every value is a getter's
    // or a tag's answer.
    // `getAmbientSoundInterval` is no column: it is an instance method, and `HappyGhast`'s override
    // is not a constant. The cites are generated: each names its member's whole extent in this jar.
    static java.lang.classfile.MethodModel method(Class<?> c, String name) throws IOException {
        byte[] bytes;
        try (var in=ClassLoader.getSystemResourceAsStream(c.getName().replace('.','/')+".class")) { bytes=in.readAllBytes(); }
        var found=java.lang.classfile.ClassFile.of().parse(bytes).methods().stream().filter(m -> m.methodName().equalsString(name)).toList();
        if (found.size()!=1) throw new Refused(c.getSimpleName()+"."+name+" has "+found.size()+" bodies");
        return found.get(0);
    }
    static String cite(Class<?> c, String name) throws IOException {
        int length=((java.lang.classfile.attribute.CodeAttribute)method(c,name).code().orElseThrow()).codeLength();
        return "# source: jar "+SharedConstants.getCurrentVersion().name()+" "+c.getSimpleName()+"."+name+" 0-"+(length-1);
    }
    @SuppressWarnings("unchecked")
    static void writeMobKinds(Path out) throws Exception {
        var attributes=new ArrayList<Holder<net.minecraft.world.entity.ai.attributes.Attribute>>();
        for (var a:BuiltInRegistries.ATTRIBUTE) attributes.add(BuiltInRegistries.ATTRIBUTE.wrapAsHolder(a));
        Set<String> undead=loadTag("entity_type",EntityTypeTags.UNDEAD.location().toString());
        Set<String> burns=loadTag("entity_type",EntityTypeTags.BURN_IN_DAYLIGHT.location().toString());
        var rows=new ArrayList<String>();
        int[] counts=new int[4];
        for (EntityType<?> t:BuiltInRegistries.ENTITY_TYPE) {
            if (!DefaultAttributes.hasSupplier(t)) continue;
            var s=DefaultAttributes.getSupplier((EntityType<? extends LivingEntity>)t);
            if (!s.hasAttribute(Attributes.FOLLOW_RANGE)) continue;
            String name=BuiltInRegistries.ENTITY_TYPE.getKey(t).toString();
            var d=t.getDimensions();
            boolean[] flags={t.fireImmune(),t.canSpawnFarFromPlayer(),undead.contains(name),burns.contains(name)};
            for (int i=0;i<4;i++) if (flags[i]) counts[i]++;
            var row=new StringBuilder("kind\t"+name+"\t"+t.getCategory().name()+"\t"+fp(d.width())+"\t"+fp(d.height())+"\t"+fp(d.eyeHeight()));
            for (boolean flag:flags) row.append('\t').append(flag);
            for (var h:attributes) row.append('\t').append(s.hasAttribute(h)?String.format("%016x",Double.doubleToRawLongBits(s.getBaseValue(h))):"-");
            rows.add(row.toString());
        }
        if (rows.size()!=90) throw new AssertionError(rows.size()+" kinds, not 90");
        var lines=new ArrayList<String>(List.of(
            cite(DefaultAttributes.class,"getSupplier"),cite(DefaultAttributes.class,"hasSupplier"),
            cite(AttributeSupplier.class,"hasAttribute"),cite(AttributeSupplier.class,"getBaseValue"),
            cite(EntityType.class,"getDimensions"),cite(EntityType.class,"fireImmune"),
            cite(EntityType.class,"canSpawnFarFromPlayer"),cite(EntityType.class,"getCategory"),
            cite(EntityDimensions.class,"eyeHeight"),cite(Mob.class,"aiStep")));
        String version=SharedConstants.getCurrentVersion().name();
        lines.add("# source: jar "+version+" data/minecraft/tags/entity_type/undead.json");
        lines.add("# source: jar "+version+" data/minecraft/tags/entity_type/burn_in_daylight.json");
        lines.addAll(List.of(
            "# mob_kinds.tsv: one row per kind with a `DefaultAttributes` supplier that carries",
            "# `FOLLOW_RANGE` (a `Mob`'s AI reads it), in registry",
            "# order. Floats are raw bits (f32 = 8 hex, f64 = 16); an attribute is the supplier's base value,",
            "# or `-` where the supplier lacks it. `undead` and `burns` are the `undead` and `burn_in_daylight`",
            "# tags; `Mob.aiStep` reads the second.",
            "# Generated by engine/world/tools/ModelTable.java --mob-kinds.",
            "# kind\tname\tcategory\twidth\theight\teye\tfire_immune\tfar_spawn\tundead\tburns\t"
                +attributes.stream().map(h -> BuiltInRegistries.ATTRIBUTE.getKey(h.value()).getPath()).collect(Collectors.joining("\t"))));
        lines.addAll(rows);
        Files.write(out,lines);
        System.err.println(rows.size()+" kinds; "+counts[0]+" fire immune, "+counts[1]+" far-spawn, "+counts[2]+" undead, "+counts[3]+" burn");
    }

    // spawn_cycle.tsv: NaturalSpawner's numbers as the jar holds them — each MobCategory's row, the
    // spawner's own constants (reflected), the two numbers Mob.checkDespawn compares against (its
    // sipush operands, in order), and the global cap run on the jar's own SpawnState over a grid of
    // loaded-chunk counts and live counts around each category's cap.
    static void writeSpawnCycle(Path out) throws Exception {
        var spawning=new HashSet<MobCategory>(Arrays.asList((MobCategory[])staticField(NaturalSpawner.class,"SPAWNING_CATEGORIES")));
        var rows=new ArrayList<String>();
        for (MobCategory c:MobCategory.values())
            rows.add("category\t"+c.name()+"\t"+c.getName()+"\t"+c.getMaxInstancesPerChunk()+"\t"+c.isFriendly()+"\t"+c.isPersistent()
                +"\t"+c.getDespawnDistance()+"\t"+c.getNoDespawnDistance()+"\t"+spawning.contains(c));
        for (String f:List.of("MIN_SPAWN_DISTANCE","SPAWN_DISTANCE_CHUNK","SPAWN_DISTANCE_BLOCK","INSCRIBED_SQUARE_SPAWN_DISTANCE_CHUNK","MAGIC_NUMBER"))
            rows.add("const\t"+f+"\t"+staticField(NaturalSpawner.class,f));
        var operands=new ArrayList<Integer>();
        for (var e:((java.lang.classfile.attribute.CodeAttribute)method(Mob.class,"checkDespawn").code().orElseThrow()).elementList())
            if (e instanceof java.lang.classfile.instruction.ConstantInstruction.ArgumentConstantInstruction a && a.opcode()==java.lang.classfile.Opcode.SIPUSH)
                operands.add(a.constantValue());
        if (operands.size()!=2) throw new AssertionError("Mob.checkDespawn pushes "+operands);
        rows.add("const\tNO_ACTION_TIME\t"+operands.get(0));
        rows.add("const\tDESPAWN_CHANCE\t"+operands.get(1));
        int magic=(Integer)staticField(NaturalSpawner.class,"MAGIC_NUMBER");
        var make=NaturalSpawner.SpawnState.class.getDeclaredConstructor(int.class,it.unimi.dsi.fastutil.objects.Object2IntOpenHashMap.class,PotentialCalculator.class,LocalMobCapCalculator.class);
        var global=NaturalSpawner.SpawnState.class.getDeclaredMethod("canSpawnForCategoryGlobal",MobCategory.class);
        make.setAccessible(true); global.setAccessible(true);
        for (MobCategory c:MobCategory.values()) {
            if (!spawning.contains(c)) continue;
            for (int chunks:new int[]{1,17,289,441,1000}) {
                int cap=c.getMaxInstancesPerChunk()*chunks/magic;
                for (int count:new TreeSet<>(List.of(0,Math.max(cap-1,0),cap,cap+1))) {
                    var counts=new it.unimi.dsi.fastutil.objects.Object2IntOpenHashMap<MobCategory>();
                    counts.put(c,count);
                    rows.add("cap\t"+c.name()+"\t"+chunks+"\t"+count+"\t"+global.invoke(make.newInstance(chunks,counts,null,null),c));
                }
            }
        }
        var lines=new ArrayList<String>(List.of(
            cite(MobCategory.class,"<clinit>"),cite(NaturalSpawner.class,"<clinit>"),
            cite(Mob.class,"checkDespawn"),cite(NaturalSpawner.SpawnState.class,"canSpawnForCategoryGlobal"),
            "# spawn_cycle.tsv: the numbers of the natural spawn cycle, read off the jar. `category`: each",
            "# MobCategory in declaration order — its cap per chunk, friendly, persistent, the despawn and",
            "# no-despawn distances, and whether NaturalSpawner.SPAWNING_CATEGORIES holds it. `const`: the",
            "# spawner's static fields, then Mob.checkDespawn's two sipush operands (the idle ticks past which",
            "# a body may despawn, and the one-in odds it does). `cap`: the jar's own",
            "# SpawnState.canSpawnForCategoryGlobal for that category, loaded-chunk count and live count.",
            "# Generated by engine/world/tools/ModelTable.java --spawn-cycle.",
            "# category\tenum\tname\tmax\tfriendly\tpersistent\tdespawn\tno_despawn\tspawning",
            "# const\tname\tvalue",
            "# cap\tenum\tchunks\tcount\tcan_spawn"));
        lines.addAll(rows);
        Files.write(out,lines);
        System.err.println(rows.size()+" spawn-cycle rows");
    }
    static Object staticField(Class<?> c, String name) throws Exception {
        var f=c.getDeclaredField(name); f.setAccessible(true); return f.get(null);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion(); Bootstrap.bootStrap();
        if (args[0].equals("--shapes")) { shapes(Path.of(args[1]),Arrays.copyOfRange(args,2,args.length)); return; }
        if (args[0].equals("--states")) { states(Path.of(args[1])); return; }
        if (args[0].equals("--cell-rules")) { writeCellRules(Path.of(args[1]),Path.of(args[2])); return; }
        if (args[0].equals("--block-props")) { writeBlockProps(Path.of(args[1])); return; }
        if (args[0].equals("--mob-effects")) { writeMobEffects(Path.of(args[1])); return; }
        if (args[0].equals("--mob-kinds")) { writeMobKinds(Path.of(args[1])); return; }
        if (args[0].equals("--spawn-cycle")) { writeSpawnCycle(Path.of(args[1])); return; }
        var rows=new TreeMap<String,String>();
        // Each registry state lands in one bucket of its block: "modeled", or the reason it is refused.
        var census=new TreeMap<String,Integer>();
        int total=0;
        for(Block b:BuiltInRegistries.BLOCK) {
            String name=BuiltInRegistries.BLOCK.getKey(b).toString();
            for(BlockState s:b.getStateDefinition().getPossibleStates()) {
                String bucket="modeled";
                try { rows.put(state(s),model(s)); } catch (Refused r) { bucket=r.getMessage(); }
                census.merge(name+"\t"+bucket,1,Integer::sum); total++;
            }
        }
        if (total!=Block.BLOCK_STATE_REGISTRY.size()) throw new AssertionError(total+" states; registry has "+Block.BLOCK_STATE_REGISTRY.size());
        // Equal physical models share one record; state identity still stays exact.
        var models=new TreeSet<String>(rows.values());
        var ids=new HashMap<String,Integer>(); var modelLines=new ArrayList<String>();
        for(String m:models) { ids.put(m,ids.size()); modelLines.add(m); }
        // Store the generator: per block, the properties that change its model, and their values' model ids.
        // maps.tsv: relevant properties, then "values:slot" entries. blocks.tsv: block, map, model id per slot.
        var blockLines=new ArrayList<String>();
        var maps=new HashMap<String,Integer>();
        int checked=0;
        for(Block b:BuiltInRegistries.BLOCK) {
            var states=b.getStateDefinition().getPossibleStates();
            long modeled=states.stream().filter(s -> rows.containsKey(state(s))).count();
            if (modeled==0) continue;
            if (modeled!=states.size()) throw new AssertionError(BuiltInRegistries.BLOCK.getKey(b)+" is partly modeled");
            // A property counts when changing it alone, from some state, changes the model row.
            var relevant=b.getStateDefinition().getProperties().stream().sorted(Comparator.comparing(Property::getName))
                .filter(p -> states.stream().anyMatch(s -> p.getPossibleValues().stream()
                    .anyMatch(v -> !rows.get(state(s)).equals(rows.get(state(with(s,p,(Comparable)v)))))))
                .toList();
            var entries=new TreeMap<String,Integer>();
            for (BlockState s:states) entries.putIfAbsent(relevant.stream().map(p -> property(s,p)).collect(Collectors.joining(",")),ids.get(rows.get(state(s))));
            // Blocks share a map from values to local slots; each block lists its model id per slot.
            var slots=new ArrayList<Integer>(new LinkedHashSet<>(entries.values()));
            String map=relevant.stream().map(Property::getName).collect(Collectors.joining(","))+"\t"
                +entries.entrySet().stream().map(e -> e.getKey()+":"+slots.indexOf(e.getValue())).collect(Collectors.joining(" "));
            int index=maps.computeIfAbsent(map,m -> maps.size());
            // The stored lookup must reproduce every state's model id.
            var local=new HashMap<String,Integer>();
            for (String e:map.split("\t",-1)[1].split(" ")) local.put(e.substring(0,e.lastIndexOf(':')),Integer.parseInt(e.substring(e.lastIndexOf(':')+1)));
            for (BlockState s:states) {
                int id=slots.get(local.get(relevant.stream().map(p -> property(s,p)).collect(Collectors.joining(","))));
                if (id!=ids.get(rows.get(state(s)))) throw new AssertionError(state(s)+" looks up model "+id+", not "+ids.get(rows.get(state(s))));
                checked++;
            }
            blockLines.add(BuiltInRegistries.BLOCK.getKey(b)+"\t"+index+"\t"+slots.stream().map(String::valueOf).collect(Collectors.joining(",")));
        }
        if (checked!=rows.size()) throw new AssertionError(checked+" states checked of "+rows.size());
        var mapLines=new ArrayList<String>(Collections.nCopies(maps.size(),""));
        maps.forEach((m,i) -> mapLines.set(i,m));
        Files.write(Path.of(args[0],"maps.tsv"),mapLines);
        Files.write(Path.of(args[0],"models.tsv"),modelLines);
        writeHooks(Path.of(args[0],"hooks.tsv"));
        writeBurn(Path.of(args[0],"burn.tsv"));
        writeBlockProps(Path.of(args[0],"block-props.tsv"));
        writeMobEffects(Path.of(args[0],"mob-effect-props.tsv"));
        var defaults=new TreeSet<String>();
        for(Block b:BuiltInRegistries.BLOCK) if(rows.containsKey(state(b.defaultBlockState()))) defaults.add(state(b.defaultBlockState()));
        Files.write(Path.of(args[0],"defaults.txt"),defaults);
        Files.writeString(Path.of(args[0],"version.txt"),Integer.toString(SharedConstants.getCurrentVersion().dataVersion().version())+"\n");
        Files.write(Path.of(args[0],"blocks.tsv"),blockLines);
        var censusLines=new ArrayList<String>(List.of("# "+Block.BLOCK_STATE_REGISTRY.size()+" registry states"));
        for(var entry:census.entrySet()) censusLines.add(entry.getKey()+"\t"+entry.getValue());
        Files.write(Path.of(args[0],"census.tsv"),censusLines);
        Path out=Path.of(args[0]).normalize();
        writeCellRules(out,out.resolve("rules.tsv"));
        System.out.println(rows.size()+" of "+total+" states modeled, "+models.size()+" physical models");
    }
}
