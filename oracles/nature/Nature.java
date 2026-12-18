import java.io.*;
import java.lang.invoke.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.function.BooleanSupplier;

import com.mojang.authlib.GameProfile;
import io.netty.channel.embedded.EmbeddedChannel;
import net.minecraft.SharedConstants;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.gametest.framework.GameTestServer;
import net.minecraft.nbt.ByteArrayTag;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.IntArrayTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.LongArrayTag;
import net.minecraft.nbt.NumericTag;
import net.minecraft.nbt.StringTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.level.TicketType;
import net.minecraft.server.network.CommonListenerCookie;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.util.ProblemReporter;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Input;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.BlockEventData;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.dimension.end.EnderDragonFight;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.storage.LevelStorageSource;
import net.minecraft.world.level.storage.TagValueOutput;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;

/**
 * Nature: the 26.2 server runs one scenario and prints what it saw, tick by tick.
 *
 * The real {@code GameTestServer} (flat world, seed 0) is driven in lockstep on this thread:
 * {@code MinecraftServer.tickServer} is called directly, so nothing runs between our reads.
 * A scenario is plain text (see {@code oracles/nature/README.md}); the trace is the judge's input.
 * Many scenarios run in one JVM: they share a pool of regions, each loaded and ticking from boot and
 * left flat after every scenario, so a scenario costs its ticks and never a region's generation.
 */
public class Nature {
  static MinecraftServer server;
  static ServerLevel level;
  static MethodHandle tick, pump;
  static long stepNanos, steps;

  /**
   * The pool: a scenario always lands in region {@code hash(file name) % POOL}, whose origin is the
   * grid slot the pool replaced, so its coordinates do not depend on what ran before it. The regions
   * are ticked from boot; only what a scenario wrote is put back.
   */
  static final int POOL = 16, STRIDE = 2048;
  /** How far past its traced box a scenario may write: a flow runs 7 cells, a blast reaches 8. */
  static final int RIM = 16;

  public static void main(String[] args) throws Throwable {
    if (args.length < 2) { System.err.println("usage: Nature <world-dir> <scenario>... (trace to stdout)"); System.exit(2); }
    // An arena scenario runs the End's own fight, which is saved data over a worldgen island: no jar path resets
    // either, so each arena scenario gets a server and a world of its own (README, "The End's arena").
    if (args.length > 2) {
      List<String> arenas = new ArrayList<>(), rest = new ArrayList<>();
      for (int i = 1; i < args.length; i++) (Scenario.of(Paths.get(args[i]), 0).arena ? arenas : rest).add(args[i]);
      for (String a : arenas) ownServer(Paths.get(args[0]), a);
      if (!rest.isEmpty()) runAll(Paths.get(args[0]), rest.toArray(new String[0]));
      return;
    }
    runAll(Paths.get(args[0]), Arrays.copyOfRange(args, 1, args.length));
  }

  /** One arena scenario, one server, one fresh world: its trace joins the same stdout after the rest. */
  static void ownServer(Path worldDir, String scenario) throws Exception {
    Path world = worldDir.resolveSibling(worldDir.getFileName() + "-arena");
    deleteTree(world);
    String java = Paths.get(System.getProperty("java.home"), "bin", "java").toString();
    ProcessBuilder pb = new ProcessBuilder(java, "-Xss4m", "-cp", System.getProperty("java.class.path"), "Nature",
        world.toString(), scenario);
    pb.redirectOutput(ProcessBuilder.Redirect.INHERIT).redirectError(ProcessBuilder.Redirect.INHERIT);
    int rc = pb.start().waitFor();
    deleteTree(world);
    if (rc != 0) throw new IllegalStateException("the arena server for " + scenario + " exited " + rc);
  }

  static void deleteTree(Path p) throws IOException {
    if (!Files.exists(p)) return;
    try (var walk = Files.walk(p)) {
      walk.sorted(Comparator.reverseOrder()).forEach(f -> {
        try { Files.delete(f); } catch (IOException e) { throw new UncheckedIOException(e); }
      });
    }
  }

  static void runAll(Path dir, String[] scenarios) throws Throwable {
    PrintStream realOut = System.out;
    System.setOut(System.err); // the server logs to stdout; the trace owns the real one
    SharedConstants.tryDetectVersion();
    Bootstrap.bootStrap();
    Bootstrap.validate();
    var access = LevelStorageSource.createDefault(dir).createAccess("nature");
    PackRepository packs = ServerPacksSource.createPackRepository(access);
    server = GameTestServer.create(Thread.currentThread(), access, packs, Optional.empty(), false, 0);
    var init = MinecraftServer.class.getDeclaredMethod("initServer");
    init.setAccessible(true);
    init.invoke(server);
    tick = MethodHandles.privateLookupIn(GameTestServer.class, MethodHandles.lookup())
        .findSpecial(MinecraftServer.class, "tickServer",
            MethodType.methodType(void.class, BooleanSupplier.class), GameTestServer.class);
    pump = MethodHandles.privateLookupIn(net.minecraft.util.thread.BlockableEventLoop.class, MethodHandles.lookup())
        .findVirtual(net.minecraft.util.thread.BlockableEventLoop.class, "runAllTasks", MethodType.methodType(void.class));
    level = server.overworld();
    for (String rule : new String[] {"advance_time false", "advance_weather false", "spawn_mobs false",
        "spawn_patrols false", "spawn_phantoms false", "spawn_wandering_traders false", "spawn_wardens false",
        "random_tick_speed 0"}) {
      command("gamerule " + rule);
    }
    PrintStream out = new PrintStream(new BufferedOutputStream(new FileOutputStream(FileDescriptor.out)), false, "UTF-8");
    List<Scenario> all = new ArrayList<>();
    for (int i = 0; i < scenarios.length; i++) all.add(Scenario.of(Paths.get(scenarios[i]), i));
    Pool pool = new Pool(all); // every region and every area is known before one scenario runs
    pool.load();
    for (Scenario s : all) {
      try {
        s.run(out);
      } catch (Throwable e) {
        out.println("X " + s.file.getFileName() + " " + e.toString().replace('\n', ' '));
        level = server.overworld();
        clear();
      } finally {
        if (s.pooled) pool.restore(s.region); // flat again, so the next scenario to land here starts where a fresh one would
      }
      out.flush();
    }
    System.err.printf("NATURE steps=%d mean_step_us=%.1f%n", steps, stepNanos / 1e3 / Math.max(1, steps));
    out.close();
    realOut.flush();
    Runtime.getRuntime().halt(0); // the server's own threads would keep the JVM alive
  }

