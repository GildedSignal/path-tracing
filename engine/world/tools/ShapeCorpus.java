// ShapeCorpus: the collision corpus the sweep kernel is witnessed against, generated from the jar.
//
// usage: java -cp <game jar + libraries> ShapeCorpus <intersections.tsv out> <shapes.tsv out>
//
// Two tables, one seeded draw stream (`new Random(262)`), in the order `engine/probes/JarOracle.java`
// first drew them: `intersections.tsv` (512 rows of `BlockGetter.forEachBlockIntersectedBetween`)
// consumes the stream first, then `shapes.tsv` (1,024 rows of `Shapes.collide` over three boxed
// shapes and a body) reads it on. The pair is regenerated together, per release: the rows are the
// jar's own arithmetic, so a release that changes `Shapes.collide` shows here as differing rows.
//
// Each table opens with its provenance line, cited from this jar's own classfile (the method's
// bytecode extent), then the rows: hex bits of the f64 inputs, tab-separated for shapes, space-
// separated before the `|` for intersections. Every line ends CRLF, the dialect the checked-in
// witnesses carry.
import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Random;
import net.minecraft.core.Direction;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.BooleanOp;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

public class ShapeCorpus {
    // The cite, generated: the member's whole extent in this jar, as ModelTable.cite writes it.
    static String cite(Class<?> c, String name) throws IOException {
        byte[] bytes;
        try (var in = ClassLoader.getSystemResourceAsStream(c.getName().replace('.', '/') + ".class")) { bytes = in.readAllBytes(); }
        var found = java.lang.classfile.ClassFile.of().parse(bytes).methods().stream().filter(m -> m.methodName().equalsString(name)).toList();
        if (found.size() != 1) throw new IllegalStateException(c.getSimpleName() + "." + name + " has " + found.size() + " bodies");
        int length = ((java.lang.classfile.attribute.CodeAttribute) found.get(0).code().orElseThrow()).codeLength();
        return "# source: jar " + net.minecraft.SharedConstants.getCurrentVersion().name() + " " + c.getSimpleName() + "." + name + " 0-" + (length - 1);
    }

    static String bits(double d) { return String.format("%016x", Double.doubleToRawLongBits(d)); }

    // The pair, in the draw order JarOracle defined: intersections first, then shapes, one stream.
    public static void writePair(Random rng, BufferedWriter intersections, BufferedWriter shapes) throws IOException {
        for (int n = 0; n < 512; n++) {
            Vec3 from = new Vec3((rng.nextInt(40) - 20) / 16.0, (rng.nextInt(40) - 20) / 16.0, (rng.nextInt(40) - 20) / 16.0);
            Vec3 delta = new Vec3((rng.nextInt(400) - 200) / 16.0, (rng.nextInt(400) - 200) / 16.0, (rng.nextInt(400) - 200) / 16.0);
            if (n % 4 == 0) delta = new Vec3(delta.x, 0, 0);
            if (n % 4 == 1) delta = Vec3.ZERO;
            Vec3 to = from.add(delta);
            double radius = 0.6f / 2.0f;
            AABB bounds = new AABB(to.x - radius, to.y, to.z - radius, to.x + radius, to.y + 1.8f, to.z + radius).deflate(1.0e-5f);
            for (double d : new double[] { from.x, from.y, from.z, to.x, to.y, to.z, bounds.minX, bounds.minY, bounds.minZ, bounds.maxX, bounds.maxY, bounds.maxZ }) {
                intersections.write(bits(d) + " ");
            }
            intersections.write("|");
            net.minecraft.world.level.BlockGetter.forEachBlockIntersectedBetween(from, to, bounds, (p, step) -> {
                try { intersections.write(p.getX() + "," + p.getY() + "," + p.getZ() + "," + step + ";"); } catch (IOException e) { throw new RuntimeException(e); }
                return true;
            });
            intersections.write("\r\n");
        }
        for (int n = 0; n < 1024; n++) {
            double[] a = new double[6];
            for (int j = 0; j < 3; j++) { a[j] = (rng.nextInt(40) - 20) / 16.0; a[j + 3] = a[j] + (j == 1 ? 1.8f : 0.6f); }
            AABB body = new AABB(a[0], a[1], a[2], a[3], a[4], a[5]);
            double[] v = new double[3];
            for (int j = 0; j < 3; j++) v[j] = (rng.nextInt(40) - 20) / 16.0;
            if (n % 4 == 0) v[2] = v[0];
            Vec3 wanted = new Vec3(v[0], v[1], v[2]);
            double[] box = new double[18];
            VoxelShape shape = Shapes.empty();
            for (int k = 0; k < 3; k++) {
                for (int j = 0; j < 3; j++) { box[k * 6 + j] = (rng.nextInt(32) - 16) / 8.0; box[k * 6 + j + 3] = box[k * 6 + j] + (rng.nextInt(8) + 1) / 8.0; }
                shape = Shapes.or(shape, Shapes.box(box[k * 6], box[k * 6 + 1], box[k * 6 + 2], box[k * 6 + 3], box[k * 6 + 4], box[k * 6 + 5]));
            }
            if (n >= 512) {
                double offset = 1.0 + (n % 16 - 8) * 2.5e-8;
                a = new double[] { offset, 0, 0, offset + 0.6f, 1.8f, 0.6f };
                body = new AABB(a[0], a[1], a[2], a[3], a[4], a[5]);
                shape = Shapes.block();
                for (int k = 0; k < 3; k++) {
                    for (int j = 0; j < 3; j++) { box[k * 6 + j] = 0; box[k * 6 + j + 3] = 1; }
                }
            }
            Vec3 result = Vec3.ZERO;
            for (Direction.Axis axis : Direction.axisStepOrder(wanted)) {
                double distance = wanted.get(axis);
                if (distance != 0) result = result.with(axis, Shapes.collide(axis, body.move(result), List.of(shape), distance));
            }
            for (double d : a) shapes.write(bits(d) + "\t");
            for (double d : v) shapes.write(bits(d) + "\t");
            for (double d : box) shapes.write(bits(d) + "\t");
            for (double d : new double[] { result.x, result.y, result.z }) shapes.write(bits(d) + "\t");
            boolean overlap = Shapes.joinIsNotEmpty(shape, Shapes.create(body), BooleanOp.AND);
            shapes.write(bits(overlap ? 1.0 : 0.0));
            shapes.write("\r\n");
        }
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        try (BufferedWriter intersections = Files.newBufferedWriter(Path.of(args[0]));
             BufferedWriter shapes = Files.newBufferedWriter(Path.of(args[1]))) {
            intersections.write(cite(net.minecraft.world.level.BlockGetter.class, "forEachBlockIntersectedBetween") + "\r\n");
            shapes.write(cite(Shapes.class, "collide") + "\r\n");
            writePair(new Random(262), intersections, shapes);
        }
    }
}