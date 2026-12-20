// Development-time extraction only. Computes the End's final_density and heightmap from the jar's own code.
import java.io.PrintWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.file.*;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.RandomSource;
import net.minecraft.util.Mth;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.synth.*;

public final class EndHeightmapOracle {
    // FunctionContext implementation
    static class Ctx implements DensityFunction.FunctionContext {
        final int x, y, z;
        Ctx(int x, int y, int z) { this.x = x; this.y = y; this.z = z; }
        public int blockX() { return x; }
        public int blockY() { return y; }
        public int blockZ() { return z; }
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path out = Path.of(args[0]);
        Files.createDirectories(out);

        long seed = 0L;

        // base_3d_noise: old_blended_noise(smear=4.0, xz_factor=80.0, xz_scale=0.25, y_factor=160.0, y_scale=0.25)
        // Seed wiring: legacy_random_source=true -> withNewRandom(new LegacyRandomSource(worldSeed))
        BlendedNoise unseeded = BlendedNoise.createUnseeded(0.25, 0.25, 80.0, 160.0, 4.0);
        BlendedNoise base3d = unseeded.withNewRandom(new LegacyRandomSource(seed));

        // end_islands: EndIslandDensityFunction(worldSeed)
        Class<?> eiClazz = Class.forName("net.minecraft.world.level.levelgen.DensityFunctions$EndIslandDensityFunction");
        Constructor<?> eiCtor = eiClazz.getDeclaredConstructor(long.class);
        eiCtor.setAccessible(true);
        Object endIslands = eiCtor.newInstance(seed);
        Method eiCompute = eiClazz.getDeclaredMethod("compute", DensityFunction.FunctionContext.class);
        eiCompute.setAccessible(true);

        // Cell size from noise settings: size_horizontal=2, size_vertical=1
        // cellWidth = 2 << 2 = 8, cellHeight = 1 << 2 = 4
        int cellWidth = 8, cellHeight = 4;

        // Evaluate the inner density (before `interpolated` and `squeeze`) at a block position.
        // inner = mul(0.64, blend_density(add(-0.234375, mul(grad1, add(0.234375, add(-23.4375, mul(grad2, add(23.4375, sloped_cheese))))))))
        // blend_density is identity in the End (no blending).
        java.util.function.ToDoubleFunction<Ctx> innerDensity = (ctx) -> {
            try {
                double endIslandsVal = (double) eiCompute.invoke(endIslands, ctx);
                double base3dVal = base3d.compute(ctx);
                double slopedCheese = endIslandsVal + base3dVal;

                double y = ctx.y;
                // y_clamped_gradient(from_value=1.0, from_y=56, to_value=0.0, to_y=312)
                double grad2 = Mth.clampedMap(y, 56, 312, 1.0, 0.0);
                double add23 = 23.4375 + slopedCheese;
                double mul2 = grad2 * add23;
                double addM23 = -23.4375 + mul2;
                double add0234 = 0.234375 + addM23;
                // y_clamped_gradient(from_value=0.0, from_y=4, to_value=1.0, to_y=32)
                double grad1 = Mth.clampedMap(y, 4, 32, 0.0, 1.0);
                double mul1 = grad1 * add0234;
                double addM0234 = -0.234375 + mul1;
                return 0.64 * addM0234;
            } catch (Exception e) {
                throw new RuntimeException(e);
            }
        };

        // squeeze(x) = clamp(x,-1,1)/2 - clamp(x,-1,1)^3/24
        java.util.function.DoubleUnaryOperator squeeze = (x) -> {
            double c = Mth.clamp(x, -1.0, 1.0);
            return c / 2.0 - c * c * c / 24.0;
        };