  /** Every entity gone, so the next scenario starts empty. The lookup cannot be walked while it changes. */
  static void clear() {
    List<Entity> all = new ArrayList<>();
    for (Entity e : level.getAllEntities()) if (e != null) all.add(e);
    for (Entity e : all) e.discard();
  }

  static void command(String c) {
    server.getCommands().performPrefixedCommand(server.createCommandSourceStack().withSuppressedOutput(), c);
  }

  /**
   * The fight a fresh world starts with: the jar's own {@code createDefault} (no dragon seen, no exit portal)
   * opened at the world origin, its gateways shuffled from the scenario's seed, its boss bar's id drawn from
   * the level's random — which the scenario just seeded, so two runs hold the same fight.
   */
  static void freshFight(long seed) {
    EnderDragonFight fight = EnderDragonFight.createDefault();
    fight.init(level, seed, BlockPos.ZERO);
    level.setDragonFight(fight);
  }

  /**
   * A player in the arena, made the way the game-test framework makes its mock players (a {@code ServerPlayer}
   * over an {@code EmbeddedChannel}, placed by {@code PlayerList.placeNewPlayer}), then stood on the island:
   * the fight ticks only while a player is within 192 blocks of its origin.
   */
  /**
   * A server player in `level`, by the route the 26.2 game-test makes its own mock player
   * (`GameTestHelper.makeMockServerPlayerInLevel`): a profile, an initial cookie, an in-memory connection
   * (no socket, no threads), and `PlayerList.placeNewPlayer`. The game-test's subclass only overrides
   * `gameMode()` to CREATIVE; a scenario's player is survival, so there is none. The identity is fixed,
   * not random, so two runs of one scenario are the same run. One mechanism for the `player` op and the
   * arena's own player.
   */
  static ServerPlayer login() {
    GameProfile profile = new GameProfile(
        UUID.nameUUIDFromBytes("nature-player".getBytes(StandardCharsets.UTF_8)), "nature-player");
    CommonListenerCookie cookie = CommonListenerCookie.createInitial(profile, false);
    ServerPlayer player = new ServerPlayer(server, level, profile, cookie.clientInformation());
    Connection connection = new Connection(PacketFlow.SERVERBOUND);
    new EmbeddedChannel(connection);
    server.getPlayerList().placeNewPlayer(connection, player, cookie);
    if (player.gameMode() != GameType.SURVIVAL) player.setGameMode(GameType.SURVIVAL);
    return player;
  }

  /**
   * A player in the arena, made by the one path above, then stood on the island: the fight ticks only
   * while a player is within 192 blocks of its origin. The client's load acknowledgement is not handed
   * here, so the player stays out of the fight's damage, which is the fight's trace and not the player's.
   */
  static void arenaPlayer(int x, int z) {
    ServerPlayer player = login();
    BlockPos top = level.getHeightmapPos(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, new BlockPos(x, level.getMinY(), z));
    player.teleportTo(x + 0.5, top.getY(), z + 0.5);
  }

  static void step() throws Throwable {
    long t0 = System.nanoTime();
    tick.invoke(server, (BooleanSupplier) () -> false);
    stepNanos += System.nanoTime() - t0; steps++;
    pump.invoke(server); // what the server loop does between ticks
    while (level != null && level.getChunkSource().pollTask()) {} // chunk promotions: run only "when the loop has time"
  }

  static BlockState state(String s) throws Exception {
    return BlockStateParser.parseForBlock(level.holderLookup(Registries.BLOCK), s, false).blockState();
  }

  static boolean ticking(int cx0, int cx1, int cz0, int cz1) {
    for (int cx = cx0 + 1; cx < cx1; cx++) for (int cz = cz0 + 1; cz < cz1; cz++) {
      long c = ChunkPos.pack(cx, cz);
      // the predicate LevelTicks itself asks: ticking, and the chunk's entities loaded
      if (!level.isPositionTickingWithEntitiesLoaded(c)) return false;
      if (!level.isPositionEntityTicking(new BlockPos(cx << 4, 0, cz << 4))) return false;
    }
    return true;
  }

