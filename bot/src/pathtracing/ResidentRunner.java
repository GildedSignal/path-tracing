package pathtracing;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.world.phys.Vec3;

/** A-only legacy_sentence_adapter consumer; F owns the eventual word runner. */
final class ResidentRunner {
    private static final long SUPERSEDED_PLAN = 7;
    private static final long NEEDS_OBSERVATION = 8;
    private static final long[] EMPTY = new long[0];
    private static final List<String> FACES = List.of("down","up","north","south","west","east");
    private static long version, issue, activeIssue, requestedRevision, requestedLawRevision;
    private static BlockPos pending, activeGoal;
    private static BlockPos observationNeed;
    private static long observationRevision;
    private static boolean observationSaid;
    private static String activeFace;
    // B's face as Direction.get3DDataValue(), or -1 for any face.
    private static int pendingFace = -1, retries;
    private static boolean pendingSettle, activeSettle;
    private static boolean waiting;
    private static long thinkingSince, thinkingSaid;
    private static boolean executing;
    private static int scheduledTicks;
    private record Interruption(String kind, long session, long revision, int inventory, long[] state) {
        @Override public boolean equals(Object other) {
            return other instanceof Interruption o && session == o.session && revision == o.revision && inventory == o.inventory
                && kind.equals(o.kind) && Arrays.equals(state, o.state);
        }
        @Override public int hashCode() {
            return 31 * java.util.Objects.hash(kind, session, revision, inventory) + Arrays.hashCode(state);
        }
    }
    private static final java.util.Set<Interruption> interruptions = new java.util.HashSet<>();
    static void playbackEnded() {
        // A replan retires the inputs before asking for a new sentence to the same goal.
        if (!executing) return;
        executing = false;
        actions.clear();
        if (observationNeed == null) activeGoal = null;
        scheduledTicks = 0;
        interruptions.clear();
    }
    // The plan's corridor in x and z, as the planner reads it: a block edit inside it can change the plan; new chunks cannot.
    private static int[] corridor = new int[4];
    // The plan's own edits echo from the server. Other edits in the corridor reopen the goal.
    private static final List<KitAction> actions = new ArrayList<>();
    private static int stalls;
    private static int predictedT = -1;
    /** Predicted ticks T from the last accepted native plan; clears on read. */
    static int takePredictedT() { int t = predictedT; predictedT = -1; return t; }
    private static final java.util.Map<BlockPos, net.minecraft.world.level.block.state.BlockState> before = new java.util.LinkedHashMap<>();
    /** The cells the plans edited that do not hold their state from before the first edit; forgets them. */
    static java.util.Map<BlockPos, net.minecraft.world.level.block.state.BlockState> takeUnrestored(Minecraft mc) {
        var out = new java.util.LinkedHashMap<BlockPos, net.minecraft.world.level.block.state.BlockState>();
        if (mc.level != null) before.forEach((p, s) -> { if (mc.level.getBlockState(p) != s) out.put(p, s); });
        before.clear();
        return out;
    }
    static void sourceChanged(long[] data) {
        if (!executing || data[0] != 2 || data[3] < corridor[0] || data[3] > corridor[2] || data[5] < corridor[1] || data[5] > corridor[3]) return;
        if (KitAction.ours(actions, Recorder.planTick() - 1, (int) data[3], (int) data[4], (int) data[5])) return;
        var mc = Minecraft.getInstance();
        String cause = "block at " + data[3] + " " + data[4] + " " + data[5];
        if (retryInterrupted(mc, cause, PlayerSnapshot.observed(mc))) {
            Bot.reply(mc, "Replanning: " + cause + " changed inside the plan's corridor.");
        } else {
            cancel(mc);
            Bot.reply(mc, "Stopped: repeated " + cause + " change at the same observed state.");
        }
    }
    /** The kit actions due at plan tick `t`; false holds the tick (a break still mining). */
    static boolean act(Minecraft mc, int t) {
        for (KitAction a : actions) {
            if (t < a.tick() || t >= a.tick() + a.hold()) continue;
            if (a.perform(mc, t - a.tick(), before)) { stalls = 0; continue; }
            int maxStalls = a.opcode() == KitAction.PLACE ? 35 : 8;
            if (++stalls > maxStalls) {
                cancel(mc); TickInput.release(mc);
                String what = a.opcode() == KitAction.PLACE ? " did not place in time." : " did not break in time.";
                Bot.reply(mc, "Stopped: the block at " + a.x() + " " + a.y() + " " + a.z() + what);
            }
            return false;
        }
        return true;
    }
    static void motion(Vec3 before, Vec3 after) {
        if (before != null && sameBits(before.x, after.x) && sameBits(before.y, after.y) && sameBits(before.z, after.z)) {
            event("motion-echo");
            return;
        }
        if (HopCapture.ENABLED && before != null && NativeChannel.loadFailure() == null) {
            long at = NativeChannel.clock()[0];
            HopCapture.hop("motion-before", version, issue, at, motionBits(before));
            HopCapture.hop("motion-after", version, issue, at, motionBits(after));
        }
        event("motion");
    }

