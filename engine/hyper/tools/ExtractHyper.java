import com.google.gson.*;
import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.zip.*;
import net.minecraft.SharedConstants;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.server.Bootstrap;
import net.minecraft.tags.BlockTags;
import net.minecraft.tags.ItemTags;
import net.minecraft.tags.TagKey;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.food.FoodProperties;
import net.minecraft.world.item.*;
import net.minecraft.world.item.component.Tool;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.state.BlockState;

/**
 * Deterministic jar extractor for engine/hyper.
 * Reads Mojang registries, item tags, recipes, loot tables, trades, and fuels from a verified jar.
 * Works identically on 26.2 and 26.3 without touching engine/world/.
 */
public final class ExtractHyper {
    // Physical effect mask bits (aligned with engine/hyper/src/schema.rs)
    static final long EFF_SOLID_BLOCK     = 1L << 0;
    static final long EFF_STEP_SLICE      = 1L << 1;
    static final long EFF_FLUID_WATER     = 1L << 2;
    static final long EFF_FLUID_LAVA      = 1L << 3;
    static final long EFF_FLUID_SNOW      = 1L << 4;
    static final long EFF_FALL_RESET      = 1L << 5;
    static final long EFF_BOAT_SURFACE    = 1L << 6;
    static final long EFF_RANGED_IMPULSE  = 1L << 7;
    static final long EFF_EXPLOSIVE_END   = 1L << 8;
    static final long EFF_PORTAL_FRAME    = 1L << 9;
    static final long EFF_PORTAL_IGNITE   = 1L << 10;
    static final long EFF_TOOL_PICK       = 1L << 11;
    static final long EFF_TOOL_AXE        = 1L << 12;
    static final long EFF_TOOL_SHOVEL     = 1L << 13;
    static final long EFF_TOOL_SHEARS     = 1L << 14;
    static final long EFF_WEAPON          = 1L << 15;
    static final long EFF_FOOD            = 1L << 16;
    static final long EFF_PEARL_WORMHOLE  = 1L << 17;
    static final long EFF_EYE_LOCATOR     = 1L << 18;
    static final long EFF_ELYTRA          = 1L << 19;
    static final long EFF_SHIELD          = 1L << 20;
    static final long EFF_STATION_CRAFT   = 1L << 21;
    static final long EFF_STATION_SMELT   = 1L << 22;
    static final long EFF_STATION_BREW    = 1L << 23;
    static final long EFF_FUEL            = 1L << 24;

    // Loot condition bits
    static final int COND_KILLED_BY_PLAYER = 1 << 0;
    static final int COND_SILK_TOUCH       = 1 << 1;
    static final int COND_NO_SILK_TOUCH    = 1 << 2;
    static final int COND_FORTUNE          = 1 << 3;
    static final int COND_SURVIVES_EXPL    = 1 << 4;
    static final int COND_SHEARS           = 1 << 5;
    static final int COND_RANDOM_CHANCE    = 1 << 6;
    static final int COND_ENTITY_PROPS     = 1 << 7;
    static final int COND_UNMODELED        = 1 << 8;

    static final class RefusalException extends RuntimeException {
        RefusalException(String msg) { super(msg, null, false, false); }
    }

    static final class ItemRow {
        final int nodeId;
        final String name;
        final String componentTag;
        final int baseItemId;
        final int maxStack;
        final int foodNutrition;
        final int foodSatMilli;
        long effectMask;

        ItemRow(int nodeId, String name, String componentTag, int baseItemId, int maxStack, int foodNutrition, int foodSatMilli, long effectMask) {
            this.nodeId = nodeId;
            this.name = name;
            this.componentTag = componentTag;
            this.baseItemId = baseItemId;
            this.maxStack = maxStack;
            this.foodNutrition = foodNutrition;
            this.foodSatMilli = foodSatMilli;
            this.effectMask = effectMask;
        }
    }

    private final List<ItemRow> items = new ArrayList<>();
    private final Map<String, Integer> itemKeyToNodeId = new LinkedHashMap<>();
    private final Map<String, Integer> baseNameToId = new LinkedHashMap<>();
    private final Map<String, DataComponentMap> baseComponents = new HashMap<>();
    private final Map<String, Item> baseItems = new HashMap<>();

    private final Map<String, JsonObject> rawTags = new TreeMap<>();
    private final Map<String, Set<Integer>> resolvedTags = new TreeMap<>();
    private final Map<String, Integer> tagNameToId = new LinkedHashMap<>();

    private final Map<String, JsonObject> rawBlockTags = new TreeMap<>();
    private final Map<String, Set<String>> resolvedBlockTags = new TreeMap<>();
    private final Map<String, List<String>> blockLootNonSilkDrops = new HashMap<>();

    private final Map<String, JsonElement> contextIntProviders = new HashMap<>();
    private final Map<String, JsonObject> predicates = new HashMap<>();
    private final Map<String, Integer> fuels = new TreeMap<>();

    public static void main(String[] args) throws Exception {
        if (args.length < 3) {
            System.err.println("Usage: ExtractHyper <clientJar> <outDir> <mcVersion>");
            System.exit(2);
        }
        Path jarPath = Path.of(args[0]);
        Path outDir = Path.of(args[1]);
        String mcVersion = args[2];
        Files.createDirectories(outDir);

        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        HolderLookup.Provider provider;
        try {
            provider = (HolderLookup.Provider) net.minecraft.data.registries.VanillaRegistries.class
                .getMethod("createWorldLookup").invoke(null);
        } catch (NoSuchMethodException e) {
            provider = (HolderLookup.Provider) net.minecraft.data.registries.VanillaRegistries.class
                .getMethod("createLookup").invoke(null);
        }
        for (var pending : BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(provider)) {
            pending.apply();
        }

        ExtractHyper extractor = new ExtractHyper();
        extractor.run(jarPath, outDir, mcVersion, provider);
    }