  static String hex(double d) { return String.format("%016x", Double.doubleToRawLongBits(d)); }
  static String hexf(float f) { return String.format("%08x", Float.floatToRawIntBits(f)); }

  static java.lang.reflect.Field legacySeed;
  /** A random's 48-bit state (`LegacyRandomSource.seed`), so the judge can count draws; `-` for another kind. */
  static String randomState(net.minecraft.util.RandomSource r) {
    if (!(r instanceof net.minecraft.world.level.levelgen.LegacyRandomSource)) return "-";
    try {
      if (legacySeed == null) {
        legacySeed = net.minecraft.world.level.levelgen.LegacyRandomSource.class.getDeclaredField("seed");
        legacySeed.setAccessible(true);
      }
      return Long.toHexString(((java.util.concurrent.atomic.AtomicLong) legacySeed.get(r)).get());
    } catch (ReflectiveOperationException ex) {
      return "?";
    }
  }

  static java.lang.reflect.Field entityIds;
  /**
   * `ServerLevel` numbers every body from one counter for the whole JVM, and an item at rest only moves
   * on the ticks where `(tickCount + id) % 4 == 0`: a trace would remember how many bodies the JVM made
   * before it, which is exactly what a pool of reused regions must not do. Each scenario starts at 1.
   */
  static void resetEntityIds() {
    try {
      if (entityIds == null) {
        entityIds = ServerLevel.class.getDeclaredField("ENTITY_COUNTER");
        entityIds.setAccessible(true);
      }
      ((java.util.concurrent.atomic.AtomicInteger) entityIds.get(null)).set(0);
    } catch (ReflectiveOperationException e) {
      throw new IllegalStateException("cannot reset the level's entity id counter", e);
    }
  }

  /**
   * The pool. A region holds, for every scenario that lands in it, the rectangle a scenario can write
   * to (its traced box and a rim) and the chunks that must tick for it; at boot the region is loaded,
   * ticked until it does, and its flat state read. `restore` puts that state back.
   *
   * A scenario leaves five kinds of trace behind, and a block walk finds only the first: blocks (put
   * back), scheduled block and fluid ticks (`LevelTicks.clearArea`), block events (the level's queue: a
   * piston that would still move), block entities (removed with their block) and bodies (every entity
   * discarded). Anything left would draw on the level's random during a later scenario and part its
   * trace from a fresh one's.
   */
  static class Pool {
    final int[] cx0 = new int[POOL], cx1 = new int[POOL], cz0 = new int[POOL], cz1 = new int[POOL]; // chunks that tick
    final int[] x0 = new int[POOL], y0 = new int[POOL], z0 = new int[POOL]; // the restore rectangle
    final int[] x1 = new int[POOL], y1 = new int[POOL], z1 = new int[POOL];
    final BlockState[][] flat = new BlockState[POOL][];
    final boolean[] used = new boolean[POOL];

    Pool(List<Scenario> all) {
      for (int r = 0; r < POOL; r++) {
        cx0[r] = cz0[r] = x0[r] = y0[r] = z0[r] = Integer.MAX_VALUE;
        cx1[r] = cz1[r] = x1[r] = y1[r] = z1[r] = Integer.MIN_VALUE;
      }
      for (Scenario s : all) {
        if (!s.pooled) continue; // another level, or the arena: its own load, no region of this pool
        int r = s.region; used[r] = true;
        cx0[r] = Math.min(cx0[r], (s.ox + s.x0 - 16) >> 4);
        cx1[r] = Math.max(cx1[r], (s.ox + s.x1 + 16) >> 4);
        cz0[r] = Math.min(cz0[r], (s.oz + s.z0 - 16) >> 4);
        cz1[r] = Math.max(cz1[r], (s.oz + s.z1 + 16) >> 4);
        x0[r] = Math.min(x0[r], s.ox + s.x0 - RIM);
        x1[r] = Math.max(x1[r], s.ox + s.x1 + RIM);
        y0[r] = Math.min(y0[r], s.y0 - RIM);
        y1[r] = Math.max(y1[r], s.y1 + RIM);
        z0[r] = Math.min(z0[r], s.oz + s.z0 - RIM);
        z1[r] = Math.max(z1[r], s.oz + s.z1 + RIM);
      }
      for (int r = 0; r < POOL; r++) if (used[r]) {
        y0[r] = Math.max(y0[r], level.getMinY());
        y1[r] = Math.min(y1[r], level.getMaxY());
      }
    }

    /** Every used region's chunks forced, then one wait for all of them: generation runs on worker threads. */
    void load() throws Throwable {
      for (int r = 0; r < POOL; r++) {
        if (!used[r]) continue;
        for (int cx = cx0[r]; cx <= cx1[r]; cx++) for (int cz = cz0[r]; cz <= cz1[r]; cz++) {
          level.setChunkForced(cx, cz, true);
          level.getChunkSource().addTicketWithRadius(TicketType.PLAYER_SIMULATION, new ChunkPos(cx, cz), 2);
        }
      }
      long deadline = System.nanoTime() + 600_000_000_000L;
      for (int r = 0; r < POOL; r++) {
        if (!used[r]) continue;
        while (!ticking(cx0[r], cx1[r], cz0[r], cz1[r])) {
          if (System.nanoTime() > deadline) throw new IllegalStateException("region " + r + " never ticked in 600 s");
          step();
          Thread.sleep(1);
        }
      }
      for (int r = 0; r < POOL; r++) if (used[r]) flat[r] = read(r); // the flat world, before one scenario writes
    }

