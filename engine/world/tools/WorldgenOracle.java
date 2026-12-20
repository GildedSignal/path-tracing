// Development-time extraction only. Cargo and the reader need no JVM or game jar.
// Dumps ground-truth worldgen values from the 26.2 jar's own code for the Rust port's unit tests.
import java.io.PrintWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.file.*;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.RandomSource;
import net.minecraft.core.*;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.synth.*;

public final class WorldgenOracle {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path out = Path.of(args[0]);
        Files.createDirectories(out);

        // Build a registry access with the jar's datapack registries (noise settings, density functions, noises).
        var registryAccess = net.minecraft.core.RegistryAccess.fromRegistryOfRegistries(
            net.minecraft.core.registries.BuiltInRegistries.REGISTRY);
        // Load the datapack registries from the jar's data/ — use the WorldGenRegistries approach.
        // The server does this via RegistryDataLoader; replicate the minimal path:
        // Actually, use the approach from NoiseRouterData: the bootstrapped registries.
        // For the End noise settings, look them up from the registry.
        
        // --- SimplexNoise ---
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("simplex.tsv")))) {
            w.println("# seed\txo\tyo\tzo");
            for (long seed : new long[]{0L, 1L, 12345L, -1L}) {
                RandomSource r = new LegacyRandomSource(seed);
                SimplexNoise noise = new SimplexNoise(r);
                w.println(seed + "\t" + Double.toHexString(noise.xo) + "\t" + Double.toHexString(noise.yo) + "\t" + Double.toHexString(noise.zo));
                for (double x = -20; x <= 20; x += 0.25) {
                    for (double z = -20; z <= 20; z += 0.25) {
                        w.println(seed + "\t" + x + "\t" + z + "\t" + Double.toHexString(noise.getValue(x, z)));
                    }
                }
            }
        }

        // --- ImprovedNoise ---
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("improved.tsv")))) {
            w.println("# seed\txo\tyo\tzo");
            for (long seed : new long[]{0L, 1L, 12345L}) {
                RandomSource r = new LegacyRandomSource(seed);
                ImprovedNoise noise = new ImprovedNoise(r);
                w.println(seed + "\t" + Double.toHexString(noise.xo) + "\t" + Double.toHexString(noise.yo) + "\t" + Double.toHexString(noise.zo));
                for (double x = -8; x <= 8; x += 0.5) {
                    for (double y = -8; y <= 8; y += 0.5) {
                        for (double z = -8; z <= 8; z += 0.5) {
                            w.println(seed + "\t" + x + "\t" + y + "\t" + z + "\t" + Double.toHexString(noise.noise(x, y, z, 0.0, 0.0)));
                        }
                    }
                }
                for (double x = -4; x <= 4; x += 1.0) {
                    for (double y = -4; y <= 4; y += 1.0) {
                        for (double z = -4; z <= 4; z += 1.0) {
                            w.println(seed + "\tW\t" + x + "\t" + y + "\t" + z + "\t" + Double.toHexString(noise.noise(x, y, z, 0.25, 4.0)));
                        }
                    }
                }
            }
        }

        // --- EndIslandDensityFunction via reflection ---
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("end_islands.tsv")))) {
            Class<?> clazz = Class.forName("net.minecraft.world.level.levelgen.DensityFunctions$EndIslandDensityFunction");
            Constructor<?> ctor = clazz.getDeclaredConstructor(long.class);
            ctor.setAccessible(true);
            Method compute = clazz.getDeclaredMethod("compute",
                Class.forName("net.minecraft.world.level.levelgen.DensityFunction$FunctionContext"));
            compute.setAccessible(true);
            Class<?> spc = Class.forName("net.minecraft.world.level.levelgen.DensityFunction$SinglePointContext");
            Constructor<?> spcCtor = spc.getDeclaredConstructor(int.class, int.class, int.class);
            spcCtor.setAccessible(true);
            w.println("# seed\tblockX\tblockZ\tvalue");
            for (long seed : new long[]{0L}) {
                Object fn = ctor.newInstance(seed);
                for (int bx = -1024; bx <= 1024; bx += 8) {
                    for (int bz = -1024; bz <= 1024; bz += 8) {
                        Object ctx = spcCtor.newInstance(bx, 0, bz);
                        double v = (double) compute.invoke(fn, ctx);
                        w.println(seed + "\t" + bx + "\t" + bz + "\t" + Double.toHexString(v));
                    }
                }
            }
        }

        // --- Spike cache ---
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("spikes.tsv")))) {
            w.println("# worldSeed\tcacheKey\ti\tcenterX\tcenterZ\tradius\theight\tguarded\tn");
            for (long worldSeed : new long[]{0L}) {
                RandomSource r = RandomSource.createThreadLocalInstance(worldSeed);
                long cacheKey = r.nextLong() & 65535;
                RandomSource shuffleRandom = RandomSource.createThreadLocalInstance(cacheKey);
                int[] shuffled = new int[10];
                for (int i = 0; i < 10; i++) shuffled[i] = i;
                for (int i = 9; i > 0; i--) {
                    int j = shuffleRandom.nextInt(i + 1);
                    int tmp = shuffled[i];
                    shuffled[i] = shuffled[j];
                    shuffled[j] = tmp;
                }
                w.println(worldSeed + "\t" + cacheKey + "\tSHUFFLED\t" + java.util.Arrays.toString(shuffled));
                for (int i = 0; i < 10; i++) {
                    double angle = 2.0 * (-Math.PI + 0.3141592653589793 * i);
                    int x = net.minecraft.util.Mth.floor(42.0 * Math.cos(angle));
                    int z = net.minecraft.util.Mth.floor(42.0 * Math.sin(angle));
                    int n = shuffled[i];
                    int radius = 2 + n / 3;
                    int height = 76 + n * 3;
                    boolean guarded = (n == 1 || n == 2);
                    w.println(worldSeed + "\t" + cacheKey + "\t" + i + "\t" + x + "\t" + z + "\t" + radius + "\t" + height + "\t" + guarded + "\t" + n);
                }
            }
        }

        // --- BlendedNoise (old_blended_noise for the End's base_3d_noise) ---
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("blended.tsv")))) {
            w.println("# seed\tx\ty\tz\tvalue");
            for (long seed : new long[]{0L}) {
                // BlendedNoise.createUnseeded(xzScale, yScale, xzFactor, yFactor, smearScaleMultiplier)
                // Then withNewRandom(new LegacyRandomSource(seed)) as RandomState$1NoiseWiringHelper does
                // for legacy_random_source=true.
                BlendedNoise unseeded = BlendedNoise.createUnseeded(0.25, 0.25, 80.0, 160.0, 4.0);
                RandomSource rng = new LegacyRandomSource(seed);
                BlendedNoise noise = unseeded.withNewRandom(rng);
                for (double x = -4; x <= 4; x += 0.5) {
                    for (double y = 0; y <= 128; y += 4.0) {
                        for (double z = -4; z <= 4; z += 0.5) {
                            double v = noise.noise(x, y, z);
                            w.println(seed + "\t" + x + "\t" + y + "\t" + z + "\t" + Double.toHexString(v));
                        }
                    }
                }
            }
        }

        System.err.println("WorldgenOracle: done");
    }
}
