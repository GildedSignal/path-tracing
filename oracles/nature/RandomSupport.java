package net.minecraft.world.level.levelgen;

import com.google.common.hash.HashFunction;
import com.google.common.hash.Hashing;
import com.google.common.primitives.Longs;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.atomic.AtomicLong;

/**
 * The 26.2 jar's {@code RandomSupport}, method for method, with one change: {@code generateUniqueSeed}
 * xors the uniquifier with a counter the judge resets per scenario instead of {@code System.nanoTime()}.
 * Every random source the game creates without a seed (an entity's own, a fresh level's) is seeded
 * here, and the clock made two runs of one scenario differ. With the counter, a scenario repeats bit
 * for bit and the law can mirror its seeds; no rule of the game changes, only which of its valid runs
 * is played. It sits before the server jar on the classpath, so it shadows the jar's class.
 */
public final class RandomSupport {
  public static final long GOLDEN_RATIO_64 = -7046029254386353131L;
  public static final long SILVER_RATIO_64 = 7640891576956012809L;
  private static final HashFunction MD5_128 = Hashing.md5();
  private static final AtomicLong SEED_UNIQUIFIER = new AtomicLong(8682522807148012L);
  /** The judge's clock: reset per scenario, advanced once per unseeded source. */
  private static final AtomicLong CLOCK = new AtomicLong();

  public static void judgeReset(long scenarioSeed) {
    SEED_UNIQUIFIER.set(8682522807148012L);
    CLOCK.set(scenarioSeed);
  }

  public static long mixStafford13(long seed) {
    seed = (seed ^ seed >>> 30) * -4658895280553007687L;
    seed = (seed ^ seed >>> 27) * -7723592293110705685L;
    return seed ^ seed >>> 31;
  }

  public static Seed128bit upgradeSeedTo128bitUnmixed(long seed) {
    long lo = seed ^ SILVER_RATIO_64;
    long hi = lo + GOLDEN_RATIO_64;
    return new Seed128bit(lo, hi);
  }

  public static Seed128bit upgradeSeedTo128bit(long seed) {
    return upgradeSeedTo128bitUnmixed(seed).mixed();
  }

  public static Seed128bit seedFromHashOf(String s) {
    byte[] b = MD5_128.hashString(s, StandardCharsets.UTF_8).asBytes();
    long lo = Longs.fromBytes(b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]);
    long hi = Longs.fromBytes(b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]);
    return new Seed128bit(lo, hi);
  }

  public static long generateUniqueSeed() {
    return SEED_UNIQUIFIER.updateAndGet(x -> x * 1181783497276652981L) ^ CLOCK.getAndIncrement();
  }

  public record Seed128bit(long seedLo, long seedHi) {
    public Seed128bit xor(long lo, long hi) { return new Seed128bit(this.seedLo ^ lo, this.seedHi ^ hi); }
    public Seed128bit xor(Seed128bit o) { return this.xor(o.seedLo, o.seedHi); }
    public Seed128bit mixed() { return new Seed128bit(mixStafford13(this.seedLo), mixStafford13(this.seedHi)); }
  }
}
