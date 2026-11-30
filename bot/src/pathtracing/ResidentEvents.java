package pathtracing;

import net.minecraft.world.phys.Vec3;

/** Packet hooks preserve observed bits and times; shared comparison is slice F. */
public final class ResidentEvents {
    public static void observe(String kind) { ResidentRunner.event(kind); }

    public static void observeMotion(Vec3 before, Vec3 after) {
        ResidentRunner.motion(before, after);
    }

    private ResidentEvents() { }
}