    private void run(Path jarPath, Path outDir, String mcVersion, HolderLookup.Provider provider) throws Exception {
        int dataVersion = SharedConstants.getCurrentVersion().dataVersion().version();

        try (ZipFile zip = new ZipFile(jarPath.toFile(), StandardCharsets.UTF_8)) {
            // 1. Load context_int_provider and predicates and item tags from jar JSONs first
            Enumeration<? extends ZipEntry> entries = zip.entries();
            List<ZipEntry> recipeEntries = new ArrayList<>();
            List<ZipEntry> lootEntries = new ArrayList<>();
            List<ZipEntry> tradeEntries = new ArrayList<>();
            List<ZipEntry> tradeSetEntries = new ArrayList<>();

            while (entries.hasMoreElements()) {
                ZipEntry e = entries.nextElement();
                if (e.isDirectory()) continue;
                String name = e.getName();
                if (!name.endsWith(".json")) continue;
                if (name.startsWith("data/minecraft/tags/item/")) {
                    String tagName = "minecraft:" + name.substring("data/minecraft/tags/item/".length(), name.length() - 5);
                    rawTags.put(tagName, parseJsonObject(zip, e));
                } else if (name.startsWith("data/minecraft/tags/block/")) {
                    String tagName = "minecraft:" + name.substring("data/minecraft/tags/block/".length(), name.length() - 5);
                    rawBlockTags.put(tagName, parseJsonObject(zip, e));
                } else if (name.startsWith("data/minecraft/context_int_provider/")) {
                    String key = "minecraft:" + name.substring("data/minecraft/context_int_provider/".length(), name.length() - 5);
                    contextIntProviders.put(key, parseJsonElement(zip, e));
                } else if (name.startsWith("data/minecraft/predicate/")) {
                    String key = "minecraft:" + name.substring("data/minecraft/predicate/".length(), name.length() - 5);
                    predicates.put(key, parseJsonObject(zip, e));
                } else if (name.startsWith("data/minecraft/recipe/")) {
                    recipeEntries.add(e);
                } else if (name.startsWith("data/minecraft/loot_table/")) {
                    lootEntries.add(e);
                } else if (name.startsWith("data/minecraft/villager_trade/")) {
                    tradeEntries.add(e);
                } else if (name.startsWith("data/minecraft/trade_set/")) {
                    tradeSetEntries.add(e);
                }
            }

            recipeEntries.sort(Comparator.comparing(ZipEntry::getName));
            lootEntries.sort(Comparator.comparing(ZipEntry::getName));
            tradeEntries.sort(Comparator.comparing(ZipEntry::getName));
            tradeSetEntries.sort(Comparator.comparing(ZipEntry::getName));

            // 2. Register all BuiltInRegistries.ITEM entries
            List<String> sortedItemNames = new ArrayList<>();
            for (var id : BuiltInRegistries.ITEM.keySet()) {
                sortedItemNames.add(id.toString());
            }
            Collections.sort(sortedItemNames);

            for (String itemName : sortedItemNames) {
                Item item = BuiltInRegistries.ITEM.getValue(Identifier.parse(itemName));
                if (item == null) continue;
                DataComponentMap comps = item.components();
                baseItems.put(itemName, item);
                baseComponents.put(itemName, comps);
                int maxStack = item.getDefaultMaxStackSize();
                FoodProperties food = comps.get(DataComponents.FOOD);
                int nut = food != null ? food.nutrition() : 0;
                int satMilli = food != null ? Math.round(food.saturation() * 1000.0f) : 0;
                long eff = computeEffectMask(itemName, item, comps);
                int id = items.size();
                items.add(new ItemRow(id, itemName, "-", id, maxStack, nut, satMilli, eff));
                itemKeyToNodeId.put(itemName, id);
                baseNameToId.put(itemName, id);
            }

            // 3. Resolve tags transitively
            int tid = 0;
            for (String tagName : rawTags.keySet()) {
                tagNameToId.put(tagName, tid++);
            }
            for (String tagName : rawTags.keySet()) {
                resolveTag(tagName, new HashSet<>());
            }
            for (String bTagName : rawBlockTags.keySet()) {
                resolveBlockTag(bTagName, new HashSet<>());
            }

            // Apply tag-based effect bits (e.g., boats, beds, slabs, stairs, carpets, tools)
            applyTagEffects();
            addPickaxeTierTags();

            // 4. Extract fuels (26.3 DataComponents.COOKING_FUEL vs 26.2 FuelValues)
            extractFuels(provider);
            for (String fItem : fuels.keySet()) {
                Integer nid = baseNameToId.get(fItem);
                if (nid != null) items.get(nid).effectMask |= EFF_FUEL;
            }

            // 5. Extract recipes, loot tables, trades (interning component variants as needed)
            List<String> recipeRows = new ArrayList<>();
            int recipesOk = 0, recipesRefused = 0;
            int edgeId = 0;
            for (ZipEntry e : recipeEntries) {
                String rel = e.getName().substring("data/minecraft/recipe/".length(), e.getName().length() - 5);
                JsonObject obj = parseJsonObject(zip, e);
                String row = parseRecipe(edgeId++, rel, obj);
                recipeRows.add(row);
                if (row.contains("\tFound\t")) recipesOk++; else recipesRefused++;
            }

            List<String> lootRows = new ArrayList<>();
            int lootOk = 0, lootRefused = 0;
            for (ZipEntry e : lootEntries) {
                String rel = e.getName().substring("data/minecraft/loot_table/".length(), e.getName().length() - 5);
                JsonObject obj = parseJsonObject(zip, e);
                String row = parseLootTable(edgeId++, "minecraft:" + rel, obj);
                lootRows.add(row);
                if (row.contains("\tFound\t")) lootOk++; else lootRefused++;
            }

            // Build trade_set map: trade_id -> (set_amount, set_size)
            Map<String, int[]> tradeSetInfo = new HashMap<>();
            for (ZipEntry e : tradeSetEntries) {
                String rel = e.getName().substring("data/minecraft/trade_set/".length(), e.getName().length() - 5);
                JsonObject obj = parseJsonObject(zip, e);
                int amount = evalIntConst(obj.get("amount"), 2);
                String tradesRef = obj.has("trades") && obj.get("trades").isJsonPrimitive() ? obj.get("trades").getAsString() : "";
                // Count trade entries matching profession/level prefix if tag matches
                tradeSetInfo.put(rel, new int[]{amount, 0, tradesRef.hashCode()});
            }

            List<String> tradeRows = new ArrayList<>();
            int tradesOk = 0, tradesRefused = 0;
            for (ZipEntry e : tradeEntries) {
                String rel = e.getName().substring("data/minecraft/villager_trade/".length(), e.getName().length() - 5);
                JsonObject obj = parseJsonObject(zip, e);
                String row = parseTrade(edgeId++, rel, obj, tradeSetInfo);
                tradeRows.add(row);
                if (row.contains("\tFound\t")) tradesOk++; else tradesRefused++;
            }

            // Extract mining & tool-tier laws directly from BuiltInRegistries.BLOCK + blockLootNonSilkDrops
            List<String> miningRows = extractMiningRows();

            // 6. Write TSVs deterministically
            writeItems(outDir.resolve("items.tsv"));
            writeTags(outDir.resolve("tags.tsv"));
            writeFuels(outDir.resolve("fuels.tsv"));
            writeLines(outDir.resolve("recipes.tsv"),
                "edge_id\tname\tkind\tstation\tticks\tinputs\toutputs\tstatus\trefusal", recipeRows);
            writeLines(outDir.resolve("loot.tsv"),
                "edge_id\tsource_kind\tsource_name\tcond_mask\tpools_pmf\tstatus\trefusal", lootRows);
            writeLines(outDir.resolve("trades.tsv"),
                "edge_id\tprofession\tlevel\twants\tgives\tmax_uses\tset_amount\tset_size\tstatus\trefusal", tradeRows);
            writeLines(outDir.resolve("mining.tsv"),
                "block_id\tdrop_item\thardness_milli\trequires_tool\ttool_kind\tmin_tier\tticks_hand\tticks_tier", miningRows);

            Files.writeString(outDir.resolve("version.txt"), dataVersion + "\n", StandardCharsets.UTF_8);
            String summary = String.format(Locale.ROOT,
                "mc_version=%s%ndata_version=%d%nitems=%d%nbase_items=%d%ntags=%d%nfuels=%d%nrecipes_total=%d%nrecipes_found=%d%nrecipes_refused=%d%nloot_total=%d%nloot_found=%d%nloot_refused=%d%ntrades_total=%d%ntrades_found=%d%ntrades_refused=%d%n",
                mcVersion, dataVersion, items.size(), sortedItemNames.size(), resolvedTags.size(), fuels.size(),
                recipeRows.size(), recipesOk, recipesRefused,
                lootRows.size(), lootOk, lootRefused,
                tradeRows.size(), tradesOk, tradesRefused);
            Files.writeString(outDir.resolve("summary.txt"), summary, StandardCharsets.UTF_8);
            System.out.print(summary);
        }
    }

    private int internNode(String itemName, String componentTag) {
        String key = (componentTag == null || componentTag.equals("-") || componentTag.isEmpty())
            ? itemName
            : itemName + "[" + componentTag + "]";
        Integer existing = itemKeyToNodeId.get(key);
        if (existing != null) return existing;
        Integer baseId = baseNameToId.get(itemName);
        if (baseId == null) {
            throw new IllegalStateException("Unknown item id in jar JSON: " + itemName);
        }
        ItemRow base = items.get(baseId);
        int id = items.size();
        items.add(new ItemRow(id, itemName, componentTag, baseId, base.maxStack, base.foodNutrition, base.foodSatMilli, base.effectMask));
        itemKeyToNodeId.put(key, id);
        return id;
    }

