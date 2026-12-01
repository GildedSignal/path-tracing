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
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.resources.Identifier;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.network.CommonListenerCookie;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.player.Input;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.storage.LevelStorageSource;
import net.minecraft.world.phys.BlockHitResult;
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
    final List<Entity> listed = new ArrayList<>(); // the same order, the other way: n -> the body of n
    ServerPlayer player; // the scenario's one player, made by the `player` op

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
        if (t > 0) { step(); if (player != null) player.connection.tick(); } // the loop ticks levels, then connections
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
      if (player != null) { server.getPlayerList().remove(player); player = null; } // a player is not in the entity list
      clear();
      for (int cx = cx0; cx <= cx1; cx++) for (int cz = cz0; cz <= cz1; cz++) { level.setChunkForced(cx, cz, false); level.getChunkSource().removeTicketWithRadius(net.minecraft.server.level.TicketType.PLAYER_SIMULATION, new net.minecraft.world.level.ChunkPos(cx, cz), 2); }
      out.println("Z " + file.getFileName());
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

    static String stateOf(ServerPlayer p) {
      return " food=" + p.getFoodData().getFoodLevel() + " saturation=" + p.getFoodData().getSaturationLevel()
          + " health=" + p.getHealth() + " using=" + p.isUsingItem() + " use=" + p.getUseItem().getItem()
          + " effects=" + p.getActiveEffects();
    }

    /**
     * The scenario's player, by the route the 26.2 game-test makes its own mock player
     * (`GameTestHelper.makeMockServerPlayerInLevel`): a profile, an initial cookie, an in-memory
     * connection (no socket, no threads), and `PlayerList.placeNewPlayer`. The game-test's subclass
     * only overrides `gameMode()` to CREATIVE; a scenario's player is survival, so there is none.
     * The identity is fixed, not random, so two runs of one scenario are the same run.
     */
    void place(String[] w) throws Exception {
      double x = ox + d(w[1]), y = d(w[2]), z = oz + d(w[3]);
      float yaw = w.length > 4 ? Float.parseFloat(w[4]) : 0f;
      float pitch = w.length > 5 ? Float.parseFloat(w[5]) : 0f;
      if (player == null) {
        GameProfile profile = new GameProfile(
            UUID.nameUUIDFromBytes("nature-player".getBytes(StandardCharsets.UTF_8)), "nature-player");
        CommonListenerCookie cookie = CommonListenerCookie.createInitial(profile, false);
        ServerPlayer p = new ServerPlayer(server, level, profile, cookie.clientInformation());
        Connection connection = new Connection(PacketFlow.SERVERBOUND);
        new EmbeddedChannel(connection);
        server.getPlayerList().placeNewPlayer(connection, p, cookie);
        // A client says it loaded the level before anything may hurt it (`ServerPlayer.isInvulnerableTo`
        // is true until then): the packet and the handler the jar has, no new connection code.
        new net.minecraft.network.protocol.game.ServerboundPlayerLoadedPacket().handle(p.connection);
        if (p.gameMode() != GameType.SURVIVAL) p.setGameMode(GameType.SURVIVAL);
        player = p;
        dbg("player " + p.gameMode() + " id=" + p.getId() + " loaded=" + p.connection.hasClientLoaded() + stateOf(p));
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
      dbg("use " + h + " " + stack + " -> " + r + stateOf(p));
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
      dbg("use_on " + h + " " + stack + " at " + at + " " + face + " -> " + r + stateOf(p));
      if (r instanceof InteractionResult.Success s && s.swingSource() == InteractionResult.SwingSource.SERVER) p.swing(h, true);
    }

    /** `ServerboundPlayerActionPacket.RELEASE_USE_ITEM`: `handlePlayerAction` reaches `releaseUsingItem`. */
    void release() {
      ServerPlayer p = player();
      p.releaseUsingItem();
      dbg("release" + stateOf(p));
    }

    /** `ServerboundAttackPacket`: `handleAttack` reaches `Player.attack`, and nothing else. */
    void attack(String[] w) {
      int n = i(w[1]);
      if (n < 0 || n >= listed.size())
        throw new IllegalArgumentException("attack " + n + ": the trace lists " + listed.size() + " bodies in " + file);
      ServerPlayer p = player();
      p.resetLastActionTime();
      p.attack(listed.get(n));
      dbg("attack " + n + " " + listed.get(n) + " vel=" + listed.get(n).getDeltaMovement() + stateOf(p));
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
