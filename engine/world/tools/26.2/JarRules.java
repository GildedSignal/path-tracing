import java.lang.reflect.Method;
import net.minecraft.core.HolderLookup;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.FireBlock;
import net.minecraft.world.level.block.state.BlockState;

final class JarRules {
    static boolean blocksMotion(BlockState state) { return state.blocksMotion(); }
    static boolean blocksFluidFlow(BlockState state) { return blocksMotion(state); }
    static boolean hasFluidAdmissionTag() { return false; }
    static boolean washedAway(BlockState state) { throw new AssertionError("no vanilla fluid admission tag"); }
    static boolean halvesFallDistance(Block block) { return block instanceof BedBlock; }
    // A fire's two answers are private to `FireBlock` and keyed by block, not by state: read the
    // fire's own tables once. `{ignite, burn}`, the pair `bootStrap`'s registrations leave behind.
    private static Method IGNITE, BURN;
    static int[] fireOdds(BlockState state) {
        try {
            if (IGNITE==null) {
                IGNITE=FireBlock.class.getDeclaredMethod("getIgniteOdds",BlockState.class); IGNITE.setAccessible(true);
                BURN=FireBlock.class.getDeclaredMethod("getBurnOdds",BlockState.class); BURN.setAccessible(true);
            }
            return new int[]{(int)IGNITE.invoke(Blocks.FIRE,state),(int)BURN.invoke(Blocks.FIRE,state)};
        } catch (ReflectiveOperationException e) { throw new AssertionError("fire odds",e); }
    }
    static HolderLookup.Provider components() { return VanillaRegistries.createLookup(); }
}