    private Set<Integer> resolveTag(String tagName, Set<String> visiting) {
        Set<Integer> cached = resolvedTags.get(tagName);
        if (cached != null) return cached;
        if (!visiting.add(tagName)) return Set.of();
        Set<Integer> out = new TreeSet<>();
        JsonObject obj = rawTags.get(tagName);
        if (obj != null && obj.has("values")) {
            for (JsonElement el : obj.getAsJsonArray("values")) {
                String v = el.isJsonPrimitive() ? el.getAsString()
                    : (el.isJsonObject() && el.getAsJsonObject().has("id") ? el.getAsJsonObject().get("id").getAsString() : "");
                if (v.isEmpty()) continue;
                if (v.startsWith("#")) {
                    out.addAll(resolveTag(v.substring(1), visiting));
                } else {
                    Integer nid = baseNameToId.get(normId(v));
                    if (nid != null) out.add(nid);
                }
            }
        }
        visiting.remove(tagName);
        resolvedTags.put(tagName, out);
        return out;
    }

    private long computeEffectMask(String name, Item item, DataComponentMap comps) {
        long m = 0L;
        if (comps.get(DataComponents.FOOD) != null) m |= EFF_FOOD;
        if (comps.get(DataComponents.WEAPON) != null) m |= EFF_WEAPON;
        if (comps.get(DataComponents.BLOCKS_ATTACKS) != null) m |= EFF_SHIELD;
        if (comps.get(DataComponents.GLIDER) != null) m |= EFF_ELYTRA;

        Tool tool = comps.get(DataComponents.TOOL);
        if (tool != null) {
            // Check against canonical blocks using Mojang's own Tool component!
            BlockState stone = Blocks.STONE.defaultBlockState();
            BlockState oakLog = Blocks.OAK_LOG.defaultBlockState();
            BlockState dirt = Blocks.DIRT.defaultBlockState();
            BlockState leaves = Blocks.OAK_LEAVES.defaultBlockState();
            if (tool.isCorrectForDrops(stone) || tool.getMiningSpeed(stone) > 1.5f) m |= EFF_TOOL_PICK;
            if (tool.getMiningSpeed(oakLog) > 1.5f) m |= EFF_TOOL_AXE;
            if (tool.getMiningSpeed(dirt) > 1.5f) m |= EFF_TOOL_SHOVEL;
            if (tool.isCorrectForDrops(leaves) || tool.getMiningSpeed(leaves) > 5.0f) m |= EFF_TOOL_SHEARS;
        }

        if (item instanceof BlockItem bi) {
            Block b = bi.getBlock();
            BlockState st = b.defaultBlockState();
            if (b instanceof SlabBlock || b instanceof StairBlock || b instanceof SnowLayerBlock || b instanceof CarpetBlock) {
                m |= EFF_STEP_SLICE;
            }
            if (b instanceof SlimeBlock || b instanceof HayBlock || b instanceof WebBlock || b instanceof BedBlock) {
                m |= EFF_FALL_RESET;
            }
            if (b instanceof TntBlock || b instanceof RespawnAnchorBlock || b instanceof BedBlock) {
                m |= EFF_EXPLOSIVE_END;
            }
            if (b instanceof CraftingTableBlock) m |= EFF_STATION_CRAFT;
            if (b instanceof FurnaceBlock || b instanceof BlastFurnaceBlock || b instanceof SmokerBlock || b instanceof CampfireBlock) {
                m |= EFF_STATION_SMELT;
            }
            if (b instanceof BrewingStandBlock) m |= EFF_STATION_BREW;
            if (st.isSolid() && !st.isAir()) m |= EFF_SOLID_BLOCK;
        }

        // Exact physics hooks for non-BlockItem / special items (derived from Mojang's item identity)
        switch (name) {
            case "minecraft:water_bucket" -> m |= EFF_FLUID_WATER | EFF_FALL_RESET;
            case "minecraft:lava_bucket" -> m |= EFF_FLUID_LAVA;
            case "minecraft:powder_snow_bucket" -> m |= EFF_FLUID_SNOW | EFF_FALL_RESET;
            case "minecraft:ender_pearl" -> m |= EFF_PEARL_WORMHOLE | EFF_FALL_RESET;
            case "minecraft:ender_eye" -> m |= EFF_EYE_LOCATOR;
            case "minecraft:snowball", "minecraft:egg", "minecraft:wind_charge", "minecraft:bow", "minecraft:crossbow", "minecraft:trident" ->
                m |= EFF_RANGED_IMPULSE;
            case "minecraft:end_crystal" -> m |= EFF_EXPLOSIVE_END;
            case "minecraft:obsidian" -> m |= EFF_PORTAL_FRAME;
            case "minecraft:flint_and_steel", "minecraft:fire_charge" -> m |= EFF_PORTAL_IGNITE;
            case "minecraft:shears" -> m |= EFF_TOOL_SHEARS;
            default -> {}
        }
        return m;
    }

    private void applyTagEffects() {
        markTag("minecraft:boats", EFF_BOAT_SURFACE | EFF_FALL_RESET);
        markTag("minecraft:chest_boats", EFF_BOAT_SURFACE | EFF_FALL_RESET);
        markTag("minecraft:beds", EFF_EXPLOSIVE_END | EFF_FALL_RESET);
        markTag("minecraft:slabs", EFF_STEP_SLICE);
        markTag("minecraft:stairs", EFF_STEP_SLICE);
        markTag("minecraft:wool_carpets", EFF_STEP_SLICE);
        markTag("minecraft:pickaxes", EFF_TOOL_PICK);
        markTag("minecraft:axes", EFF_TOOL_AXE | EFF_WEAPON);
        markTag("minecraft:shovels", EFF_TOOL_SHOVEL);
        markTag("minecraft:swords", EFF_WEAPON);
    }

    private Set<String> resolveBlockTag(String tagName, Set<String> visiting) {
        Set<String> cached = resolvedBlockTags.get(tagName);
        if (cached != null) return cached;
        if (!visiting.add(tagName)) return Set.of();
        Set<String> out = new TreeSet<>();
        JsonObject obj = rawBlockTags.get(tagName);
        if (obj != null && obj.has("values")) {
            for (JsonElement el : obj.getAsJsonArray("values")) {
                String v = el.isJsonPrimitive() ? el.getAsString()
                    : (el.isJsonObject() && el.getAsJsonObject().has("id") ? el.getAsJsonObject().get("id").getAsString() : "");
                if (v.isEmpty()) continue;
                if (v.startsWith("#")) {
                    out.addAll(resolveBlockTag(normId(v.substring(1)), visiting));
                } else {
                    out.add(normId(v));
                }
            }
        }
        visiting.remove(tagName);
        resolvedBlockTags.put(tagName, out);
        return out;
    }