    /** The rectangle's flat states, x then y then z. */
    BlockState[] read(int r) {
      BlockState[] cells = new BlockState[(x1[r] - x0[r] + 1) * (y1[r] - y0[r] + 1) * (z1[r] - z0[r] + 1)];
      BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
      int i = 0;
      for (int x = x0[r]; x <= x1[r]; x++) for (int y = y0[r]; y <= y1[r]; y++) for (int z = z0[r]; z <= z1[r]; z++)
        cells[i++] = level.getBlockState(p.set(x, y, z));
      return cells;
    }

    /** Back to the flat world: the blocks a scenario changed, and the four things a block walk cannot see. */
    void restore(int r) {
      BlockState[] cells = flat[r];
      BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
      int i = 0;
      for (int x = x0[r]; x <= x1[r]; x++) for (int y = y0[r]; y <= y1[r]; y++) for (int z = z0[r]; z <= z1[r]; z++) {
        BlockState was = level.getBlockState(p.set(x, y, z)), want = cells[i++];
        if (was != want) level.setBlock(p.immutable(), want, 2 | 16 | 32); // no neighbour or shape updates, no drops
      }
      // The whole ticking area, not the rectangle: a tick scheduled at the rim runs nowhere else.
      BoundingBox area = new BoundingBox(cx0[r] << 4, level.getMinY(), cz0[r] << 4,
          (cx1[r] << 4) + 15, level.getMaxY(), (cz1[r] << 4) + 15);
      level.getBlockTicks().clearArea(area);
      level.getFluidTicks().clearArea(area);
      blockEvents(area);
      for (int cx = cx0[r]; cx <= cx1[r]; cx++) for (int cz = cz0[r]; cz <= cz1[r]; cz++) {
        LevelChunk chunk = level.getChunk(cx, cz);
        if (chunk.getBlockEntities().isEmpty()) continue;
        for (BlockPos at : new ArrayList<>(chunk.getBlockEntities().keySet()))
          if (!level.getBlockState(at).hasBlockEntity()) level.removeBlockEntity(at); // a body its block no longer has
      }
      clear();
    }

    static java.lang.reflect.Field pending, rescheduled;
    /** The level's block events: a piston or a note block about to fire, queued to be dropped. */
    static void blockEvents(BoundingBox area) {
      try {
        if (pending == null) {
          pending = ServerLevel.class.getDeclaredField("blockEvents");
          rescheduled = ServerLevel.class.getDeclaredField("blockEventsToReschedule");
          pending.setAccessible(true);
          rescheduled.setAccessible(true);
        }
        for (java.lang.reflect.Field f : new java.lang.reflect.Field[] {pending, rescheduled}) {
          if (f.get(level) instanceof Collection<?> c) c.removeIf(e -> e instanceof BlockEventData b && area.isInside(b.pos()));
        }
      } catch (ReflectiveOperationException e) {
        throw new IllegalStateException("cannot read the level's block events", e);
      }
    }
  }

  /** One scenario: build without updates, then edits and summons at their ticks, then trace. */
  static class Scenario {
    final Path file; final int region; final int slot;
    boolean pooled; // the overworld's regions are loaded from boot and restored; another level is its own load
    int ox, oz; // this scenario's origin: its local (0,0,0) is world (ox, 0, oz)
    int x0, y0, z0, x1, y1, z1; // the traced box, local coordinates
    int ticks; long seed;
    String dim = "overworld"; // the level every op, trace line and settle uses (default the overworld)
    boolean arena; // the End's own fight, at the real main island (dim the_end)
    final List<String[]> build = new ArrayList<>();
    final TreeMap<Integer, List<String[]>> at = new TreeMap<>();
    // nature's entity id -> its order of appearance in this scenario; an entity's random is seeded
    // from it (seed ^ 31(n+1)) the moment it is first seen, so the run repeats and the law can mirror it
    final Map<Integer, Integer> order = new HashMap<>();
    final List<Entity> listed = new ArrayList<>(); // the same order, the other way: n -> the body of n
    ServerPlayer player; // the scenario's one player, made by the `player` op

    static Scenario of(Path file, int slot) {
      try { return new Scenario(file, slot); } catch (IOException e) { throw new UncheckedIOException(e); }
    }

    Scenario(Path file, int slot) throws IOException {
      this.file = file;
      this.slot = slot;
      region = Math.floorMod(file.getFileName().toString().hashCode(), POOL);
      for (String line : Files.readAllLines(file)) {
        line = line.strip();
        if (line.isEmpty() || line.startsWith("#")) continue;
        String[] w = line.split("\\s+");
        switch (w[0]) {
          case "box" -> { x0 = i(w[1]); y0 = i(w[2]); z0 = i(w[3]); x1 = i(w[4]); y1 = i(w[5]); z1 = i(w[6]); }
          case "ticks" -> ticks = i(w[1]);
          case "seed" -> seed = Long.parseLong(w[1]);
          case "dim" -> dim = w[1];
          case "arena" -> arena = true;
          case "at" -> at.computeIfAbsent(i(w[1]), k -> new ArrayList<>()).add(Arrays.copyOfRange(w, 2, w.length));
          default -> build.add(w);
        }
      }
      // The pool holds the overworld's regions; another level, or the arena, is this scenario's own load,
      // so its origin is its place in the run and two of them never share one.
      pooled = !arena && dim.equals("overworld");
      if (pooled) { ox = STRIDE * (region % 16); oz = STRIDE * (region / 16); }
      else { ox = 2048 * (slot % 16); oz = 2048 * (slot / 16); }
    }

