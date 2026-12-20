// DaylightCertificate: the daylight detector's certificate table, generated from the jar.
//
// usage: java -cp <game jar + libraries> DaylightCertificate <daylight.tsv out>
//
// `DaylightDetectorBlock.updateSignalStrength`'s arithmetic (read off this jar's bytecode: the sky
// brightness, the sun angle blended a fifth of the way to the phase's target, `Mth.cos`, `Math.round`,
// clamp 0..15) marched forward one sine-table entry at a time through one full turn, per witness key,
// exactly as `engine/law/src/redstone.rs`'s `daylight_schedule::schedule` marches it. The rows are the
// angles at which the output changes, so a release that changes the expression shows here as differing
// rows; the key list is the witness's coverage (extremes: full sky, dark, inverted, mid levels), held
// here because the table's shape is the witness's choice, not the jar's.
//
// The strength arithmetic goes through the jar's own `Mth.cos` and `Mth.clamp`; the round is the law's
// `math::round` (`floor((double)x + 0.5)`), which the checked-in table already agrees with. Every line
// ends CRLF, the dialect the checked-in witness carries. The provenance cite names the method's whole
// body, generated from this jar's classfile like every other table's cite.
import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.util.Mth;

public class DaylightCertificate {
    // The witness's keys: sky access, weather darken, inverted, the angle the march starts from.
    static final int[][] KEYS = {
        { 0, 0, 0, 0 }, { 0, 0, 0, 90 }, { 0, 0, 1, 0 }, { 0, 0, 1, 270 },
        { 15, 0, 0, 0 }, { 15, 0, 0, 90 }, { 15, 0, 0, 270 }, { 15, 0, 1, 0 }, { 15, 0, 1, 180 },
        { 15, 4, 0, 0 }, { 15, 4, 1, 0 },
        { 12, 0, 0, 0 }, { 12, 0, 0, 90 }, { 12, 0, 0, 180 }, { 12, 0, 0, 270 }, { 12, 0, 1, 0 },
        { 8, 0, 0, 0 }, { 8, 0, 0, 90 }, { 8, 0, 0, 180 }, { 8, 0, 1, 0 }, { 8, 0, 1, 90 },
        { 4, 0, 0, 0 }, { 4, 0, 0, 45 }, { 4, 0, 0, 180 }, { 4, 0, 1, 0 }, { 4, 0, 1, 90 },
        { 1, 0, 0, 0 }, { 1, 0, 0, 180 },
        { 15, 15, 0, 0 },
    };

    static final float TURN_DEG = 360.0f;
    static final float STEP_DEG = TURN_DEG / 65536.0f;

    // `daylight::update_signal_strength`: the jar's expression, with the law's round.
    static int strength(int skyBrightness, float sunAngleDeg, boolean inverted) {
        int i = skyBrightness;
        float angle = sunAngleDeg * 0.017453292f;
        if (inverted) {
            i = 15 - i;
        } else if (i > 0) {
            float target = angle < 3.1415927f ? 0.0f : 6.2831855f;
            angle += (target - angle) * 0.2f;
            float product = (float) i * Mth.cos((double) angle);
            i = (int) Math.floor((double) product + 0.5);
        }
        return Mth.clamp(i, 0, 15);
    }

    static float wrapTurn(float angle) {
        while (angle >= TURN_DEG) angle -= TURN_DEG;
        while (angle < 0.0f) angle += TURN_DEG;
        return angle;
    }

    static String bits(double d) { return String.format("%016x", Double.doubleToRawLongBits(d)); }

    // The cite, generated: the member's whole extent in this jar, as ModelTable.cite writes it.
    static String cite(Class<?> c, String name) throws IOException {
        byte[] bytes;
        try (var in = ClassLoader.getSystemResourceAsStream(c.getName().replace('.', '/') + ".class")) { bytes = in.readAllBytes(); }
        var found = java.lang.classfile.ClassFile.of().parse(bytes).methods().stream().filter(m -> m.methodName().equalsString(name)).toList();
        if (found.size() != 1) throw new IllegalStateException(c.getSimpleName() + "." + name + " has " + found.size() + " bodies");
        int length = ((java.lang.classfile.attribute.CodeAttribute) found.get(0).code().orElseThrow()).codeLength();
        return "0-" + (length - 1);
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        String version = net.minecraft.SharedConstants.getCurrentVersion().name();
        String extent = cite(net.minecraft.world.level.block.DaylightDetectorBlock.class, "updateSignalStrength");
        try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[0]))) {
            out.write("# source: jar " + version + " DaylightDetectorBlock.updateSignalStrength " + extent + "\r\n");
            out.write("# DaylightDetectorBlock.updateSignalStrength (bytecode at " + extent + ") as a certificate: the\r\n");
            out.write("# sun angles at which the output changes, marched forward one sine-table entry at a time\r\n");
            out.write("# from the current angle through one full turn, so a change can be missed by neither side.\r\n");
            out.write("# A count of 0 is the certificate of emptiness: the output is constant for the whole turn.\r\n");
            out.write("# columns: sky_access darken inverted from_deg_bits count first_angle_bits first_level last_level\r\n");
            out.write("# strength = updateSignalStrength(sky_access - darken, angle, inverted); the law's port is\r\n");
            out.write("# daylight::update_signal_strength in engine/law/src/redstone.rs, and the step grid is\r\n");
            out.write("# engine/law/src/sin.bin (dumped from this jar's Mth.SIN).\r\n");
            out.write("# provenance: derived - re-derived from the jar's own Mth.cos and the Mojang expression, not\r\n");
            out.write("#   from the law under test; the arithmetic is the f32 one (Mth.cos table index\r\n");
            out.write("#   (angle * 10430.378 + 16384) & 65535, round = floor(x + 0.5), clamp 0..15).\r\n");
            for (int[] key : KEYS) {
                int sky = key[0], darken = key[1];
                boolean inverted = key[2] != 0;
                float from = key[3];
                int brightness = sky - darken;
                // The march, as daylight_schedule::schedule runs it: one sine-table entry a step.
                float[] changeAngle = new float[64];
                int[] changeLevel = new int[64];
                int len = 0;
                int level = strength(brightness, from, inverted);
                for (int i = 1; i <= 65536; i++) {
                    float angle = wrapTurn(from + (float) i * STEP_DEG);
                    int next = strength(brightness, angle, inverted);
                    if (next != level) {
                        changeAngle[len] = angle;
                        changeLevel[len] = next;
                        len++;
                        level = next;
                    }
                }
                int held = len == 0 ? strength(brightness, from, inverted) : changeLevel[len - 1];
                StringBuilder row = new StringBuilder();
                row.append(sky).append('\t').append(darken).append('\t').append(key[2]).append('\t');
                row.append(bits((double) from)).append('\t').append(len).append('\t');
                if (len == 0) {
                    row.append("-\t-\t");
                } else {
                    row.append(bits((double) changeAngle[0])).append('\t').append(changeLevel[0]).append('\t');
                }
                row.append(held);
                out.write(row.toString());
                out.write("\r\n");
            }
        }
        System.err.println(KEYS.length + " certificate rows");
    }
}