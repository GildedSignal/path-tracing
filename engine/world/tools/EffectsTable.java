import java.lang.reflect.Field;
import java.lang.reflect.Modifier;

import java.nio.file.*;
import java.util.*;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.particles.ParticleOptions;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.attributes.Attributes;

// Development-time extraction, parallel to ItemsTable. No JVM needed by the reader.
//
// effects.tsv: one row per effect the jar registers, in registry order — the registration data
// (`MobEffect`'s getters and fields) and the four answers its subclass gives, read off the jar
// itself: the tick rule is PROBED (`shouldApplyEffectTickThisTick` answers over a grid of
// durations and amplifiers, classified into the five shapes the law carries), and the verb, the
// removal and the hurt hooks are read from the class that declares each override. A shape the
// classifier does not know stops the export rather than defaulting, the 1.4b judge.
public class EffectsTable {
    // ---- the Java field names the law spells, mapped from the registry ids -------------------
    static Map<String, String> particleNames = new HashMap<>();
    static Map<String, String> soundNames = new HashMap<>();
    static Map<String, String> attributeNames = new HashMap<>();

    static void buildNameMaps() throws Exception {
        for (Field f : ParticleTypes.class.getFields()) {
            if (!Modifier.isStatic(f.getModifiers()) || !(f.get(null) instanceof net.minecraft.core.particles.ParticleType<?> type)) continue;
            Object key = BuiltInRegistries.PARTICLE_TYPE.getKey(type);
            if (key != null) particleNames.put(key.toString(), f.getName());
        }
        for (Field f : SoundEvents.class.getFields()) {
            if (!Modifier.isStatic(f.getModifiers()) || !(f.get(null) instanceof SoundEvent event)) continue;
            Object key = BuiltInRegistries.SOUND_EVENT.getKey(event);
            if (key != null) soundNames.put(key.toString(), f.getName());
        }
        for (Field f : Attributes.class.getFields()) {
            if (!Modifier.isStatic(f.getModifiers()) || f.get(null) == null) continue;
            Object v = f.get(null);
            if (v instanceof Holder<?> h && h.value() instanceof net.minecraft.world.entity.ai.attributes.Attribute a) {
                Object key = BuiltInRegistries.ATTRIBUTE.getKey(a);
                if (key != null) attributeNames.put(key.toString(), f.getName());
            }
        }
    }

    // ---- which class declares an override ----------------------------------------------------
    static Class<?> declaring(Class<?> c, String method, Class<?>... params) {
        for (Class<?> k = c; k != null; k = k.getSuperclass()) {
            try { k.getDeclaredMethod(method, params); return k; } catch (NoSuchMethodException e) {}
        }
        return null;
    }

    // ---- the tick rule, probed ---------------------------------------------------------------
    // The five shapes the law carries: never, every, at:k, instant, period:base (base >> amplifier).
    static String tickRule(MobEffect e) {
        int MAXD = 260;
        boolean[][] fired = new boolean[4][MAXD + 1];
        boolean any = false, all = true;
        for (int a = 0; a < 4; a++) {
            for (int d = 0; d <= MAXD; d++) {
                fired[a][d] = e.shouldApplyEffectTickThisTick(d, a);
                any |= fired[a][d];
                if (a == 0 && !fired[a][d]) all = false;
            }
        }
        if (!any) return "never";
        // every: fires at every duration, amplifier aside
        boolean every = true;
        for (int a = 0; a < 4; a++) for (int d = 0; d <= MAXD; d++) every &= fired[a][d];
        if (every) return "every";
        // instant: fires at every duration but 0
        boolean instant = !fired[0][0];
        for (int a = 0; a < 4; a++) { for (int d = 1; d <= MAXD; d++) instant &= fired[a][d]; instant &= !fired[a][0]; }
        if (instant) return "instant";
        // at:k: fires at exactly one duration, the same at every amplifier
        int only = -1; boolean at = true;
        for (int a = 0; a < 4; a++) {
            int first = -1, count = 0;
            for (int d = 0; d <= MAXD; d++) if (fired[a][d]) { if (first < 0) first = d; count++; }
            if (count != 1 || (only >= 0 && first != only)) { at = false; break; }
            only = first;
        }
        if (at && only >= 0) return "at:" + only;
        // period:base: fires at the multiples of base >> (amplifier & 31)
        int base = -1;
        for (int d = 1; d <= MAXD; d++) if (fired[0][d]) { base = d; break; }
        if (base > 0) {
            boolean period = fired[0][0];
            for (int a = 0; a < 4 && period; a++) {
                int interval = base >> (a & 31);
                if (interval <= 0) { period = false; break; }
                for (int d = 0; d <= MAXD; d++) {
                    boolean want = d % interval == 0;
                    if (fired[a][d] != want) { period = false; break; }
                }
            }
            if (period) return "period:" + base;
        }
        throw new IllegalStateException("unclassified tick rule for " + BuiltInRegistries.MOB_EFFECT.getKey(e));
    }

