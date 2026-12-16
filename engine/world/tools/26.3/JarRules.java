import java.lang.reflect.Method;
import net.minecraft.core.HolderLookup;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.tags.BlockTags;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.FireBlock;
import net.minecraft.world.level.block.state.BlockState;

final class JarRules {
    static boolean blocksMotion(BlockState state) { return ModelTable.tag(state, BlockTags.BLOCKS_MOTION); }
    static boolean blocksFluidFlow(BlockState state) { return ModelTable.tag(state, BlockTags.BLOCKS_FLUID_FLOW); }
    static boolean hasFluidAdmissionTag() { return true; }
    static boolean washedAway(BlockState state) { return ModelTable.tag(state, BlockTags.WASHED_AWAY_BY_FLUIDS); }
    static boolean halvesFallDistance(Block block) {
        float reduction = block.getFallDistanceReduction();
        if (reduction == 0.0f) return false;
        if (reduction == 0.5f) return true;
        throw new ModelTable.Refused("fall distance reduction " + reduction);
    }
    static HolderLookup.Provider components() { return VanillaRegistries.createWorldLookup(); }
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
}
