import net.minecraft.util.RandomSource;
import net.minecraft.world.level.levelgen.LegacyRandomSource;

/**
 * The jar's own random, drawn: rows for the law's one random generator.
 *
 * For each seed, a fixed script of draws on a {@code LegacyRandomSource} (what {@code RandomSource.create(seed)}
 * gives every entity and level), each printed as {@code seed step op arg result} with the result's raw
 * bits. The script covers every draw the 26.2 {@code RandomSource} offers, the bounded draw's power-of-two
 * and rejection paths, a {@code fork}, and {@code consumeCount} jumps (the jump-ahead the law takes in
 * O(log k)). Run: {@code NATURE_MAIN=RandomOracle oracles/nature/run.sh}.
 */
public class RandomOracle {
  static int step;
  static void row(long seed, String op, String arg, String result) {
    System.out.println(seed + "\t" + (step++) + "\t" + op + "\t" + arg + "\t" + result);
  }
  static String f(float x) { return String.format("%08x", Float.floatToRawIntBits(x)); }
  static String d(double x) { return String.format("%016x", Double.doubleToRawLongBits(x)); }

  public static void main(String[] args) {
    System.out.println("# source: recording oracles/nature/RandomOracle.java");
    System.out.println("# The 26.2 server jar's LegacyRandomSource, run: what RandomSource.create(seed) gives every entity and level.");
    System.out.println("# seed\tstep\top\targ\tresult (int decimal; long decimal; float/double raw bits hex)");
    long[] seeds = {0L, 1L, -1L, 42L, Long.MIN_VALUE, Long.MAX_VALUE, 0x5DEECE66DL, 8682522807148012L,
        1181783497276652981L, 31L, 62L, 93L, 123456789L, -987654321987L};
    int[] bounds = {1, 2, 3, 4, 5, 7, 10, 16, 20, 100, 120, 1 << 30, Integer.MAX_VALUE, 0x40000001, 1000000007};
    for (long seed : seeds) {
      step = 0;
      RandomSource r = new LegacyRandomSource(seed);
      for (int rep = 0; rep < 3; rep++) {
        row(seed, "nextInt", "-", Integer.toString(r.nextInt()));
        for (int b : bounds) row(seed, "nextIntBound", Integer.toString(b), Integer.toString(r.nextInt(b)));
        row(seed, "nextIntBetween", "-5,9", Integer.toString(r.nextInt(-5, 9)));
        row(seed, "nextIntBetweenInclusive", "3,8", Integer.toString(r.nextIntBetweenInclusive(3, 8)));
        row(seed, "nextLong", "-", Long.toString(r.nextLong()));
        row(seed, "nextBoolean", "-", r.nextBoolean() ? "1" : "0");
        row(seed, "nextFloat", "-", f(r.nextFloat()));
        row(seed, "nextDouble", "-", d(r.nextDouble()));
        row(seed, "nextGaussian", "-", d(r.nextGaussian()));
        row(seed, "nextGaussian", "-", d(r.nextGaussian()));
        row(seed, "triangleDouble", "0.5,2.0", d(r.triangle(0.5, 2.0)));
        row(seed, "triangleFloat", "0.5,2.0", f(r.triangle(0.5f, 2.0f)));
      }
      for (int k : new int[] {0, 1, 2, 3, 17, 1000, 123457}) {
        r.consumeCount(k);
        row(seed, "consumeCountThenInt", Integer.toString(k), Integer.toString(r.nextInt()));
      }
      RandomSource child = r.fork();
      for (int i = 0; i < 4; i++) row(seed, "forkThenInt", Integer.toString(i), Integer.toString(child.nextInt()));
      row(seed, "nextInt", "-", Integer.toString(r.nextInt()));
    }
  }
}