    private static boolean sameBits(double before, double after) {
        return Double.doubleToRawLongBits(before) == Double.doubleToRawLongBits(after);
    }

    private static long[] motionBits(Vec3 motion) {
        return new long[] { Double.doubleToRawLongBits(motion.x), Double.doubleToRawLongBits(motion.y), Double.doubleToRawLongBits(motion.z) };
    }

    static void event(String kind) {
        var mc = Minecraft.getInstance();
        if (mc.player == null || mc.level == null || NativeChannel.loadFailure() != null || ResidentSource.session == 0) return;
        StateBits.Observation observation = PlayerSnapshot.observed(mc);
        long at = NativeChannel.clock()[0];
        long[] reply = NativeChannel.ObserveEvent(new long[]{1,version,at,ResidentSource.session,ResidentSource.revision},observation.bits(),observation.known(),observation.provenance());
        HopCapture.hop("observe-"+kind,version,issue,at,reply);
        HopCapture.hop("observation-bits-"+kind,version,issue,at,observation.bits());
        HopCapture.hop("observation-known-"+kind,version,issue,at,observation.known());
        HopCapture.hop("observation-provenance-"+kind,version,issue,at,observation.provenance());
        // Only events that move the body stop playback; data echoes (entity data, attributes, health and food) are recorded above.
        if (executing && java.util.Set.of("explosion","motion","position","rotation").contains(kind)) {
            if (retryInterrupted(mc, kind, observation)) { Bot.reply(mc, "Replanning: moved by " + kind + " (" + retries + ")."); return; }
            cancel(mc); TickInput.release(mc);
            Bot.reply(mc, "Stopped: " + kind + " returned to the same observed state.");
        }
    }
    static void request(Minecraft mc, BlockPos goal, String face, long issuance) {
        request(mc, goal, face, issuance, false);
    }
    static void request(Minecraft mc, BlockPos goal, String face, long issuance, boolean settle) {
        int faceIndex = -1;
        if (face != null) {
            faceIndex = FACES.indexOf(face);
            if (faceIndex < 0) { cancel(mc); Bot.reply(mc,"Invalid goal face: " + face); return; }
        }
        cancelInternal(mc); retries = 0; interruptions.clear();
        activeGoal = goal.immutable(); activeFace = face; activeSettle = settle; activeIssue = issuance;
        pending = activeGoal; pendingFace = faceIndex; pendingSettle = settle; issue = issuance;
        if (NativeChannel.loadFailure() != null) {
            pending = null; activeGoal = null; Bot.reply(mc,"Native channel refused: " + NativeChannel.loadFailure());
        }
    }
    private static boolean retryInterrupted(Minecraft mc, String kind, StateBits.Observation observation) {
        var bits = observation.bits();
        var key = new Interruption(kind, ResidentSource.session, ResidentSource.lawRevision,
            mc.player.getInventory().getTimesChanged(), Arrays.copyOfRange(bits, 1, bits.length));
        if (!interruptions.add(key) || !retryActive(mc)) return false;
        retries++;
        return true;
    }
    private static boolean retryActive(Minecraft mc) {
        if (activeGoal == null) return false;
        int faceIndex = activeFace == null ? -1 : FACES.indexOf(activeFace);
        cancelInternal(mc);
        pending = activeGoal; pendingFace = faceIndex; pendingSettle = activeSettle; issue = activeIssue;
        return true;
    }
    static void cancel(Minecraft mc) {
        activeGoal = null; activeFace = null; activeSettle = false; retries = 0; interruptions.clear();
        cancelInternal(mc);
    }
    private static void cancelInternal(Minecraft mc) {
        observationNeed = null;
        version++; pending = null; pendingSettle = false; waiting = false; executing = false; actions.clear(); scheduledTicks = 0;
        if (NativeChannel.loadFailure() == null) NativeChannel.Cancel(version);
        Recorder.cancelPlan(mc);
    }
    // At a witnessed standstill, the next request uses the actual arrival.
    private static void watchObservation(long[] wire, int at) {
        observationRevision = wire[at];
        observationNeed = new BlockPos((int)wire[at+1], (int)wire[at+2], (int)wire[at+3]);
        observationSaid = false;
    }
    static void tick(Minecraft mc) {
        if (mc.player == null || mc.level == null || NativeChannel.loadFailure() != null) return;
        // LocalPlayer.tick returns before reading inputs until the client has loaded.
        if (!mc.player.connection.hasClientLoaded()) {
            if (executing && !retryActive(mc)) cancel(mc);
            return;
        }
        if (observationNeed != null && !executing && !waiting && pending == null) {
            if (ResidentSource.receivedRevision(observationNeed) <= observationRevision) {
                if (!observationSaid) {
                    observationSaid = true;
                    Bot.reply(mc, "Waiting for observed terrain near " + observationNeed.toShortString() + ".");
                }
                return;
            }
            if (!retryActive(mc)) cancel(mc);
        }
        long[] answer = null;
        if (pending != null) {
            ResidentSource.syncLoaded(mc);
            ResidentSource.difficulty(mc);
            long received = NativeChannel.clock()[0];
            StateBits.Observation observation = PlayerSnapshot.observed(mc);
            HopCapture.hop("request-observation-bits",version,issue,received,observation.bits());
            HopCapture.hop("request-observation-known",version,issue,received,observation.known());
            HopCapture.hop("request-observation-provenance",version,issue,received,observation.provenance());
            long[] meta = PlayerSnapshot.context(mc,received);
            HopCapture.hop("request-context",version,issue,received,meta);
            BlockPos goal = pending; pending = null;
            BlockPos at = mc.player.blockPosition();
            corridor = new int[]{Math.min(at.getX(),goal.getX())-2,Math.min(at.getZ(),goal.getZ())-2,Math.max(at.getX(),goal.getX())+2,Math.max(at.getZ(),goal.getZ())+2};
            requestedRevision = ResidentSource.revision;
            requestedLawRevision = ResidentSource.lawRevision;
            long[] goalWire = pendingSettle
                ? new long[]{goal.getX(), goal.getY(), goal.getZ(), pendingFace < 0 ? 6 : pendingFace, 1}
                : (pendingFace < 0 ? new long[]{goal.getX(), goal.getY(), goal.getZ()} : new long[]{goal.getX(), goal.getY(), goal.getZ(), pendingFace});
            long[] reqAnswer = NativeChannel.RequestGoal(observation.bits(),observation.known(),observation.provenance(),meta,goalWire,issue,version);
            HopCapture.hop("mod-request",version,issue,received,reqAnswer);
            waiting = reqAnswer[0] == 0;
            if (!waiting) { activeGoal = null; refuse(mc,reqAnswer); return; }
            for (int wait = 0; wait < 12; wait++) {
                long[] quick = NativeChannel.ObserveEvent(new long[]{0,version},EMPTY,EMPTY,EMPTY);
                if (quick[0] != 0) { answer = quick; break; }
                try { Thread.sleep(1); } catch (InterruptedException ignored) { Thread.currentThread().interrupt(); break; }
            }
        }
        if (executing) {
            for (int n = 0; n < 8; n++) {
                long[] app = NativeChannel.ObserveEvent(new long[]{0, version}, EMPTY, EMPTY, EMPTY);
                if (app[0] == 0) break;
                // The next part could not be planned: the part in hand plays out, and the reason is said.
                if (app[0] == 3 && app[1] == version) { refuse(mc, app); continue; }
                if (app[0] == NEEDS_OBSERVATION && app[1] == version && app.length == 6) {
                    watchObservation(app, 2);
                    continue;
                }
                if ((app[0] == 5 || app[0] == 6) && app[1] == version && app.length >= 8) {
                    int tickOffset = Math.toIntExact(app[2]);
                    int moreCount = Math.toIntExact(app[3]);
                    int inEnd = 4 + moreCount * 3;
                    int moreKits = app[0] == 6 && app.length > inEnd ? Math.toIntExact(app[inEnd]) : 0;
                    int hullAt = app[0] == 6 ? inEnd + 1 + moreKits * KitAction.WORDS : inEnd;
                    boolean frontier = app.length == hullAt + 8;
                    if (tickOffset != scheduledTicks || (app.length != hullAt + 4 && !frontier)) {
                        if (retryInterrupted(mc, "plan part", PlayerSnapshot.observed(mc))) { Bot.reply(mc, "Replanning: a plan part did not line up (" + retries + ")."); return; }
                        cancel(mc); TickInput.release(mc); Bot.reply(mc, "Stopped: plan parts kept not lining up."); return;
                    }
                    ArrayList<TickInput> more = new ArrayList<>(moreCount);
                    for (int i = 4; i < inEnd; i += 3) {
                        long keys = app[i];
                        more.add(new TickInput((keys&1)!=0,(keys&2)!=0,(keys&4)!=0,(keys&8)!=0,(keys&16)!=0,(keys&32)!=0,(keys&64)!=0,
                            Float.intBitsToFloat((int)app[i+1]),Float.intBitsToFloat((int)app[i+2])));
                    }
                    Recorder.appendPlan(more);
                    if (moreKits > 0) {
                        List<KitAction> added = KitAction.read(app, inEnd + 1, moreKits);
                        for (KitAction a : added) for (int dy = -1; dy <= 1; dy++) {
                            BlockPos p = new BlockPos(a.x(), a.y() + dy, a.z());
                            if (dy == 0 || a.opcode() == KitAction.INTERACT) before.putIfAbsent(p, mc.level.getBlockState(p));
                        }
                        actions.addAll(added);
                    }
                    scheduledTicks += moreCount;
                    predictedT = scheduledTicks;
                    if (frontier) watchObservation(app, hullAt + 4);
                    corridor[0] = Math.min(corridor[0], (int)app[hullAt]);
                    corridor[1] = Math.min(corridor[1], (int)app[hullAt+1]);
                    corridor[2] = Math.max(corridor[2], (int)app[hullAt+2]);
                    corridor[3] = Math.max(corridor[3], (int)app[hullAt+3]);
                }
            }
            return;
        }
        if (!waiting) { thinkingSince = 0; return; }
        if (answer == null) answer = NativeChannel.ObserveEvent(new long[]{0,version},EMPTY,EMPTY,EMPTY);
        if (answer[0] == 0) {
            // Never think in silence: every 5 s without a plan, say so.
            long now = System.nanoTime();
            if (thinkingSince == 0) thinkingSince = now;
            else if (now - thinkingSince >= (thinkingSaid + 1) * 5_000_000_000L) { thinkingSaid++; Bot.reply(mc, "Thinking (" + thinkingSaid * 5 + " s)..."); }
            return;
        }
        thinkingSince = 0; thinkingSaid = 0;
        if (answer[1] != version && answer[1] != 0) return;
        waiting = false;
        HopCapture.hop("rust-result-mod",version,issue,NativeChannel.clock()[0],answer);
        if (answer[0] == SUPERSEDED_PLAN && retryActive(mc)) {
            Bot.reply(mc, "Replanning after a world change while thinking.");
            return;
        }
        if (answer[0] == NEEDS_OBSERVATION && answer.length == 6) {
            watchObservation(answer, 2);
            return;
        }
        // 1 = WORD_PLAN; 4 = KIT_PLAN, the same with [a, a × 10 action words] between the inputs and the hull.
        if (answer[0] != 1 && answer[0] != 4) { activeGoal = null; refuse(mc,answer); return; }
        if (answer.length < 9 || ResidentSource.lawRevision != requestedLawRevision) {
            // Only a real law-changing edit while thinking invalidates the request; new chunk receipts never do.
            if (retryActive(mc)) { Bot.reply(mc, "Replanning after a world edit while thinking."); return; }
            activeGoal = null; Bot.reply(mc, "Stopped: world edits kept invalidating while thinking."); return;
        }
        int count = Math.toIntExact(answer[7]), n = Math.toIntExact(answer[8]);
        int inputsEnd = 9+n+count*3, kits = answer[0] == 4 && answer.length > inputsEnd ? Math.toIntExact(answer[inputsEnd]) : 0;
        int hullBase = answer[0] == 4 ? inputsEnd+1+kits*KitAction.WORDS : inputsEnd;
        StateBits.Observation now = PlayerSnapshot.observed(mc);
        // Word 0 is the tick counter, which moves while the plan is thought; every other word must still hold.
        boolean frontier = answer.length == hullBase+8;
        if ((answer.length != hullBase+4 && !frontier) || now.bits().length != n) {
            if (retryActive(mc)) return;
            activeGoal = null;
            Bot.reply(mc,"Native plan refused: observed start length changed while planning (" + n + " -> " + now.bits().length + ")."); return;
        }
        int changed = -1;
        for (int i = 1; i < n; i++) if (answer[9+i] != now.bits()[i]) { changed = i; break; }
        if (changed >= 0) {
            if (retryActive(mc)) return;
            activeGoal = null;
            Bot.reply(mc,"Native plan refused: observed start changed while planning at word " + changed + "."); return;
        }
        // T = 0: the body already touches the goal.
        if (count == 0) { activeGoal = null; predictedT = 0; Bot.reply(mc,"Already there."); return; }
        scheduledTicks = count;
        predictedT = count;
        if (frontier) watchObservation(answer, hullBase + 4);
        corridor = new int[]{(int)answer[hullBase],(int)answer[hullBase+1],(int)answer[hullBase+2],(int)answer[hullBase+3]};
        actions.clear();
        actions.addAll(KitAction.read(answer,inputsEnd+1,kits)); stalls = 0;
        // The world before the plan's edits (a door's other half moves with it): the mission is
        // over only when these cells hold it again.
        for (KitAction a : actions) for (int dy = -1; dy <= 1; dy++) {
            BlockPos p = new BlockPos(a.x(), a.y() + dy, a.z());
            if (dy == 0 || a.opcode() == KitAction.INTERACT) before.putIfAbsent(p, mc.level.getBlockState(p));
        }
        ArrayList<TickInput> inputs = new ArrayList<>(count);
        for (int i=9+n;i<inputsEnd;i+=3) {
            long keys=answer[i];
            inputs.add(new TickInput((keys&1)!=0,(keys&2)!=0,(keys&4)!=0,(keys&8)!=0,(keys&16)!=0,(keys&32)!=0,(keys&64)!=0,
                Float.intBitsToFloat((int)answer[i+1]),Float.intBitsToFloat((int)answer[i+2])));
        }
        Recorder.legacy_sentence_adapter(mc,inputs);
        executing = true;
    }
    private static void refuse(Minecraft mc,long[] answer) {
        if (answer[0] == 2) Bot.reply(mc,"Native planner: Hard, no certified sentence.");
        else {
            StringBuilder reason = new StringBuilder(); for (int i=4;i<answer.length;i++) reason.append((char)answer[i]);
            Bot.reply(mc,"Native channel refused: " + reason);
        }
    }
    private ResidentRunner() { }
}