    private void addPickaxeTierTags() {
        Set<String> needsStone = resolvedBlockTags.getOrDefault("minecraft:needs_stone_tool", Set.of());
        Set<String> needsIron = resolvedBlockTags.getOrDefault("minecraft:needs_iron_tool", Set.of());
        Set<String> needsDiamond = resolvedBlockTags.getOrDefault("minecraft:needs_diamond_tool", Set.of());
        Set<String> stoneSamples = pickFirst(needsStone);
        Set<String> ironSamples = pickFirst(needsIron);
        Set<String> diamondSamples = pickFirst(needsDiamond);

        @SuppressWarnings("unchecked")
        Set<Integer>[] tierSets = new Set[]{new TreeSet<>(), new TreeSet<>(), new TreeSet<>(), new TreeSet<>()};

        for (var entry : baseComponents.entrySet()) {
            String itemName = entry.getKey();
            Tool tool = entry.getValue().get(DataComponents.TOOL);
            if (tool == null) continue;

            boolean isPickaxe = false;
            Set<String> blocked = new HashSet<>();
            for (Tool.Rule rule : tool.rules()) {
                var keyOpt = rule.blocks().unwrapKey();
                if (keyOpt.isPresent()) {
                    String bTag = keyOpt.get().location().toString();
                    if (bTag.equals("minecraft:mineable/pickaxe") && rule.correctForDrops().orElse(false)) {
                        isPickaxe = true;
                    }
                    if (rule.correctForDrops().isPresent() && !rule.correctForDrops().get()) {
                        blocked.addAll(resolvedBlockTags.getOrDefault(bTag, Set.of()));
                    }
                }
            }
            if (!isPickaxe) continue;

            int tier = 1;
            if (Collections.disjoint(blocked, stoneSamples)) tier = 2;
            if (tier >= 2 && Collections.disjoint(blocked, ironSamples)) tier = 3;
            if (tier >= 3 && Collections.disjoint(blocked, diamondSamples)) tier = 4;

            Integer nid = baseNameToId.get(itemName);
            if (nid != null) {
                for (int t = 1; t <= tier; t++) {
                    tierSets[t - 1].add(nid);
                }
            }
        }

        for (int t = 1; t <= 4; t++) {
            String tname = "hyper:pickaxe_tier_" + t;
            tagNameToId.put(tname, tagNameToId.size());
            resolvedTags.put(tname, tierSets[t - 1]);
        }
    }

    private static Set<String> pickFirst(Set<String> s) {
        if (s.isEmpty()) return Set.of();
        return Set.of(s.iterator().next());
    }

    private List<String> extractMiningRows() {
        Set<String> minePick = resolvedBlockTags.getOrDefault("minecraft:mineable/pickaxe", Set.of());
        Set<String> mineAxe = resolvedBlockTags.getOrDefault("minecraft:mineable/axe", Set.of());
        Set<String> mineShovel = resolvedBlockTags.getOrDefault("minecraft:mineable/shovel", Set.of());
        Set<String> mineHoe = resolvedBlockTags.getOrDefault("minecraft:mineable/hoe", Set.of());
        Set<String> needsStone = resolvedBlockTags.getOrDefault("minecraft:needs_stone_tool", Set.of());
        Set<String> needsIron = resolvedBlockTags.getOrDefault("minecraft:needs_iron_tool", Set.of());
        Set<String> needsDiamond = resolvedBlockTags.getOrDefault("minecraft:needs_diamond_tool", Set.of());

        List<String> sortedBlocks = new ArrayList<>();
        for (var id : BuiltInRegistries.BLOCK.keySet()) {
            sortedBlocks.add(id.toString());
        }
        Collections.sort(sortedBlocks);

        List<String> rows = new ArrayList<>();
        for (String blockName : sortedBlocks) {
            Block b = BuiltInRegistries.BLOCK.getValue(Identifier.parse(blockName));
            if (b == null) continue;
            float destroyTime = b.defaultDestroyTime();
            if (destroyTime < 0.0f || Float.isNaN(destroyTime) || Float.isInfinite(destroyTime)) continue;

            BlockState st = b.defaultBlockState();
            boolean reqTool = st.requiresCorrectToolForDrops();
            String toolKind = "None";
            if (minePick.contains(blockName)) toolKind = "Pickaxe";
            else if (mineAxe.contains(blockName)) toolKind = "Axe";
            else if (mineShovel.contains(blockName)) toolKind = "Shovel";
            else if (mineHoe.contains(blockName)) toolKind = "Hoe";

            int minTier = 0;
            if (needsDiamond.contains(blockName)) minTier = 4;
            else if (needsIron.contains(blockName)) minTier = 3;
            else if (needsStone.contains(blockName)) minTier = 2;
            else if (reqTool) minTier = 1;

            String shortRel = blockName.startsWith("minecraft:") ? blockName.substring(10) : blockName;
            String lootKey = "minecraft:blocks/" + shortRel;
            List<String> drops = blockLootNonSilkDrops.get(lootKey);
            if (drops == null || drops.isEmpty()) continue;

            int hardnessMilli = Math.round(destroyTime * 1000.0f);
            int ticksHand = reqTool ? 0 : Math.max(1, (int) Math.ceil(destroyTime * 30.0));
            double minSpeed = switch (minTier) {
                case 0 -> 1.0;
                case 1 -> 2.0; // wooden
                case 2 -> 4.0; // stone
                case 3 -> 6.0; // iron
                default -> 8.0; // diamond
            };
            int ticksTier = Math.max(1, (int) Math.ceil((destroyTime * 30.0) / minSpeed));

            Set<String> seenDrops = new LinkedHashSet<>(drops);
            for (String dropItem : seenDrops) {
                if (!baseNameToId.containsKey(dropItem)) continue;
                rows.add(blockName + "\t" + dropItem + "\t" + hardnessMilli + "\t" +
                    (reqTool ? "1" : "0") + "\t" + toolKind + "\t" + minTier + "\t" +
                    ticksHand + "\t" + ticksTier);
            }
        }
        return rows;
    }

    private void markTag(String tagName, long mask) {
        Set<Integer> ids = resolvedTags.get(tagName);
        if (ids == null) return;
        for (int id : ids) items.get(id).effectMask |= mask;
    }

    @SuppressWarnings("unchecked")
    private void extractFuels(HolderLookup.Provider provider) throws Exception {
        // Check 26.3 DataComponents.COOKING_FUEL first via reflection
        try {
            Field f = DataComponents.class.getField("COOKING_FUEL");
            Object compType = f.get(null);
            for (var entry : baseComponents.entrySet()) {
                Object cf = entry.getValue().get((net.minecraft.core.component.DataComponentType) compType);
                if (cf != null) {
                    Method m = cf.getClass().getMethod("burnTime");
                    Object ri = m.invoke(cf);
                    int ticks = resolveResolvableInt(ri);
                    if (ticks > 0) fuels.put(entry.getKey(), ticks);
                }
            }
            if (!fuels.isEmpty()) return;
        } catch (NoSuchFieldException ignored) {
            // 26.2 path below
        }

        // 26.2: net.minecraft.world.level.block.entity.FuelValues.vanillaBurnTimes(Provider, FeatureFlagSet)
        Class<?> fvCls = Class.forName("net.minecraft.world.level.block.entity.FuelValues");
        HolderLookup.RegistryLookup<Item> origLookup = provider.lookupOrThrow(net.minecraft.core.registries.Registries.ITEM);
        HolderLookup.RegistryLookup<Item> taggedLookup = (HolderLookup.RegistryLookup<Item>) Proxy.newProxyInstance(
            ExtractHyper.class.getClassLoader(),
            new Class<?>[]{HolderLookup.RegistryLookup.class},
            (proxy, method, args) -> {
                if (method.getName().equals("get") && args != null && args.length == 1 && args[0] instanceof TagKey<?> tk) {
                    String tagName = tk.location().toString();
                    Set<Integer> ids = resolvedTags.get(tagName);
                    if (ids == null) return Optional.empty();
                    List<net.minecraft.core.Holder<Item>> holders = new ArrayList<>();
                    for (int nid : ids) {
                        Item it = baseItems.get(items.get(nid).name);
                        if (it != null) holders.add(it.builtInRegistryHolder());
                    }
                    Constructor<net.minecraft.core.HolderSet.Named> ctor =
                        net.minecraft.core.HolderSet.Named.class.getDeclaredConstructor(
                            net.minecraft.core.HolderOwner.class, TagKey.class);
                    ctor.setAccessible(true);
                    @SuppressWarnings("unchecked")
                    net.minecraft.core.HolderSet.Named<Item> named = ctor.newInstance(origLookup, (TagKey<Item>) tk);
                    Method bindM = net.minecraft.core.HolderSet.Named.class.getDeclaredMethod("bind", List.class);
                    bindM.setAccessible(true);
                    bindM.invoke(named, holders);
                    return Optional.of(named);
                }
                try {
                    return method.invoke(origLookup, args);
                } catch (InvocationTargetException ite) {
                    throw ite.getCause();
                }
            });
        HolderLookup.Provider taggedProvider = (HolderLookup.Provider) Proxy.newProxyInstance(
            ExtractHyper.class.getClassLoader(),
            new Class<?>[]{HolderLookup.Provider.class},
            (proxy, method, args) -> {
                if (method.getName().equals("lookupOrThrow") && args != null && args.length == 1
                    && args[0].equals(net.minecraft.core.registries.Registries.ITEM)) {
                    return taggedLookup;
                }
                if (method.getName().equals("lookup") && args != null && args.length == 1
                    && args[0].equals(net.minecraft.core.registries.Registries.ITEM)) {
                    return Optional.of(taggedLookup);
                }
                try {
                    return method.invoke(provider, args);
                } catch (InvocationTargetException ite) {
                    throw ite.getCause();
                }
            });
        Method m = fvCls.getMethod("vanillaBurnTimes", HolderLookup.Provider.class, net.minecraft.world.flag.FeatureFlagSet.class);
        Object fv = m.invoke(null, taggedProvider, FeatureFlags.VANILLA_SET);
        Field valuesField = fvCls.getDeclaredField("values");
        valuesField.setAccessible(true);
        Map<Item, Integer> map = (Map<Item, Integer>) valuesField.get(fv);
        Set<Integer> nonFlammable = resolvedTags.getOrDefault("minecraft:non_flammable_wood", Set.of());
        for (var e : map.entrySet()) {
            Identifier key = BuiltInRegistries.ITEM.getKey(e.getKey());
            if (key != null && e.getValue() > 0) {
                Integer nid = baseNameToId.get(key.toString());
                if (nid != null && nonFlammable.contains(nid)) continue;
                fuels.put(key.toString(), e.getValue());
            }
        }
    }