    static int i(String s) { return Integer.parseInt(s); }
    static double d(String s) { return Double.parseDouble(s); }
    BlockPos pos(String x, String y, String z) { return new BlockPos(ox + i(x), i(y), oz + i(z)); }

    /** The jar's own level keys, by the names a scenario writes. */
    static ResourceKey<Level> dimension(String name) {
      return switch (name) {
        case "overworld", "minecraft:overworld" -> Level.OVERWORLD;
        case "the_nether", "minecraft:the_nether" -> Level.NETHER;
        case "the_end", "minecraft:the_end" -> Level.END;
        default -> throw new IllegalArgumentException("dim " + name + ": not a dimension");
      };
    }

    void run(PrintStream out) throws Throwable {
      ResourceKey<Level> key = dimension(dim);
      ServerLevel here = server.getLevel(key);
      if (here == null) throw new IllegalStateException("the server has no level " + key.identifier());
      if (arena && key != Level.END) throw new IllegalStateException("arena is the End's arena: dim the_end");
      level = here;
      if (arena) { ox = 0; oz = 0; } // the real main island: the fight's origin is the world origin
      // The End's main island is at 0 0 and about a thousand blocks across: its regions start one cell out, so
      // no scenario lands on the island's own terrain and its ten crystals.
      if (key == Level.END && !arena) ox += 2048;
      int cx0 = (ox + x0 - 16) >> 4, cx1 = (ox + x1 + 16) >> 4, cz0 = (oz + z0 - 16) >> 4, cz1 = (oz + z1 + 16) >> 4;
      if (!pooled) {
        // Another level, or the arena: the pool holds the overworld's regions and restores them, so such a
        // scenario loads and settles its own chunks here, and the main loop restores nothing for it.
        // The arena's own load: the fight waits until the 17 chunks around its origin tick blocks, so the trace
        // starts with the island loaded and every spike's crystal made. It is the fight's own DRAGON ticket.
        if (arena) { cx0 = -9; cx1 = 9; cz0 = -9; cz1 = 9; }
        // The End's crystals are worldgen: a spike's crystal is made on whichever worker thread takes its chunk,
        // and its id (and so the trace's line order) would follow that. Make each spike's chunk here, in the
        // spikes' own order, before the tickets, so two runs of the arena are the same trace.
        if (arena) {
          for (var spike : net.minecraft.world.level.levelgen.feature.EndSpikeFeature.getSpikesForLevel(level)) {
            level.getChunk(spike.getCenterX() >> 4, spike.getCenterZ() >> 4,
                net.minecraft.world.level.chunk.status.ChunkStatus.FULL, true);
          }
        }
        for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, true); level.getChunkSource().addTicketWithRadius(TicketType.PLAYER_SIMULATION, new ChunkPos(cx, cz), 2); }
        // Tickets settle: every traced chunk ticks blocks and entities. Chunks are generated on worker
        // threads, so how many steps that takes depends on the machine; the budget is wall time.
        long deadline = System.nanoTime() + 60_000_000_000L;
        while (!ticking(cx0, cx1, cz0, cz1)) {
          if (System.nanoTime() > deadline) throw new IllegalStateException("chunks never ticked in 60 s");
          step();
          Thread.sleep(1);
        }
        // Chunk generation runs on worker threads, and worldgen starts every unseeded source from the same counter:
        // a level the server has not made yet (the nether's, the end's) can still be making the ring its tickets
        // load while the trace runs, which would shift the counter under a body born later. Finish the ring here,
        // on this thread, before tick 0.
        if (!arena && key != Level.OVERWORLD) {
          for (int cx = cx0 - 2; cx <= cx1 + 2; cx++) for (int cz = cz0 - 2; cz <= cz1 + 2; cz++)
            level.getChunk(cx, cz, net.minecraft.world.level.chunk.status.ChunkStatus.FULL, true);
        }
      }
      // An overworld region ticks from boot and holds nothing of another scenario (Pool), so there is nothing to
      // wait for here: what a fresh region's settle loop left, this region's restore already took away.
      resetEntityIds(); // a body's id is a counter of the whole JVM, and a resting item's move is phased by it
      net.minecraft.world.level.levelgen.RandomSupport.judgeReset(seed); // every unseeded source the scenario creates repeats
      level.getRandom().setSeed(seed);
      // Saved random sequences (loot tables, explosion drop decay) persist on MinecraftServer across pooled
      // scenarios; clear them beside level.random so each scenario starts from a clean sequence map.
      server.getRandomSequences().clear();
      if (arena) freshFight(seed);
      for (String[] w : build) op(w, 2 | 16 | 32); // no neighbour or shape updates, no drops
      if (arena) arenaPlayer(16, 16);
      out.println("S " + file.getFileName() + " " + level.getGameTime() + " " + ox + " " + oz); // cells are local, entities absolute
      Map<BlockPos, BlockState> seen = new HashMap<>();
      for (int x = x0; x <= x1; x++) for (int y = y0; y <= y1; y++) for (int z = z0; z <= z1; z++) {
        BlockPos p = new BlockPos(ox + x, y, oz + z);
        seen.put(p, level.getBlockState(p));
      }
      for (int t = 0; t <= ticks; t++) {
        for (String[] w : at.getOrDefault(t, List.of())) op(w, 3);
        if (t > 0) { step(); if (player != null) player.connection.tick(); } // the loop ticks levels, then connections
        if (t < 4 && System.getenv("NATURE_DEBUG") != null) System.err.println("DBG " + file.getFileName() + " t=" + t + " gt=" + level.getGameTime() + " blockTicks=" + level.getBlockTicks().count() + " fluidTicks=" + level.getFluidTicks().count() + " ticksBlocks=" + level.shouldTickBlocksAt(ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)) + " withEntities=" + level.isPositionTickingWithEntitiesLoaded(ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)) + " entLoaded=" + level.areEntitiesLoaded(ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)) + " posTicking=" + level.getChunkSource().isPositionTicking(ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)));
        for (var e : seen.entrySet()) {
          BlockState now = level.getBlockState(e.getKey());
          if (now != e.getValue()) {
            BlockPos p = e.getKey();
            out.println("B " + t + " " + (p.getX() - ox) + " " + p.getY() + " " + (p.getZ() - oz) + " " + BlockStateParser.serialize(now));
            e.setValue(now);
          }
        }
        List<Entity> es = new ArrayList<>();
        for (Entity e : level.getAllEntities()) if (e != null) es.add(e);
        es.sort(Comparator.comparingInt(Entity::getId));
        for (Entity e : es) {
          Integer known = order.get(e.getId());
          int n = known != null ? known : adopt(e, t, out);
          Vec3 p = e.position(), v = e.getDeltaMovement();
          out.println("E " + t + " " + n + " " + BuiltInRegistries.ENTITY_TYPE.getKey(e.getType()).getPath()
              + " " + hex(p.x) + " " + hex(p.y) + " " + hex(p.z) // absolute: subtracting the origin would drop bits
              + " " + hex(v.x) + " " + hex(v.y) + " " + hex(v.z)
              + " " + hexf(e.getYRot()) + " " + (e.onGround() ? 1 : 0) + " " + (e.isRemoved() ? 1 : 0)
              + " " + randomState(e.getRandom()));
          for (String[] c : stateOf(e, n)) out.println("N " + t + " " + n + " " + c[0] + " " + c[1]);
        }
        out.println("L " + t + " " + randomState(level.getRandom())); // the level's own random
      }
      // leave nothing behind for the next scenario; a player is not in the entity list, nor in the region
      if (player != null) { server.getPlayerList().remove(player); player = null; }
      if (!pooled) {
        // Another level's own load: every body gone and its tickets taken back (the pool does this for the
        // overworld, blocks and bodies alike).
        clear();
        for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, false); level.getChunkSource().removeTicketWithRadius(TicketType.PLAYER_SIMULATION, new ChunkPos(cx, cz), 2); }
      }
      out.println("Z " + file.getFileName());
      level = server.overworld();
    }

    int adopt(Entity e, int t, PrintStream out) {
      int n = order.size();
      order.put(e.getId(), n);
      listed.add(e);
      long s = seed ^ (31L * (n + 1));
      e.getRandom().setSeed(s);
      out.println("R " + t + " " + n + " " + Long.toHexString(s));
      return n;
    }

    // The entity's state is the game's own serialization of it, flattened to `path value`: one
    // mechanism for every field (Health, Fire, Air, active_effects[0].id, ...) and every kind, so a
    // mechanism ported into the law needs no harness change to be judged. Only the pairs that changed
    // since this entity's last tick print, and all of them at first sight; a path that went away
    // prints `-`. Pos, Motion, Rotation and OnGround are the `E` row's, and UUID is identity, not state.
    static final Set<String> IN_E = Set.of("Pos", "Motion", "Rotation", "OnGround", "UUID");
    final Map<Integer, Map<String, String>> states = new HashMap<>();

    List<String[]> stateOf(Entity e, int n) {
      Map<String, String> now = new TreeMap<>();
      TagValueOutput tag = TagValueOutput.createWithContext(ProblemReporter.DISCARDING, level.registryAccess());
      e.saveWithoutId(tag); // what the server would write to disk, read back as text
      flatten("", named(tag.buildResult()), now);
      Map<String, String> was = states.getOrDefault(n, Map.of());
      TreeSet<String> keys = new TreeSet<>(now.keySet());
      keys.addAll(was.keySet());
      List<String[]> changed = new ArrayList<>();
      for (String k : keys) {
        String a = was.get(k), b = now.get(k);
        if (Objects.equals(a, b)) continue;
        changed.add(new String[] {k, b == null ? "-" : b});
      }
      states.put(n, now);
      return changed;
    }

    // The game holds some state in a map — attributes, active effects — and NBT keeps the map's own
    // order, which is the JVM's hash order and no two runs share it. Such an entry names itself by
    // `id`, so a list of them is a set: it is written sorted by that name and its indices mean something.
    static Tag named(Tag tag) {
      if (tag instanceof CompoundTag c) {
        CompoundTag out = new CompoundTag();
        for (String k : c.keySet()) out.put(k, named(c.get(k)));
        return out;
      }
      if (!(tag instanceof ListTag l) || l.isEmpty()) return tag;
      List<Tag> items = new ArrayList<>();
      boolean isSet = true;
      for (Tag t : l) {
        Tag s = named(t);
        items.add(s);
        isSet &= s instanceof CompoundTag c && c.get("id") instanceof StringTag;
      }
      if (isSet) items.sort(Comparator.comparing(t -> ((StringTag) ((CompoundTag) t).get("id")).value()));
      ListTag out = new ListTag();
      out.addAll(items);
      return out;
    }

    static void flatten(String path, Tag tag, Map<String, String> into) {
      if (tag instanceof CompoundTag c) {
        for (String k : c.keySet()) {
          if (path.isEmpty() && IN_E.contains(k)) continue; // the `E` row carries it, or it is identity
          flatten(path.isEmpty() ? k : path + "." + k, c.get(k), into);
        }
      } else if (tag instanceof ListTag l) {
        for (int i = 0; i < l.size(); i++) flatten(path + "[" + i + "]", l.get(i), into);
      } else if (tag != null && !path.isEmpty()) {
        into.put(path, text(tag));
      }
    }

    /** A leaf as text: numbers as the server writes them, strings raw, arrays comma-joined. */
    static String text(Tag t) {
      if (t instanceof StringTag s) return s.value().replace("\r", "\\r").replace("\n", "\\n"); // one line per pair
      if (t instanceof NumericTag n) return n.asNumber().map(Number::toString).orElse("?");
      if (t instanceof IntArrayTag a) { StringBuilder b = new StringBuilder("["); for (int v : a.getAsIntArray()) b.append(b.length() > 1 ? "," : "").append(v); return b.append(']').toString(); }
      if (t instanceof ByteArrayTag a) { StringBuilder b = new StringBuilder("["); for (byte v : a.getAsByteArray()) b.append(b.length() > 1 ? "," : "").append(v); return b.append(']').toString(); }
      if (t instanceof LongArrayTag a) { StringBuilder b = new StringBuilder("["); for (long v : a.getAsLongArray()) b.append(b.length() > 1 ? "," : "").append(v); return b.append(']').toString(); }
      return "?"; // a leaf kind the game does not write today
    }

    void op(String[] w, int flags) throws Exception {
      switch (w[0]) {
        case "set" -> level.setBlock(pos(w[1], w[2], w[3]), state(w[4]), flags);
        case "fill" -> {
          BlockState s = state(w[7]);
          for (int x = i(w[1]); x <= i(w[4]); x++) for (int y = i(w[2]); y <= i(w[5]); y++) for (int z = i(w[3]); z <= i(w[6]); z++)
            level.setBlock(new BlockPos(ox + x, y, oz + z), s, flags);
        }
        case "summon" -> {
          EntityType<?> type = BuiltInRegistries.ENTITY_TYPE.getValue(net.minecraft.resources.Identifier.parse(w[1]));
          Entity e = type.create(level, EntitySpawnReason.COMMAND);
          if (e == null) throw new IllegalArgumentException("cannot create " + w[1]);
          float yaw = w.length > 8 ? Float.parseFloat(w[8]) : 0f;
          e.snapTo(ox + d(w[2]), d(w[3]), oz + d(w[4]), yaw, 0f);
          e.setDeltaMovement(d(w[5]), d(w[6]), d(w[7]));
          level.addFreshEntity(e); // seeded when the trace first lists it (adopt)
        }
        case "cmd" -> command(String.join(" ", Arrays.copyOfRange(w, 1, w.length))
            .replace("~x", Integer.toString(ox)).replace("~z", Integer.toString(oz)));
        case "player" -> place(w);
        case "hold" -> hold(w);
        case "select" -> select(w);
        case "use" -> use(w);
        case "use_on" -> useOn(w);
        case "release" -> release();
        case "attack" -> attack(w);
        case "look" -> player().absSnapRotationTo(Float.parseFloat(w[1]), Float.parseFloat(w[2]));
        case "move" -> move(w);
        default -> throw new IllegalArgumentException("unknown op " + w[0] + " in " + file);
      }
    }

    ServerPlayer player() {
      if (player == null) throw new IllegalStateException("the op needs a `player` first, in " + file);
      return player;
    }

    /** What an op did, for whoever writes the next scenario: stderr, never the trace. */
    static void dbg(String what) {
      if (System.getenv("NATURE_DEBUG") != null) System.err.println("DBG " + what);
    }

    static String playerState(ServerPlayer p) {
      return " food=" + p.getFoodData().getFoodLevel() + " saturation=" + p.getFoodData().getSaturationLevel()
          + " health=" + p.getHealth() + " using=" + p.isUsingItem() + " use=" + p.getUseItem().getItem()
          + " effects=" + p.getActiveEffects();
    }

    /**
     * The scenario's player, by the route the 26.2 game-test makes its own mock player (`login`), then
     * handed the load acknowledgement a real client sends before anything may hurt it
     * (`ServerPlayer.isInvulnerableTo` is true until then): the packet and the handler the jar has,
     * no new connection code.
     */
    void place(String[] w) throws Exception {
      double x = ox + d(w[1]), y = d(w[2]), z = oz + d(w[3]);
      float yaw = w.length > 4 ? Float.parseFloat(w[4]) : 0f;
      float pitch = w.length > 5 ? Float.parseFloat(w[5]) : 0f;
      if (player == null) {
        ServerPlayer p = login();
        new net.minecraft.network.protocol.game.ServerboundPlayerLoadedPacket().handle(p.connection);
        player = p;
        dbg("player " + p.gameMode() + " id=" + p.getId() + " loaded=" + p.connection.hasClientLoaded() + playerState(p));
      }
      player.snapTo(x, y, z, yaw, pitch);
    }

    /** The stack a client would put in that slot: 0-8 the hotbar, 9-35 storage, 36-39 armour, 40 the offhand. */
    void hold(String[] w) throws Exception {
      int slot = i(w[1]);
      Item item = BuiltInRegistries.ITEM.getValue(Identifier.parse(w[2]));
      if (item == null) throw new IllegalArgumentException("no item " + w[2] + " in " + file);
      int count = w.length > 3 ? i(w[3]) : 1;
      player().getInventory().setItem(slot, new ItemStack(item, count));
    }

    /** `ServerboundSetCarriedItemPacket`: a new selection stops the main hand's use, as the handler does. */
    void select(String[] w) {
      int slot = i(w[1]);
      if (slot < 0 || slot >= net.minecraft.world.entity.player.Inventory.getSelectionSize())
        throw new IllegalArgumentException("select " + slot + ": the selection is 0.."
            + (net.minecraft.world.entity.player.Inventory.getSelectionSize() - 1) + " in " + file);
      ServerPlayer p = player();
      if (p.getUsedItemHand() == InteractionHand.MAIN_HAND) p.stopUsingItem();
      p.getInventory().setSelectedSlot(slot);
      p.resetLastActionTime();
    }

    static InteractionHand hand(String[] w, int at) {
      return w.length > at && w[at].startsWith("off") ? InteractionHand.OFF_HAND : InteractionHand.MAIN_HAND;
    }

    /** `ServerboundUseItemPacket`: `ServerGamePacketListenerImpl.handleUseItem`'s own calls. */
    void use(String[] w) {
      ServerPlayer p = player();
      InteractionHand h = hand(w, 1);
      ItemStack stack = p.getItemInHand(h);
      p.resetLastActionTime();
      if (stack.isEmpty() || !stack.isItemEnabled(level.enabledFeatures())) return;
      InteractionResult r = p.gameMode.useItem(p, level, stack, h);
      dbg("use " + h + " " + stack + " -> " + r + playerState(p));
      if (r instanceof InteractionResult.Success s && s.swingSource() == InteractionResult.SwingSource.SERVER) p.swing(h, true);
    }

    /** `ServerboundUseItemOnPacket`: the hit the client sends is the middle of the block's face. */
    void useOn(String[] w) {
      ServerPlayer p = player();
      BlockPos at = pos(w[1], w[2], w[3]);
      Direction face = Direction.valueOf(w[4].toUpperCase(Locale.ROOT));
      InteractionHand h = hand(w, 5);
      ItemStack stack = p.getItemInHand(h);
      BlockHitResult hit = new BlockHitResult(Vec3.atCenterOf(at).relative(face, 0.5), face, at, false);
      p.resetLastActionTime();
      if (stack.isEmpty() || !stack.isItemEnabled(level.enabledFeatures())) return;
      InteractionResult r = p.gameMode.useItemOn(p, level, stack, h, hit);
      dbg("use_on " + h + " " + stack + " at " + at + " " + face + " -> " + r + playerState(p));
      if (r instanceof InteractionResult.Success s && s.swingSource() == InteractionResult.SwingSource.SERVER) p.swing(h, true);
    }

    /** `ServerboundPlayerActionPacket.RELEASE_USE_ITEM`: `handlePlayerAction` reaches `releaseUsingItem`. */
    void release() {
      ServerPlayer p = player();
      p.releaseUsingItem();
      dbg("release" + playerState(p));
    }

    /** `ServerboundAttackPacket`: `handleAttack` reaches `Player.attack`, and nothing else. */
    void attack(String[] w) {
      int n = i(w[1]);
      if (n < 0 || n >= listed.size())
        throw new IllegalArgumentException("attack " + n + ": the trace lists " + listed.size() + " bodies in " + file);
      ServerPlayer p = player();
      p.resetLastActionTime();
      p.attack(listed.get(n));
      dbg("attack " + n + " " + listed.get(n) + " vel=" + listed.get(n).getDeltaMovement() + playerState(p));
    }

    /**
     * The player's input for this tick, held until changed: `ServerboundPlayerInputPacket` reaches
     * `setLastClientInput` and `setShiftKeyDown`; a sprint change is its own command packet, which
     * reaches `setSprinting`. fwd and strafe are -1, 0 or 1; jump, sneak and sprint are 0 or 1.
     */
    void move(String[] w) {
      int fwd = i(w[1]), strafe = i(w[2]);
      boolean jump = i(w[3]) != 0, sneak = i(w[4]) != 0, sprint = i(w[5]) != 0;
      ServerPlayer p = player();
      p.setLastClientInput(new Input(fwd > 0, fwd < 0, strafe < 0, strafe > 0, jump, sneak, sprint));
      p.setShiftKeyDown(sneak);
      p.setSprinting(sprint);
    }
  }
}