    // ---- the verb, the removal hook and the hurt hook, read off the declaring class ----------
    static String verb(MobEffect e) throws Exception {
        Class<?> c = declaring(e.getClass(), "applyEffectTick", ServerLevel.class, LivingEntity.class, int.class);
        String name = c.getSimpleName();
        switch (name) {
            case "MobEffect": return "nothing";
            case "PoisonMobEffect": return "poison";
            case "WitherMobEffect": return "wither";
            case "RegenerationMobEffect": return "regeneration";
            case "HungerMobEffect": return "hunger";
            case "HealOrHarmMobEffect": {
                Field f = c.getDeclaredField("isHarm"); f.setAccessible(true);
                return f.getBoolean(e) ? "harm" : "heal";
            }
            case "SaturationMobEffect": return "saturation";
            case "AbsorptionMobEffect": return "absorption";
            case "BadOmenMobEffect": return "bad_omen";
            case "RaidOmenMobEffect": return "raid_omen";
            default: throw new IllegalStateException("unclassified applyEffectTick declarer " + name + " for " + BuiltInRegistries.MOB_EFFECT.getKey(e));
        }
    }

    static String removed(MobEffect e) {
        Class<?> c = declaring(e.getClass(), "onMobRemoved", ServerLevel.class, LivingEntity.class, int.class, Entity.RemovalReason.class);
        switch (c.getSimpleName()) {
            case "MobEffect": return "-";
            case "WindChargedMobEffect": return "gust";
            case "WeavingMobEffect": return "cobwebs";
            case "OozingMobEffect": return "slimes";
            default: throw new IllegalStateException("unclassified onMobRemoved declarer " + c.getSimpleName() + " for " + BuiltInRegistries.MOB_EFFECT.getKey(e));
        }
    }

    static String hurt(MobEffect e) {
        Class<?> c = declaring(e.getClass(), "onMobHurt", ServerLevel.class, LivingEntity.class, int.class, DamageSource.class, float.class);
        switch (c.getSimpleName()) {
            case "MobEffect": return "-";
            case "InfestedMobEffect": return "infested";
            default: throw new IllegalStateException("unclassified onMobHurt declarer " + c.getSimpleName() + " for " + BuiltInRegistries.MOB_EFFECT.getKey(e));
        }
    }

    // ---- the particle and the sound, read off the effect's own fields -------------------------
    static String particle(MobEffect e) throws Exception {
        Field f = MobEffect.class.getDeclaredField("particleFactory"); f.setAccessible(true);
        java.util.function.Function<MobEffectInstance, ParticleOptions> factory =
            (java.util.function.Function<MobEffectInstance, ParticleOptions>) f.get(e);
        Holder<MobEffect> holder = BuiltInRegistries.MOB_EFFECT.wrapAsHolder(e);
        ParticleOptions options = factory.apply(new MobEffectInstance(holder));
        Object key = BuiltInRegistries.PARTICLE_TYPE.getKey(options.getType());
        // The base constructor's factory is the colour-coded ENTITY_EFFECT; the law spells that `-`.
        if (key == null || key.toString().equals("minecraft:entity_effect")) return "-";
        String name = particleNames.get(key.toString());
        if (name == null) throw new IllegalStateException("unnamed particle type " + key + " for " + BuiltInRegistries.MOB_EFFECT.getKey(e));
        return name;
    }

    static String sound(MobEffect e) throws Exception {
        Field f = MobEffect.class.getDeclaredField("soundOnAdded"); f.setAccessible(true);
        Optional<SoundEvent> sound = (Optional<SoundEvent>) f.get(e);
        if (sound.isEmpty()) return "-";
        Object key = BuiltInRegistries.SOUND_EVENT.getKey(sound.get());
        String name = soundNames.get(String.valueOf(key));
        if (name == null) throw new IllegalStateException("unnamed sound event " + key + " for " + BuiltInRegistries.MOB_EFFECT.getKey(e));
        return name;
    }