    private int resolveResolvableInt(Object ri) throws Exception {
        String cls = ri.getClass().getName();
        if (cls.endsWith("$Constant")) {
            return (int) ri.getClass().getMethod("value").invoke(ri);
        }
        if (cls.endsWith("$Reference")) {
            Object rk = ri.getClass().getMethod("key").invoke(ri);
            Object ident = rk.getClass().getMethod("identifier").invoke(rk);
            String key = ident.toString();
            JsonElement el = contextIntProviders.get(key);
            if (el != null && el.isJsonObject()) {
                JsonObject obj = el.getAsJsonObject();
                if (obj.has("left") && obj.get("left").isJsonPrimitive()) {
                    return obj.get("left").getAsInt();
                }
            } else if (el != null && el.isJsonPrimitive()) {
                return el.getAsInt();
            }
        }
        return 0;
    }

    private String parseRecipe(int edgeId, String name, JsonObject obj) {
        String type = normId(obj.get("type").getAsString());
        try {
            return switch (type) {
                case "minecraft:crafting_shaped" -> parseShapedRecipe(edgeId, name, type, obj);
                case "minecraft:crafting_shapeless" -> parseShapelessRecipe(edgeId, name, type, obj);
                case "minecraft:smelting" -> parseCookingRecipe(edgeId, name, type, "Furnace", 200, obj);
                case "minecraft:blasting" -> parseCookingRecipe(edgeId, name, type, "BlastFurnace", 100, obj);
                case "minecraft:smoking" -> parseCookingRecipe(edgeId, name, type, "Smoker", 100, obj);
                case "minecraft:campfire_cooking" -> parseCookingRecipe(edgeId, name, type, "Campfire", 600, obj);
                case "minecraft:stonecutting" -> parseCookingRecipe(edgeId, name, type, "Stonecutter", 1, obj);
                case "minecraft:smithing_transform" -> parseSmithingTransform(edgeId, name, type, obj);
                case "minecraft:smithing_trim" -> parseSmithingTrim(edgeId, name, type, obj);
                case "minecraft:brewing" -> parseBrewingRecipe(edgeId, name, type, obj);
                case "minecraft:crafting_transmute" -> parseTransmuteRecipe(edgeId, name, type, obj);
                default -> rowRecipe(edgeId, name, type, "None", 0, "-", "-", "Refused", "unmodeled_recipe_type:" + type);
            };
        } catch (RefusalException r) {
            return rowRecipe(edgeId, name, type, "None", 0, "-", "-", "Refused", r.getMessage());
        }
    }

    private String parseShapedRecipe(int edgeId, String name, String type, JsonObject obj) {
        JsonArray pattern = obj.getAsJsonArray("pattern");
        int h = pattern.size();
        int w = 0;
        Map<Character, Integer> keyCounts = new LinkedHashMap<>();
        for (JsonElement rowEl : pattern) {
            String line = rowEl.getAsString();
            if (line.length() > w) w = line.length();
            for (int i = 0; i < line.length(); i++) {
                char c = line.charAt(i);
                if (c != ' ') keyCounts.merge(c, 1, Integer::sum);
            }
        }
        String station = (w <= 2 && h <= 2) ? "Hand2x2" : "CraftingTable";
        JsonObject keyObj = obj.getAsJsonObject("key");
        Map<String, Integer> inputs = new LinkedHashMap<>();
        for (var kc : keyCounts.entrySet()) {
            String k = String.valueOf(kc.getKey());
            if (!keyObj.has(k)) throw new RefusalException("missing_shaped_key:" + k);
            String ref = parseIngredient(keyObj.get(k));
            inputs.merge(ref, kc.getValue(), Integer::sum);
        }
        String out = parseResultStack(obj.getAsJsonObject("result"));
        return rowRecipe(edgeId, name, type, station, 1, formatSpec(inputs), out, "Found", "-");
    }

    private String parseShapelessRecipe(int edgeId, String name, String type, JsonObject obj) {
        JsonArray ing = obj.getAsJsonArray("ingredients");
        String station = ing.size() <= 4 ? "Hand2x2" : "CraftingTable";
        Map<String, Integer> inputs = new LinkedHashMap<>();
        for (JsonElement el : ing) {
            inputs.merge(parseIngredient(el), 1, Integer::sum);
        }
        String out = parseResultStack(obj.getAsJsonObject("result"));
        return rowRecipe(edgeId, name, type, station, 1, formatSpec(inputs), out, "Found", "-");
    }

    private String parseCookingRecipe(int edgeId, String name, String type, String station, int defTicks, JsonObject obj) {
        int ticks = obj.has("cookingtime") ? obj.get("cookingtime").getAsInt() : defTicks;
        String in = parseIngredient(obj.get("ingredient"));
        String out = parseResultStack(obj.getAsJsonObject("result"));
        return rowRecipe(edgeId, name, type, station, ticks, in + ":1", out, "Found", "-");
    }

    private String parseSmithingTransform(int edgeId, String name, String type, JsonObject obj) {
        Map<String, Integer> inputs = new LinkedHashMap<>();
        if (obj.has("template")) inputs.merge(parseIngredient(obj.get("template")), 1, Integer::sum);
        if (obj.has("base")) inputs.merge(parseIngredient(obj.get("base")), 1, Integer::sum);
        if (obj.has("addition")) inputs.merge(parseIngredient(obj.get("addition")), 1, Integer::sum);
        String out = parseResultStack(obj.getAsJsonObject("result"));
        return rowRecipe(edgeId, name, type, "SmithingTable", 1, formatSpec(inputs), out, "Found", "-");
    }

