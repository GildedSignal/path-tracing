import java.lang.reflect.Method;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.tags.BlockTags;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.FireBlock;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;

final class JarRules {
    static boolean blocksMotion(BlockState state) { return ModelTable.tag(state, BlockTags.BLOCKS_MOTION); }
    static boolean blocksFluidFlow(BlockState state) { return ModelTable.tag(state, BlockTags.BLOCKS_FLUID_FLOW); }
    static boolean hasFluidAdmissionTag() { return true; }
    static boolean washedAway(BlockState state) { return ModelTable.tag(state, BlockTags.WASHED_AWAY_BY_FLUIDS); }
    // 26.3's default `isSuffocating` predicate reads the `#causes_suffocation` tag at runtime
    // (`Properties.lambda$new$5`: tag && full collision shape), and the extractor runs with runtime
    // tags unbound, so the jar cannot answer it here. A block with an explicit predicate answers
    // unbound (`Blocks.always`/`never`, the piston's `!EXTENDED`, the shulker box's `isClosed`
    // probe — no tag reads in any of them), so keep the jar's dispatch for those and compose only
    // the default predicate: the tag half from the tag JSON closure (`ModelTable.tag`, as
    // blocksMotion above), the shape half from the jar, the same composition the predicate makes.
    private static java.lang.reflect.Field SUFFOCATING;
    private static Class<?> DEFAULT_SUFFOCATING;
    static boolean suffocating(BlockState state, BlockGetter level, BlockPos pos) {
        try {
            if (SUFFOCATING==null) {
                SUFFOCATING=BlockBehaviour.Properties.class.getDeclaredField("isSuffocating");
                SUFFOCATING.setAccessible(true);
                DEFAULT_SUFFOCATING=SUFFOCATING.get(BlockBehaviour.Properties.of()).getClass();
            }
            if (SUFFOCATING.get(state.getBlock().properties()).getClass()!=DEFAULT_SUFFOCATING)
                return state.isSuffocating(level, pos);
            return ModelTable.tag(state, BlockTags.CAUSES_SUFFOCATION) && state.isCollisionShapeFullBlock(level, pos);
        } catch (ReflectiveOperationException e) { throw new AssertionError("suffocating",e); }
    }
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