        // Evaluate final_density at block (x,y,z) with cell-based interpolation.
        // The `interpolated` marker wraps the inner density: sample at cell corners, trilinear interp.
        // `squeeze` is outside `interpolated`: applied to the interpolated result.
        java.util.function.ToDoubleFunction<Ctx> finalDensity = (ctx) -> {
            int bx = ctx.x, by = ctx.y, bz = ctx.z;
            // Find the cell containing this block
            int cellX = Math.floorDiv(bx, cellWidth);
            int cellY = Math.floorDiv(by, cellHeight);
            int cellZ = Math.floorDiv(bz, cellWidth);
            // Local coordinates within the cell [0, cellWidth) x [0, cellHeight) x [0, cellWidth)
            double dx = (bx - cellX * cellWidth) / (double) cellWidth;
            double dy = (by - cellY * cellHeight) / (double) cellHeight;
            double dz = (bz - cellZ * cellWidth) / (double) cellWidth;
            // Sample at 8 cell corners
            double[] corners = new double[8];
            for (int i = 0; i < 8; i++) {
                int ox = (i & 1) == 0 ? 0 : 1;
                int oy = (i & 2) == 0 ? 0 : 1;
                int oz = (i & 4) == 0 ? 0 : 1;
                int cx = (cellX + ox) * cellWidth;
                int cy = (cellY + oy) * cellHeight;
                int cz = (cellZ + oz) * cellWidth;
                corners[i] = innerDensity.applyAsDouble(new Ctx(cx, cy, cz));
            }
            // Trilinear interpolation
            double c00 = corners[0] + dx * (corners[1] - corners[0]);
            double c10 = corners[2] + dx * (corners[3] - corners[2]);
            double c01 = corners[4] + dx * (corners[5] - corners[4]);
            double c11 = corners[6] + dx * (corners[7] - corners[6]);
            double c0 = c00 + dy * (c10 - c00);
            double c1 = c01 + dy * (c11 - c01);
            double interp = c0 + dz * (c1 - c0);
            return squeeze.applyAsDouble(interp);
        };

        // Compute heightmap at specific columns: highest Y where final_density > 0
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("heightmap.tsv")))) {
            w.println("# x\tz\theight\tdensity_at_height\tdensity_below");
            int[][] columns = {{0,0}, {16,16}, {3,-1}, {3,0}, {3,1}, {15,15}, {15,16}, {15,17}, {16,15}, {16,17}, {17,15}, {17,16}, {17,17}, {8,8}, {-8,-8}, {4,4}, {-4,4}, {4,-4}, {-4,-4}};
            for (int[] col : columns) {
                int x = col[0], z = col[1];
                int height = -1;
                double densityAtHeight = 0, densityBelow = 0;
                for (int y = 128; y >= 0; y--) {
                    double d = finalDensity.applyAsDouble(new Ctx(x, y, z));
                    if (d > 0) {
                        height = y;
                        densityAtHeight = d;
                        if (y > 0) densityBelow = finalDensity.applyAsDouble(new Ctx(x, y-1, z));
                        break;
                    }
                }
                w.println(x + "\t" + z + "\t" + height + "\t" + Double.toHexString(densityAtHeight) + "\t" + Double.toHexString(densityBelow));
            }
        }

        // Also dump raw density values at key positions for Rust verification
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("density.tsv")))) {
            w.println("# x\ty\tz\tinner\tfinal");
            for (int x = -16; x <= 32; x += 8) {
                for (int z = -16; z <= 32; z += 8) {
                    for (int y = 0; y <= 128; y += 4) {
                        Ctx ctx = new Ctx(x, y, z);
                        double inner = innerDensity.applyAsDouble(ctx);
                        double fin = finalDensity.applyAsDouble(ctx);
                        w.println(x + "\t" + y + "\t" + z + "\t" + Double.toHexString(inner) + "\t" + Double.toHexString(fin));
                    }
                }
            }
        }

        // Dump BlendedNoise values at cell corners for Rust PerlinNoise/BlendedNoise verification
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("blended_corners.tsv")))) {
            w.println("# x\ty\tz\tvalue");
            for (int x = -16; x <= 32; x += 8) {
                for (int z = -16; z <= 32; z += 8) {
                    for (int y = 0; y <= 128; y += 4) {
                        double v = base3d.compute(new Ctx(x, y, z));
                        w.println(x + "\t" + y + "\t" + z + "\t" + Double.toHexString(v));
                    }
                }
            }
        }

        // Dump EndIsland values at cell corners
        try (PrintWriter w = new PrintWriter(Files.newBufferedWriter(out.resolve("end_islands_corners.tsv")))) {
            w.println("# x\ty\tz\tvalue");
            for (int x = -16; x <= 32; x += 8) {
                for (int z = -16; z <= 32; z += 8) {
                    for (int y = 0; y <= 128; y += 4) {
                        double v = (double) eiCompute.invoke(endIslands, new Ctx(x, y, z));
                        w.println(x + "\t" + y + "\t" + z + "\t" + Double.toHexString(v));
                    }
                }
            }
        }

        System.err.println("EndHeightmapOracle: done");
    }
}