    private String parseSmithingTrim(int edgeId, String name, String type, JsonObject obj) {
        // Trims consume template + addition while keeping base armor; treat as Refused for now or preserve base
        return rowRecipe(edgeId, name, type, "SmithingTable", 1, "-", "-", "Refused", "cosmetic_trim_component_mutation");
    }

    private String parseBrewingRecipe(int edgeId, String name, String type, JsonObject obj) {
        String inRef = parseBrewSlot(obj.getAsJsonObject("input"));
        String reagentRef = parseBrewSlot(obj.getAsJsonObject("reagent"));
        String outRef = parseBrewOutput(obj.getAsJsonObject("output"));
        Map<String, Integer> inputs = new LinkedHashMap<>();
        inputs.put(inRef, 1);
        inputs.merge(reagentRef, 1, Integer::sum);
        return rowRecipe(edgeId, name, type, "BrewingStand", 400, formatSpec(inputs), outRef + ":1", "Found", "-");
    }

    private String parseBrewSlot(JsonObject slot) {
        String itemName = normId(slot.get("item").getAsString());
        if (slot.has("potion_contents")) {
            JsonObject pc = slot.getAsJsonObject("potion_contents");
            if (pc.has("potions") && pc.get("potions").isJsonPrimitive()) {
                String p = normId(pc.get("potions").getAsString());
                internNode(itemName, "potion=" + p);
                return "item:" + itemName + "[potion=" + p + "]";
            }
            if (pc.has("potion") && pc.get("potion").isJsonPrimitive()) {
                String p = normId(pc.get("potion").getAsString());
                internNode(itemName, "potion=" + p);
                return "item:" + itemName + "[potion=" + p + "]";
            }
            throw new RefusalException("complex_potion_predicate");
        }
        return "item:" + itemName;
    }

    private String parseBrewOutput(JsonObject out) {
        String itemName = normId(out.get("id").getAsString());
        if (out.has("components")) {
            JsonObject comps = out.getAsJsonObject("components");
            if (comps.has("minecraft:potion_contents")) {
                JsonObject pc = comps.getAsJsonObject("minecraft:potion_contents");
                if (pc.has("potion") && pc.get("potion").isJsonPrimitive()) {
                    String p = normId(pc.get("potion").getAsString());
                    internNode(itemName, "potion=" + p);
                    return "item:" + itemName + "[potion=" + p + "]";
                }
            }
        }
        return "item:" + itemName;
    }

    private String parseTransmuteRecipe(int edgeId, String name, String type, JsonObject obj) {
        JsonElement resEl = obj.get("result");
        if (resEl == null || (resEl.isJsonObject() && !resEl.getAsJsonObject().has("id"))) {
            return rowRecipe(edgeId, name, type, "Hand2x2", 1, "-", "-", "Refused", "transmute_dynamic_result");
        }
        Map<String, Integer> inputs = new LinkedHashMap<>();
        inputs.merge(parseIngredient(obj.get("input")), 1, Integer::sum);
        inputs.merge(parseIngredient(obj.get("material")), 1, Integer::sum);
        String out = parseResultEl(resEl);
        return rowRecipe(edgeId, name, type, "Hand2x2", 1, formatSpec(inputs), out, "Found", "-");
    }

    private String parseResultEl(JsonElement el) {
        if (el == null) throw new RefusalException("null_result");
        if (el.isJsonPrimitive()) {
            String id = normId(el.getAsString());
            if (!baseNameToId.containsKey(id)) throw new RefusalException("unknown_result:" + id);
            return "item:" + id + ":1";
        }
        if (el.isJsonObject()) return parseResultStack(el.getAsJsonObject());
        throw new RefusalException("unsupported_result_shape");
    }

    private String parseIngredient(JsonElement el) {
        if (el == null) throw new RefusalException("null_ingredient");
        if (el.isJsonPrimitive()) {
            String s = el.getAsString();
            if (s.startsWith("#")) {
                String t = normId(s.substring(1));
                if (!tagNameToId.containsKey(t)) throw new RefusalException("unknown_tag:" + t);
                return "tag:" + t;
            }
            String it = normId(s);
            if (!baseNameToId.containsKey(it)) throw new RefusalException("unknown_item:" + it);
            return "item:" + it;
        }
        if (el.isJsonArray()) {
            JsonArray arr = el.getAsJsonArray();
            if (arr.size() == 0) throw new RefusalException("empty_ingredient_array");
            if (arr.size() == 1) return parseIngredient(arr.get(0));
            // Multiple explicit items: register synthetic choice or refuse if mixed
            StringBuilder sb = new StringBuilder("alt:");
            for (int i = 0; i < arr.size(); i++) {
                if (i > 0) sb.append("|");
                String one = parseIngredient(arr.get(i));
                if (!one.startsWith("item:")) throw new RefusalException("nested_alt_ingredient");
                sb.append(one.substring(5));
            }
            return sb.toString();
        }
        if (el.isJsonObject()) {
            JsonObject o = el.getAsJsonObject();
            if (o.has("item")) return parseIngredient(o.get("item"));
            if (o.has("tag")) return parseIngredient(new JsonPrimitive("#" + o.get("tag").getAsString()));
        }
        throw new RefusalException("unsupported_ingredient_shape");
    }

    private String parseResultStack(JsonObject res) {
        String id = normId(res.get("id").getAsString());
        int count = res.has("count") ? res.get("count").getAsInt() : 1;
        String compTag = "-";
        if (res.has("components")) {
            JsonObject comps = res.getAsJsonObject("components");
            if (comps.has("minecraft:potion_contents")) {
                JsonObject pc = comps.getAsJsonObject("minecraft:potion_contents");
                if (pc.has("potion") && pc.get("potion").isJsonPrimitive()) {
                    compTag = "potion=" + normId(pc.get("potion").getAsString());
                }
            }
        }
        if (!compTag.equals("-")) {
            internNode(id, compTag);
            return "item:" + id + "[" + compTag + "]:" + count;
        }
        if (!baseNameToId.containsKey(id)) throw new RefusalException("unknown_result:" + id);
        return "item:" + id + ":" + count;
    }

    private String formatSpec(Map<String, Integer> map) {
        if (map.isEmpty()) return "-";
        StringBuilder sb = new StringBuilder();
        for (var e : map.entrySet()) {
            if (sb.length() > 0) sb.append(';');
            sb.append(e.getKey()).append(':').append(e.getValue());
        }
        return sb.toString();
    }

    private String rowRecipe(int edgeId, String name, String kind, String station, int ticks, String inputs, String outputs, String status, String refusal) {
        return edgeId + "\t" + name + "\t" + kind + "\t" + station + "\t" + ticks + "\t" + inputs + "\t" + outputs + "\t" + status + "\t" + refusal;
    }