    // ---- the fire gate: the effect LivingEntity.hurtServer names beside DamageTypeTags.IS_FIRE -
    static String fireImmuneId() throws Exception {
        byte[] bytes;
        try (var in = ClassLoader.getSystemResourceAsStream("net/minecraft/world/entity/LivingEntity.class")) { bytes = in.readAllBytes(); }
        var cf = java.lang.classfile.ClassFile.of().parse(bytes);
        for (var m : cf.methods()) {
            if (!m.methodName().equalsString("hurtServer")) continue;
            var code = (java.lang.classfile.attribute.CodeAttribute) m.code().orElseThrow();
            boolean isFire = false;
            List<String> effects = new ArrayList<>();
            for (var el : code.elementList()) {
                if (el instanceof java.lang.classfile.instruction.FieldInstruction f) {
                    String owner = f.owner().asInternalName();
                    if (owner.equals("net/minecraft/tags/DamageTypeTags") && f.name().equalsString("IS_FIRE")) isFire = true;
                    if (owner.equals("net/minecraft/world/effect/MobEffects")) effects.add(f.name().stringValue());
                }
            }
            if (!isFire) throw new IllegalStateException("hurtServer no longer reads IS_FIRE");
            if (effects.size() != 1) throw new IllegalStateException("hurtServer names " + effects + ", not one effect");
            Field f = Class.forName("net.minecraft.world.effect.MobEffects").getField(effects.get(0));
            Holder<MobEffect> holder = (Holder<MobEffect>) f.get(null);
            return BuiltInRegistries.MOB_EFFECT.getKey(holder.value()).toString();
        }
        throw new IllegalStateException("no hurtServer in LivingEntity");
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        buildNameMaps();
        String fireId = fireImmuneId();
        String version = net.minecraft.SharedConstants.getCurrentVersion().name();
        var lines = new ArrayList<String>();
        lines.add("# effects.tsv: one row per effect the jar registers, in registry order — the registration");
        lines.add("# data and the four answers its subclass gives. Generated by engine/world/tools/EffectsTable.java");
        lines.add("# from jar " + version + ": category `MobEffect.getCategory`, colour `getColor`, blend the three");
        lines.add("# `getBlend*DurationTicks` getters (`-` when all are 0), particle the `particleFactory` field applied");
        lines.add("# to a fresh instance (the base constructor's colour-coded ENTITY_EFFECT is `-`), sound the");
        lines.add("# `soundOnAdded` field, attribute the `createModifiers(0, …)` templates as");
        lines.add("# `ATTRIBUTE|id|amount|operation` (the Attributes/ParticleTypes/SoundEvents field names, ids without");
        lines.add("# the `minecraft:` prefix), tick PROBED from `shouldApplyEffectTickThisTick` over durations 0..260 at");
        lines.add("# amplifiers 0..3 (`never`, `every`, `at:k`, `instant`, `period:base` with `base >> amplifier`), verb,");
        lines.add("# removed and hurt read from the class that declares each override, and fire the effect");
        lines.add("# `LivingEntity.hurtServer` names beside `DamageTypeTags.IS_FIRE` (`immune`). A shape the classifier");
        lines.add("# does not know stops the export.");
        lines.add("# effect\tname\tcategory\tcolour\tparticle\tsound\tblend\tattribute\ttick\tverb\tremoved\thurt\tfire");
        int count = 0, modifiers = 0;
        for (MobEffect e : BuiltInRegistries.MOB_EFFECT) {
            String id = BuiltInRegistries.MOB_EFFECT.getKey(e).toString();
            String name = id.substring(id.indexOf(':') + 1);
            String category = e.getCategory().name().toLowerCase(Locale.ROOT);
            int in = e.getBlendInDurationTicks(), out = e.getBlendOutDurationTicks(), adv = e.getBlendOutAdvanceTicks();
            String blend = in == 0 && out == 0 && adv == 0 ? "-" : in + "/" + out + "/" + adv;
            var mods = new ArrayList<String>();
            e.createModifiers(0, (attribute, modifier) -> {
                Object akey = BuiltInRegistries.ATTRIBUTE.getKey(attribute.value());
                String aname = attributeNames.get(String.valueOf(akey));
                if (aname == null) throw new IllegalStateException("unnamed attribute " + akey + " for " + id);
                String mid = modifier.id().toString();
                if (mid.startsWith("minecraft:")) mid = mid.substring("minecraft:".length());
                mods.add(aname + "|" + mid + "|" + modifier.amount() + "|" + modifier.operation().getSerializedName());
            });
            modifiers += mods.size();
            if (mods.size() > 1) throw new IllegalStateException(id + " carries " + mods.size() + " modifiers; the law's row holds one");
            String attribute = mods.isEmpty() ? "-" : mods.get(0);
            String fire = id.equals(fireId) ? "immune" : "-";
            lines.add(String.join("\t", "effect", name, category, Integer.toString(e.getColor()),
                particle(e), sound(e), blend, attribute, tickRule(e), verb(e), removed(e), hurt(e), fire));
            count++;
        }
        Files.write(Path.of(args[0]), lines);
        System.out.println(count + " effects, " + modifiers + " attribute modifiers, fire gate on " + fireId);
    }
}
