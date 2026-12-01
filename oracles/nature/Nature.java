import java.io.*;
import java.lang.invoke.*;
import java.nio.file.*;
import java.util.*;
import java.util.function.BooleanSupplier;

import com.mojang.authlib.GameProfile;
import io.netty.channel.ChannelHandler;
import io.netty.channel.embedded.EmbeddedChannel;
import net.minecraft.SharedConstants;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.gametest.framework.GameTestServer;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ClientInformation;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.network.CommonListenerCookie;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.dimension.end.EnderDragonFight;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.storage.LevelStorageSource;
import net.minecraft.world.phys.Vec3;

/**
 * Nature: the 26.2 server runs one scenario and prints what it saw, tick by tick.
 *
 * The real {@code GameTestServer} (flat world, seed 0) is driven in lockstep on this thread:
 * {@code MinecraftServer.tickServer} is called directly, so nothing runs between our reads.
 * A scenario is plain text (see {@code oracles/nature/README.md}); the trace is the judge's
 * input. Many scenarios run in one JVM: each gets a fresh region far from the last.
 */
public class Nature {
  static MinecraftServer server;
  static ServerLevel level;
  static MethodHandle tick, pump;
  static long stepNanos, steps;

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
    int slot = 0;
    for (String name : scenarios) {
      try {
        Scenario.of(Paths.get(name), slot++).run(out);
      } catch (Throwable e) {
        out.println("X " + Paths.get(name).getFileName() + " " + e.toString().replace('\n', ' '));
        level = server.overworld();
        clear();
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
  static void arenaPlayer(int x, int z) {
    GameProfile profile = new GameProfile(new UUID(0L, 1L), "nature-arena");
    CommonListenerCookie cookie = CommonListenerCookie.createInitial(profile, false);
    ServerPlayer player = new ServerPlayer(server, level, profile, cookie.clientInformation());
    Connection connection = new Connection(PacketFlow.SERVERBOUND);
    new EmbeddedChannel(new ChannelHandler[] { connection });
    server.getPlayerList().placeNewPlayer(connection, player, cookie);
    player.setGameMode(GameType.SURVIVAL);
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
      long c = net.minecraft.world.level.ChunkPos.pack(cx, cz);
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

  /** One scenario: build without updates, then edits and summons at their ticks, then trace. */
  static class Scenario {
    final Path file; final int slot;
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

    static Scenario of(Path file, int slot) {
      try { return new Scenario(file, slot); } catch (IOException e) { throw new UncheckedIOException(e); }
    }

    Scenario(Path file, int slot) throws IOException {
      this.file = file; this.slot = slot;
      ox = 2048 * (slot % 16); oz = 2048 * (slot / 16);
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
      if (arena) { ox = 0; oz = 0; } // the real main island: the fight's origin is the world origin
      // The End's main island is at 0 0 and about a thousand blocks across: its slots start one cell out, so
      // no scenario lands on the island's own terrain and its ten crystals.
      if (key == Level.END && !arena) ox += 2048;
      level = here;
      int cx0 = (ox + x0 - 16) >> 4, cx1 = (ox + x1 + 16) >> 4, cz0 = (oz + z0 - 16) >> 4, cz1 = (oz + z1 + 16) >> 4;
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
      for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, true); level.getChunkSource().addTicketWithRadius(net.minecraft.server.level.TicketType.PLAYER_SIMULATION, new net.minecraft.world.level.ChunkPos(cx, cz), 2); }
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
      net.minecraft.world.level.levelgen.RandomSupport.judgeReset(seed); // every unseeded source the scenario creates repeats
      level.getRandom().setSeed(seed);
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
        if (t > 0) step();
        if (t < 4 && System.getenv("NATURE_DEBUG") != null) System.err.println("DBG " + file.getFileName() + " t=" + t + " gt=" + level.getGameTime() + " blockTicks=" + level.getBlockTicks().count() + " fluidTicks=" + level.getFluidTicks().count() + " ticksBlocks=" + level.shouldTickBlocksAt(net.minecraft.world.level.ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)) + " withEntities=" + level.isPositionTickingWithEntitiesLoaded(net.minecraft.world.level.ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)) + " entLoaded=" + level.areEntitiesLoaded(net.minecraft.world.level.ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)) + " posTicking=" + level.getChunkSource().isPositionTicking(net.minecraft.world.level.ChunkPos.pack((ox + 8) >> 4, (oz + 8) >> 4)));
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
        }
        out.println("L " + t + " " + randomState(level.getRandom())); // the level's own random
      }
      // leave nothing behind for the next scenario
      clear();
      for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, false); level.getChunkSource().removeTicketWithRadius(net.minecraft.server.level.TicketType.PLAYER_SIMULATION, new net.minecraft.world.level.ChunkPos(cx, cz), 2); }
      out.println("Z " + file.getFileName());
      level = server.overworld();
    }

    int adopt(Entity e, int t, PrintStream out) {
      int n = order.size();
      order.put(e.getId(), n);
      long s = seed ^ (31L * (n + 1));
      e.getRandom().setSeed(s);
      out.println("R " + t + " " + n + " " + Long.toHexString(s));
      return n;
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
        default -> throw new IllegalArgumentException("unknown op " + w[0] + " in " + file);
      }
    }
  }
}