    // ---- Loot tables ----
    private String parseLootTable(int edgeId, String sourceName, JsonObject obj) {
        String type = obj.has("type") ? normId(obj.get("type").getAsString()) : "minecraft:generic";
        if (!obj.has("pools")) {
            return edgeId + "\t" + type + "\t" + sourceName + "\t0\t-\tFound\t-";
        }
        try {
            int tableCond = 0;
            StringBuilder poolsSb = new StringBuilder();
            JsonArray pools = obj.getAsJsonArray("pools");
            for (int p = 0; p < pools.size(); p++) {
                JsonObject pool = pools.get(p).getAsJsonObject();
                int[] rolls = parseRange(pool.get("rolls"), 1, 1);
                int poolCond = parseConditions(pool);
                tableCond |= poolCond;
                List<String> flatEntries = new ArrayList<>();
                int totalWeight = 0;
                if (pool.has("entries")) {
                    for (JsonElement enEl : pool.getAsJsonArray("entries")) {
                        totalWeight += collectLootEntries(enEl.getAsJsonObject(), flatEntries, poolCond);
                    }
                }
                if (totalWeight <= 0) totalWeight = 1;
                if (p > 0) poolsSb.append('|');
                poolsSb.append(rolls[0]).append("..").append(rolls[1]).append('@').append(totalWeight).append('@');
                for (int i = 0; i < flatEntries.size(); i++) {
                    if (i > 0) poolsSb.append(';');
                    String fe = flatEntries.get(i);
                    poolsSb.append(fe);
                    if (sourceName.startsWith("minecraft:blocks/")) {
                        String[] ep = fe.split("@", 4);
                        if (ep.length == 4 && ep[1].startsWith("item:")) {
                            int econd = Integer.parseInt(ep[3], 16);
                            if ((econd & (COND_SILK_TOUCH | COND_SHEARS | COND_UNMODELED)) == 0) {
                                String dropName = ep[1].substring(5);
                                int br = dropName.indexOf('[');
                                if (br >= 0) dropName = dropName.substring(0, br);
                                blockLootNonSilkDrops
                                    .computeIfAbsent(sourceName, k -> new ArrayList<>())
                                    .add(dropName);
                            }
                        }
                    }
                }
            }
            String status = (tableCond & COND_UNMODELED) != 0 ? "Refused" : "Found";
            String refusal = (tableCond & COND_UNMODELED) != 0 ? "unmodeled_loot_condition" : "-";
            return edgeId + "\t" + type + "\t" + sourceName + "\t" + Integer.toHexString(tableCond) + "\t" +
                (poolsSb.length() == 0 ? "-" : poolsSb.toString()) + "\t" + status + "\t" + refusal;
        } catch (RefusalException r) {
            return edgeId + "\t" + type + "\t" + sourceName + "\t0\t-\tRefused\t" + r.getMessage();
        }
    }

    private int collectLootEntries(JsonObject entry, List<String> out, int inheritedCond) {
        String etype = normId(entry.get("type").getAsString());
        int cond = inheritedCond | parseConditions(entry);
        int weight = entry.has("weight") ? entry.get("weight").getAsInt() : 1;
        switch (etype) {
            case "minecraft:item" -> {
                JsonElement nEl = entry.get("name");
                if (nEl == null) throw new RefusalException("loot_item_missing_name");
                String name = normId(nEl.getAsString());
                String compTag = extractModifierComponent(entry);
                String nodeRef = compTag == null ? ("item:" + name) : ("item:" + name + "[" + compTag + "]");
                if (compTag != null) internNode(name, compTag);
                int[] countRange = extractCountRange(entry);
                out.add(weight + "@" + nodeRef + "@" + countRange[0] + ".." + countRange[1] + "@" + Integer.toHexString(cond));
                return weight;
            }
            case "minecraft:empty" -> {
                out.add(weight + "@empty@0..0@" + Integer.toHexString(cond));
                return weight;
            }
            case "minecraft:tag" -> {
                JsonElement tEl = entry.has("items") ? entry.get("items") : entry.get("name");
                if (tEl == null || !tEl.isJsonPrimitive()) throw new RefusalException("loot_tag_missing_ref");
                String raw = tEl.getAsString();
                if (raw.startsWith("#")) raw = raw.substring(1);
                String t = normId(raw);
                int[] countRange = extractCountRange(entry);
                out.add(weight + "@tag:" + t + "@" + countRange[0] + ".." + countRange[1] + "@" + Integer.toHexString(cond));
                return weight;
            }
            case "minecraft:dynamic" -> {
                String dyn = entry.has("name") ? entry.get("name").getAsString() : "dynamic";
                out.add(weight + "@dynamic:" + dyn + "@1..1@" + Integer.toHexString(cond | COND_UNMODELED));
                return weight;
            }
            case "minecraft:loot_table" -> {
                JsonElement v = entry.get("value");
                String sub = v != null && v.isJsonPrimitive() ? normId(v.getAsString()) : "inline";
                out.add(weight + "@table:" + sub + "@1..1@" + Integer.toHexString(cond));
                return weight;
            }
            case "minecraft:alternatives" -> {
                // Alternatives picks first passing child; keep children with conditional tags
                if (entry.has("children")) {
                    for (JsonElement ch : entry.getAsJsonArray("children")) {
                        collectLootEntries(ch.getAsJsonObject(), out, cond);
                    }
                }
                return weight;
            }
            case "minecraft:group", "minecraft:sequence" -> {
                int sum = 0;
                if (entry.has("children")) {
                    for (JsonElement ch : entry.getAsJsonArray("children")) {
                        sum += collectLootEntries(ch.getAsJsonObject(), out, cond);
                    }
                }
                return Math.max(sum, weight);
            }
            default -> throw new RefusalException("loot_entry:" + etype);
        }
    }

    private String extractModifierComponent(JsonObject entry) {
        for (String field : new String[]{"modifier", "modifiers", "functions"}) {
            if (!entry.has(field)) continue;
            JsonElement el = entry.get(field);
            List<JsonObject> list = asObjectList(el);
            for (JsonObject m : list) {
                String fn = modFnName(m);
                if (fn.equals("minecraft:set_potion") && m.has("id")) {
                    return "potion=" + normId(m.get("id").getAsString());
                }
            }
        }
        return null;
    }

    private int[] extractCountRange(JsonObject entry) {
        int min = 1, max = 1;
        for (String field : new String[]{"modifier", "modifiers", "functions"}) {
            if (!entry.has(field)) continue;
            for (JsonObject m : asObjectList(entry.get(field))) {
                String fn = modFnName(m);
                if (fn.equals("minecraft:set_count") && m.has("count")) {
                    boolean add = m.has("add") && m.get("add").getAsBoolean();
                    int[] r = parseRange(m.get("count"), 1, 1);
                    if (add) { min += r[0]; max += r[1]; } else { min = r[0]; max = r[1]; }
                }
            }
        }
        return new int[]{Math.max(0, min), Math.max(0, max)};
    }

    private String modFnName(JsonObject m) {
        if (m.has("type")) return normId(m.get("type").getAsString());
        if (m.has("function")) return normId(m.get("function").getAsString());
        return "";
    }

    private int parseConditions(JsonObject obj) {
        int mask = 0;
        for (String field : new String[]{"condition", "conditions"}) {
            if (!obj.has(field)) continue;
            JsonElement el = obj.get(field);
            if (el.isJsonPrimitive()) {
                mask |= classifyPredicateRef(normId(el.getAsString()));
            } else if (el.isJsonObject()) {
                mask |= classifyConditionObj(el.getAsJsonObject());
            } else if (el.isJsonArray()) {
                for (JsonElement sub : el.getAsJsonArray()) {
                    if (sub.isJsonPrimitive()) mask |= classifyPredicateRef(normId(sub.getAsString()));
                    else if (sub.isJsonObject()) mask |= classifyConditionObj(sub.getAsJsonObject());
                }
            }
        }
        return mask;
    }

    private int classifyPredicateRef(String ref) {
        if (ref.contains("silk_touch")) return COND_SILK_TOUCH;
        if (ref.contains("shear")) return COND_SHEARS;
        JsonObject p = predicates.get(ref);
        return p != null ? classifyConditionObj(p) : COND_UNMODELED;
    }

