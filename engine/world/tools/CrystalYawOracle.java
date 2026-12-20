// Development-time extraction only. Computes crystal yaws from the jar's own WorldgenRandom chain.
import java.io.PrintWriter;
import java.nio.file.*;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.levelgen.*;

public final class CrystalYawOracle {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path out = Path.of(args[0]);
        Files.createDirectories(out);

        long levelSeed = 0L;

        // Spike positions for seed 0 (from spikes.tsv: shuffled=[6,5,1,7,3,9,0,2,4,8])
        int[] shuffled = {6,5,1,7,3,9,0,2,4,8};

        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("crystal_yaws.tsv")))) {
            w.println("# spikeIndex\tcenterX\tcenterZ\tchunkBlockX\tchunkBlockZ\tdecorationSeed\tyawBits\tyaw");
            for (int i = 0; i < 10; i++) {
                double angle = 2.0 * (-Math.PI + 0.3141592653589793 * i);
                int centerX = net.minecraft.util.Mth.floor(42.0 * Math.cos(angle));
                int centerZ = net.minecraft.util.Mth.floor(42.0 * Math.sin(angle));
                // isCenterWithinChunk: blockToSectionCoord(centerX) == blockToSectionCoord(originX)
                int chunkX = centerX >> 4;
                int chunkZ = centerZ >> 4;
                int blockX = chunkX * 16;  // SectionPos.of(chunkPos, minY).origin().getX()
                int blockZ = chunkZ * 16;

                // applyBiomeDecoration: new WorldgenRandom(new XoroshiroRandomSource(generateUniqueSeed()))
                // The unique seed is immediately overwritten by setDecorationSeed's first setSeed call.
                WorldgenRandom random = new WorldgenRandom(new XoroshiroRandomSource(0L));
                long decorationSeed = random.setDecorationSeed(levelSeed, blockX, blockZ);
                // setFeatureSeed(decorationSeed, featureIndex=1, step=4 /* SURFACE_STRUCTURES */)
                // featureIndex=1 comes from FeatureSorter's indexMapping for end_spike in step 4.
                random.setFeatureSeed(decorationSeed, 1, 4);
                // placeSpike: random.nextFloat() * 360.0f — the ONLY random draw in placeSpike
                float yaw = random.nextFloat() * 360.0f;
                int yawBits = Float.floatToRawIntBits(yaw);
                w.println(i + "\t" + centerX + "\t" + centerZ + "\t" + blockX + "\t" + blockZ
                    + "\t" + decorationSeed + "\t" + Integer.toHexString(yawBits) + "\t" + yaw);
            }
        }

        // Also dump the intermediate xoroshiro states for unit testing
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("xoroshiro.tsv")))) {
            w.println("# seed\tstep\tnextLong");
            for (long seed : new long[]{0L, 1L, 12345L, -1L, 20792L}) {
                XoroshiroRandomSource r = new XoroshiroRandomSource(seed);
                for (int step = 0; step < 10; step++) {
                    w.println(seed + "\t" + step + "\t" + r.nextLong());
                }
            }
        }

        // Dump WorldgenRandom.setDecorationSeed intermediate values
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("decoration_seed.tsv")))) {
            w.println("# levelSeed\tblockX\tblockZ\tdecorationSeed");
            long[][] cases = {
                {0L, 32, 0}, {0L, 32, 16}, {0L, 0, 32}, {0L, -16, 32}, {0L, -48, 16},
                {0L, -48, -16}, {0L, -48, -32}, {0L, -16, -48}, {0L, 0, -48}, {0L, 32, -32},
                {1L, 0, 0}, {12345L, 16, -16},
            };
            for (long[] c : cases) {
                WorldgenRandom random = new WorldgenRandom(new XoroshiroRandomSource(0L));
                long ds = random.setDecorationSeed(c[0], (int)c[1], (int)c[2]);
                w.println(c[0] + "\t" + (int)c[1] + "\t" + (int)c[2] + "\t" + ds);
            }
        }

        System.err.println("CrystalYawOracle: done");
    }
}
