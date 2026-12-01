import java.io.*;
import java.lang.invoke.*;
import java.nio.file.*;
import java.util.*;
import java.util.function.BooleanSupplier;

import net.minecraft.SharedConstants;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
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
import net.minecraft.server.Bootstrap;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.util.ProblemReporter;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.storage.LevelStorageSource;
import net.minecraft.world.level.storage.TagValueOutput;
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
    PrintStream realOut = System.out;
    System.setOut(System.err); // the server logs to stdout; the trace owns the real one
    SharedConstants.tryDetectVersion();
    Bootstrap.bootStrap();
    Bootstrap.validate();
    Path dir = Paths.get(args[0]);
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
    for (int i = 1; i < args.length; i++) {
      try {
        new Scenario(Paths.get(args[i]), slot++).run(out);
      } catch (Throwable e) {
        out.println("X " + Paths.get(args[i]).getFileName() + " " + e.toString().replace('\n', ' '));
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
    final List<String[]> build = new ArrayList<>();
    final TreeMap<Integer, List<String[]>> at = new TreeMap<>();
    // nature's entity id -> its order of appearance in this scenario; an entity's random is seeded
    // from it (seed ^ 31(n+1)) the moment it is first seen, so the run repeats and the law can mirror it
    final Map<Integer, Integer> order = new HashMap<>();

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
          case "at" -> at.computeIfAbsent(i(w[1]), k -> new ArrayList<>()).add(Arrays.copyOfRange(w, 2, w.length));
          default -> build.add(w);
        }
      }
    }

    static int i(String s) { return Integer.parseInt(s); }
    static double d(String s) { return Double.parseDouble(s); }
    BlockPos pos(String x, String y, String z) { return new BlockPos(ox + i(x), i(y), oz + i(z)); }

    void run(PrintStream out) throws Throwable {
      int cx0 = (ox + x0 - 16) >> 4, cx1 = (ox + x1 + 16) >> 4, cz0 = (oz + z0 - 16) >> 4, cz1 = (oz + z1 + 16) >> 4;
      for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, true); level.getChunkSource().addTicketWithRadius(net.minecraft.server.level.TicketType.PLAYER_SIMULATION, new net.minecraft.world.level.ChunkPos(cx, cz), 2); }
      // Tickets settle: every traced chunk ticks blocks and entities. Chunks are generated on worker
      // threads, so how many steps that takes depends on the machine; the budget is wall time.
      long deadline = System.nanoTime() + 60_000_000_000L;
      while (!ticking(cx0, cx1, cz0, cz1)) {
        if (System.nanoTime() > deadline) throw new IllegalStateException("chunks never ticked in 60 s");
        step();
        Thread.sleep(1);
      }
      net.minecraft.world.level.levelgen.RandomSupport.judgeReset(seed); // every unseeded source the scenario creates repeats
      level.getRandom().setSeed(seed);
      for (String[] w : build) op(w, 2 | 16 | 32); // no neighbour or shape updates, no drops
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
          for (String[] c : stateOf(e, n)) out.println("N " + t + " " + n + " " + c[0] + " " + c[1]);
        }
        out.println("L " + t + " " + randomState(level.getRandom())); // the level's own random
      }
      // leave nothing behind for the next scenario
      clear();
      for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, false); level.getChunkSource().removeTicketWithRadius(net.minecraft.server.level.TicketType.PLAYER_SIMULATION, new net.minecraft.world.level.ChunkPos(cx, cz), 2); }
      out.println("Z " + file.getFileName());
    }

    int adopt(Entity e, int t, PrintStream out) {
      int n = order.size();
      order.put(e.getId(), n);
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
      flatten("", tag.buildResult(), now);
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
        default -> throw new IllegalArgumentException("unknown op " + w[0] + " in " + file);
      }
    }
  }
}