    private int classifyConditionObj(JsonObject c) {
        String t = c.has("condition") ? normId(c.get("condition").getAsString())
            : (c.has("type") ? normId(c.get("type").getAsString()) : "");
        return switch (t) {
            case "minecraft:killed_by_player" -> COND_KILLED_BY_PLAYER;
            case "minecraft:survives_explosion" -> COND_SURVIVES_EXPL;
            case "minecraft:random_chance", "minecraft:random_chance_with_enchanted_bonus" -> COND_RANDOM_CHANCE;
            case "minecraft:match_tool" -> {
                String txt = c.toString();
                if (txt.contains("silk_touch")) yield COND_SILK_TOUCH;
                if (txt.contains("shears")) yield COND_SHEARS;
                yield 0;
            }
            case "minecraft:inverted" -> {
                if (c.has("term")) {
                    int sub = c.get("term").isJsonPrimitive()
                        ? classifyPredicateRef(normId(c.get("term").getAsString()))
                        : classifyConditionObj(c.getAsJsonObject("term"));
                    yield (sub & COND_SILK_TOUCH) != 0 ? COND_NO_SILK_TOUCH : sub;
                }
                yield 0;
            }
            case "minecraft:any_of", "minecraft:all_of" -> {
                int m = 0;
                if (c.has("terms")) {
                    for (JsonElement sub : c.getAsJsonArray("terms")) {
                        if (sub.isJsonPrimitive()) m |= classifyPredicateRef(normId(sub.getAsString()));
                        else if (sub.isJsonObject()) m |= classifyConditionObj(sub.getAsJsonObject());
                    }
                }
                yield m;
            }
            case "minecraft:entity_properties", "minecraft:damage_source_properties",
                 "minecraft:block_state_property", "minecraft:table_bonus", "minecraft:location_check",
                 "minecraft:weather_check", "minecraft:time_check", "minecraft:value_check" -> COND_ENTITY_PROPS;
            default -> COND_UNMODELED;
        };
    }

    private int[] parseRange(JsonElement el, int defMin, int defMax) {
        if (el == null) return new int[]{defMin, defMax};
        if (el.isJsonPrimitive()) {
            int v = (int) Math.round(el.getAsDouble());
            return new int[]{v, v};
        }
        if (el.isJsonObject()) {
            JsonObject o = el.getAsJsonObject();
            String t = o.has("type") ? normId(o.get("type").getAsString()) : "minecraft:uniform";
            if (t.equals("minecraft:constant") && o.has("value")) {
                int v = (int) Math.round(o.get("value").getAsDouble());
                return new int[]{v, v};
            }
            if (t.equals("minecraft:uniform")) {
                int min = o.has("min") ? (int) Math.floor(o.get("min").getAsDouble()) : defMin;
                int max = o.has("max") ? (int) Math.ceil(o.get("max").getAsDouble()) : defMax;
                return new int[]{min, max};
            }
            if (t.equals("minecraft:binomial")) {
                int n = o.has("n") ? (int) Math.round(o.get("n").getAsDouble()) : 1;
                return new int[]{0, n};
            }
        }
        return new int[]{defMin, defMax};
    }

    // ---- Villager trades ----
    private String parseTrade(int edgeId, String rel, JsonObject obj, Map<String, int[]> tradeSetInfo) {
        String[] parts = rel.split("/");
        String prof = parts.length >= 1 ? parts[0] : "unknown";
        String level = parts.length >= 2 ? parts[1] : "1";
        try {
            StringBuilder wants = new StringBuilder();
            if (obj.has("wants")) {
                JsonObject w = obj.getAsJsonObject("wants");
                wants.append(parseTradeItem(w));
            }
            if (obj.has("additional_wants")) {
                wants.append(';').append(parseTradeItem(obj.getAsJsonObject("additional_wants")));
            }
            String gives = obj.has("gives") ? parseTradeItem(obj.getAsJsonObject("gives")) : "-";
            int maxUses = evalIntConst(obj.get("max_uses"), 12);
            int[] setMeta = tradeSetInfo.getOrDefault(prof + "/level_" + level, new int[]{2, 0});
            return edgeId + "\t" + prof + "\t" + level + "\t" + wants + "\t" + gives + "\t" + maxUses + "\t" + setMeta[0] + "\t" + setMeta[1] + "\tFound\t-";
        } catch (RefusalException r) {
            return edgeId + "\t" + prof + "\t" + level + "\t-\t-\t0\t0\t0\tRefused\t" + r.getMessage();
        }
    }

    private String parseTradeItem(JsonObject o) {
        JsonElement idEl = o.has("id") ? o.get("id") : o.get("item");
        if (idEl == null || !idEl.isJsonPrimitive()) throw new RefusalException("trade_missing_id");
        String id = normId(idEl.getAsString());
        if (!baseNameToId.containsKey(id)) throw new RefusalException("unknown_trade_item:" + id);
        int count = evalIntConst(o.get("count"), 1);
        return "item:" + id + ":" + count;
    }

    private int evalIntConst(JsonElement el, int def) {
        if (el == null) return def;
        if (el.isJsonPrimitive()) return el.getAsInt();
        if (el.isJsonObject()) {
            JsonObject o = el.getAsJsonObject();
            if (o.has("value")) return o.get("value").getAsInt();
            if (o.has("min")) return o.get("min").getAsInt();
        }
        return def;
    }

    private static List<JsonObject> asObjectList(JsonElement el) {
        List<JsonObject> out = new ArrayList<>();
        if (el.isJsonObject()) out.add(el.getAsJsonObject());
        else if (el.isJsonArray()) {
            for (JsonElement sub : el.getAsJsonArray()) if (sub.isJsonObject()) out.add(sub.getAsJsonObject());
        }
        return out;
    }

    private static String normId(String s) {
        return s.contains(":") ? s : "minecraft:" + s;
    }

    private static JsonObject parseJsonObject(ZipFile zip, ZipEntry e) throws IOException {
        try (Reader r = new InputStreamReader(zip.getInputStream(e), StandardCharsets.UTF_8)) {
            return JsonParser.parseReader(r).getAsJsonObject();
        }
    }

    private static JsonElement parseJsonElement(ZipFile zip, ZipEntry e) throws IOException {
        try (Reader r = new InputStreamReader(zip.getInputStream(e), StandardCharsets.UTF_8)) {
            return JsonParser.parseReader(r);
        }
    }

    private void writeItems(Path p) throws IOException {
        try (BufferedWriter w = Files.newBufferedWriter(p, StandardCharsets.UTF_8)) {
            w.write("node_id\titem_name\tcomponent_tag\tbase_item_id\tmax_stack\tfood_nutrition\tfood_sat_milli\teffect_mask_hex\n");
            for (ItemRow r : items) {
                w.write(r.nodeId + "\t" + r.name + "\t" + r.componentTag + "\t" + r.baseItemId + "\t" +
                    r.maxStack + "\t" + r.foodNutrition + "\t" + r.foodSatMilli + "\t" + Long.toHexString(r.effectMask) + "\n");
            }
        }
    }

    private void writeTags(Path p) throws IOException {
        try (BufferedWriter w = Files.newBufferedWriter(p, StandardCharsets.UTF_8)) {
            w.write("tag_id\ttag_name\titem_ids\n");
            int tid = 0;
            for (var e : resolvedTags.entrySet()) {
                String csv = e.getValue().isEmpty() ? "-" : e.getValue().stream().map(String::valueOf).collect(java.util.stream.Collectors.joining(","));
                w.write((tid++) + "\t" + e.getKey() + "\t" + csv + "\n");
            }
        }
    }

    private void writeFuels(Path p) throws IOException {
        try (BufferedWriter w = Files.newBufferedWriter(p, StandardCharsets.UTF_8)) {
            w.write("item_name\tburn_ticks\n");
            for (var e : fuels.entrySet()) {
                w.write(e.getKey() + "\t" + e.getValue() + "\n");
            }
        }
    }

    private static void writeLines(Path p, String header, List<String> rows) throws IOException {
        try (BufferedWriter w = Files.newBufferedWriter(p, StandardCharsets.UTF_8)) {
            w.write(header + "\n");
            for (String r : rows) w.write(r + "\n");
        }
    }
}
