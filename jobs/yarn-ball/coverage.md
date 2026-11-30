# coverage: what is not ported, from the jar

Branch `w14/coverage`, base `18a415d9`. **No code, no row moved, no table touched.**
Julien's change to this lane: "the fleet needs a meter, not only a report, so how far from finished is a number
instead of prose." So this file is shaped as `jobs/port-meter/spec.md` asks — the census, the map, the three
numbers they produce, and the five biggest absences with their price — and the classification the original brief
asked for is the map's `state` and `evidence` columns.

## Where every number came from

`server-26.2-server.jar`'s inner artefact, `META-INF/versions/26.2/server-26.2.jar`
(sha256 `183c0499c5f855570ee487dd38e141a53f0121f83a0b07a3bac2d8b6698823e8`, 7,445 classes), read with
`javap -p` over **all 7,445 classes** — a class→superclass map and every class's declared members — then:

| list | how it was taken |
|---|---|
| 142 entity classes | `EntityTypes`'s `EntityType<C>` fields, 160 registrations over 142 classes |
| 261 block classes | every non-interface `Block` subclass in the whole jar, less the 27 whose only declared members are the state alphabet (`codec`, `createBlockStateDefinition`), the shapes, the light numbers, the render helpers, the loot, `rotate` and `mirror` |
| 66 item classes | every concrete `Item` subclass, less the members that are text, sound, render or model |
| 40 effects | `MobEffects.<clinit>`'s 40 `register("name", …)` ids |
| 26 block entities | the `EntityTypes`-style `BlockEntityTypes` list (49), less the 23 with no server ticker: a ticker is `void m(Level, BlockPos, BlockState, Self)` in the block-entity package, or a `getTicker` whose lambda names it, and the client-only ones (`lidAnimateTick`, `bookAnimationTick`, `animation`, `clientTick`) are out |
| 24 world mechanisms | `ServerLevel`'s tick surface plus the classes it calls |

The 27 block classes the filter removes are, in full, so a reader can check the filter hides no mechanism:
`AirBlock BaseCoralFanBlock BaseCoralPlantBlock CarrotBlock ColoredFallingBlock CryingObsidianBlock DirectionalBlock
DropExperienceBlock HalfTransparentBlock HorizontalDirectionalBlock MyceliumBlock PiglinWallSkullBlock PlayerHeadBlock
PlayerWallHeadBlock PotatoBlock SandBlock StainedGlassBlock StainedGlassPaneBlock StructureVoidBlock TintedGlassBlock
TintedParticleLeavesBlock TorchBlock TransparentBlock TwistingVinesPlantBlock UntintedParticleLeavesBlock
WeepingVinesPlantBlock WoolCarpetBlock` — each a shape, a particle, a colour, an orientation or a drop, with the
mechanism it feeds living in a parent that stays in the census (`CropBlock` for the root crops, `LeavesBlock` for
the particles, `AbstractSkullBlock` for the heads).

## The three numbers

| | |
|---|---|
| rows | **559** (142 entity, 261 block, 66 item, 40 effect, 26 blocks_entity, 24 world) |
| covered | **145** |
| partial | **135** |
| absent | **279** |
| counted (partial = half) | **38.0 %** |
| weighted by what a bot meets first | **84.4 %** |
| covered *and* judged | **121** of 145 covered, and **21.6 %** of all 559 |

"Covered and judged" is measured, not claimed: 17 covered rows cite a `table:` and their witness binary was run
(`decoration`, `fireball`, `items_law`, `jar`, `mob`, `redstone_parts`, `sensors`, `server_tick`, `weather` — 9
binaries, 97 tests, 0 failed); 128 cite a `module:` with a function name, and 104 of those name a function a test
in `engine/law/tests/` names. **24 covered rows rest on a module no test names** — the 13 functions listed under
"What I refused", item 4 — so the map's own check 1 would drop them today.

Read the two numbers together, as the spec says. **38 % counted against 84 % weighted** is the shape of this port:
the walk the bot actually makes is deep, and the corners are empty. It is the opposite of the failure mode the
spec names ("100 % count with 30 % weighted"), so the corner work is not where T is lost — with the caveat below.

**The caveat is the game.** The weight is a guess (see "The weight"); the counted number is not.

## The weight: the rule, and what is a guess

Every weight in this file is a **guess**, and this is why: nothing in the repository records the blocks of his
world. `lab/tracks/*.json` is 73 tracks of `{A, B, dimension, created, creator}` plus 72 kits whose slots are empty, and
`population.tsv`'s own first lines say it: "no jar row and no recording for natural spawning exists here
(`lab/results/` holds only README.md; tracks are A/B points)". A frequency I cannot measure is a number I will not
print as measured.

What *is* measured is the scenario's arithmetic, and the guessing is confined to one question per row: **does his
track hold this mechanism?** The rule, applied once per row:

| weight | the row | why that many |
|---|---|---|
| 1000 | the mechanism the bot's own body and the cell under it run every tick (`Block`, `Player`) | 1000 ticks, one read a tick |
| 100 | a mechanism met on every trip that has anything to walk on: the item entity and its pickups, the fluid, the wire, the furnace, the door, the fence, the ladder, the stair, the slab, the comparator's neighbours, the entity tick, the chunk levels | at most one such event a tick, at least one a trip |
| 10 | a mechanism his tracks hold when they hold it — the L0 terrain list of `map/detail/ladder.md` (water, ice, slime, soul sand, honey, cobweb, powder snow, ladders, slabs, stairs, a ceiling) plus every mob a survival track meets | the map's own list of what the law is gated on |
| 1 | a mechanism that can reach the bot but that no track of his contains: the Nether and the End, redstone machines, spawners, projectiles, weather, a potion's effect, an off-track mob | it can reach him |
| 0 | a mechanism that cannot reach him on his tracks in a thousand ticks: the dragon, the wither, the test blocks, structures, raids, operator blocks | it cannot |

Two consequences a reader must see. **The guess moves the weighted number a lot**: with every weight set to 1 the
weighted line equals the counted one (38.0 %); the two 1000s (`Block`, `Player`) are 2,000 of the 5,929 total weight,
a third of the anchor from two rows. **And the anchor is decided by a handful of rows**: the two absent rows at
weight 100 (`LeavesBlock`, `ChunkMap.updateChunkTracking`) plus the four partial ones (`Entity.push`,
`LevelTicks.getTick`, `ServerLevel.tickBlockEntities`, `ServerLevel.tickNonPassenger`) are 600 of 5,929, while 156
rows sit at weight 0 and carry none of it.


## The five biggest absences, with their price

Ordered by what a bot meets first, which for this port is: the body it rides, the world that moves around it, the
machines that act without it, the cells it crosses, and the hand it carries.

### 1. The mob body beyond the walker — 68 entity rows absent, 61 partial, of 142

The 86 `const Row`s in `mob.rs` are the walker's numbers. The jar's 90 mob kinds build **five different bodies and
five families of goal**, and a row cannot reach either: 11 kinds build a flying navigation or move control, 4 an
amphibious or water-bound one, 3 a wall-climbing one, 18 run a `Brain` with no goals at all, and the goals a row
does not hold are panic/tempt/breed/follow/sit, leaps and pounces, ranged attacks, look goals, and water/wall/door
behaviour. `PathNavigation` — the thing that turns a goal into waypoints — has no producer anywhere in the law.

- **Rows:** about 330 goal rows (90 kinds × the ~4 goals each that a row can hold) + 86 kind rows already present
  + 4 missing kinds (`Villager`, `IronGolem`, `SnowGolem`, `CopperGolem`).
- **Calls to the basis:** `basis::body::tick` under three more media (flying, water-bound, wall-climbing) — the row
  is a `Medium`, not a module; `basis::ray` for every ranged goal; `basis::clock` for the panic, breed and attack
  cooldowns; and one `PathNavigation` as a `min`-plus walk over a `basis::cell` field, which is the one new basis
  call in the whole list.
- **Missing entity rows outside the mobs** are smaller and separate: `AreaEffectCloud`, `ThrownSplashPotion`,
  `ThrownLingeringPotion`, `ThrownExperienceBottle`, `EyeOfEnder`, `EvokerFangs`, `ShulkerBullet`, `LlamaSpit`,
  `EndCrystal`, `Painting`, `LeashFenceKnotEntity`, `OminousItemSpawner`, the three `Display`s, `Marker`,
  `Interaction`, `Mannequin` — 17 rows, 3 of them weight 0.

### 2. The world's drivers — 9 of 24 absent, 7 partial; the weakest kind at 62 % weighted

`NaturalSpawner`, the five `CustomSpawner`s (patrol, cat, phantom, wandering trader, village siege),
`Mob.checkDespawn`, `ChunkMap.updateChunkTracking`, `Raids`, `SculkSpreader`, `BuiltInLootTables`, and the day clock
that moves the light level. None of them is a block's behaviour; each reaches the bot wherever it stands.

- **Rows:** 24 mechanisms, of which 16 need work. Two modules (`spawn.rs`, `loot.rs`), four tables (biome → mob
  list, the weight sums, the pack sizes, the loot entries), and one `calendar::Wheel` column.
- **Calls to the basis:** `basis::clock` for the spawn cycle's own timer and `basis::cell`'s light plane for the
  spawn test; the loot reader is a data table over the jar's ~600 loot JSONs, not a kernel.
- **The heaviest single row is not a class:** `BuiltInLootTables` (weight 10) has no reader anywhere in the tree, so
  every break, every fishing cast and every chest is unpriced. `entity-kinds.md` refused the dragon fireball and
  the fishing loot for exactly this hole.

### 3. The machines — 13 of 26 block entities absent, 5 partial

Spawner, trial spawner, vault, brewing stand, beacon, conduit, jukebox, beehive, bell, sign, end gateway, creaking
heart, potent sulfur. Each is `getTicker` returning a `BlockEntityTicker` the law has no column for.

- **Rows:** ~40 — one `basis::clock` crossing per machine plus one `basis::cell` write per thing it does.
- **Calls to the basis:** none new. The shape is already in the law (`PistonMovingBlockEntity` and
  `HopperBlockEntity` are rows); what is missing is the `Wheel` column that wakes them.

### 4. The block alphabet's random tick — 46 classes declare `randomTick`, `growth.rs` holds 8

Leaves decay (weight 100, absent) is the single most expensive uncovered row in the census. Then grass and mycelium
spread, coral death, bamboo, chorus, cocoa, copper oxidation, sponge, composter, cake, candles, vine spread, sculk
vein, mangrove, nether wart, sweet berries, turtle egg, frogspawn, sapling, sniffer egg.

- **Rows:** ~76 — the growth module's `Own::Counter` / `age_cycle` / `Own::Block` shape is already the right one, so
  a class costs one or two rows and no code. `w11-fluid-growth-weather.md`'s finding is the template: "any Mojang
  branch that splits a counter from what happens at the counter's edge is one row with a crossing, not two rows."
- **Calls to the basis:** none new. `basis::clock::Crossing` and `basis::cell`'s writes carry all of it.

### 5. Items that write state — 35 of 66 absent, 13 partial

Shears, bone meal, dye, the spawn egg, the four missing bucket cases (milk, powder snow, fish, the entity bucket),
the potion projectiles, the map and the compass, the bundle, the brush, the lead, the name tag.

- **Rows:** ~30 `basis::cell` predicate rows over the target block plus one `basis::cell::take` per write; the
  bucket's four missing cases are four rows in `world_hooks.tsv`, which already holds the other four.
- **Calls to the basis:** none new.

### And the one hole that is not a class

**`Entity.push` — weight 100, `partial`.** `entity_contact.rs::push_pair` is a law row with **no producer**:
`map/detail/scales.md` 4.4 says so and `sim.rs` never calls it. A crowd of two bots and a bot against a cow are
both unpriced until `sim` calls it. It is one call site, and it carries 100 of the 5,929 total weight —
1.7 % of the anchor, from the cheapest row in this report.

## The census

`kind<TAB>name<TAB>weight`, exactly as `scripts/port.census` wants it: 559 lines, one per mechanism, by kind
and inside a kind in the jar's own registration order (a stable order for a frozen hash, and the one a reader of
`EntityTypes.<clinit>` sees). `name` is the jar's own — a class name for `entity`, `block`, `item`, `effect` and `blocks_entity`, and
`<Class>.<member>` for `world`. An effect's name is its registry id, because 26 of the 40 are a plain `MobEffect`
with no class of their own.

```tsv
entity	Boat	1
entity	ChestBoat	1
entity	Allay	1
entity	AreaEffectCloud	1
entity	Armadillo	1
entity	ArmorStand	10
entity	Arrow	1
entity	Axolotl	1
entity	ChestRaft	1
entity	Raft	1
entity	Bat	1
entity	Bee	1
entity	Blaze	1
entity	Display$BlockDisplay	0
entity	Bogged	1
entity	Breeze	1
entity	BreezeWindCharge	0
entity	Camel	1
entity	CamelHusk	1
entity	Cat	1
entity	CaveSpider	1
entity	MinecartChest	0
entity	Chicken	10
entity	Cod	1
entity	CopperGolem	1
entity	MinecartCommandBlock	0
entity	Cow	10
entity	Creaking	1
entity	Creeper	10
entity	Dolphin	1
entity	Donkey	1
entity	DragonFireball	0
entity	Drowned	1
entity	ThrownEgg	0
entity	ElderGuardian	1
entity	EnderMan	10
entity	Endermite	1
entity	EnderDragon	0
entity	ThrownEnderpearl	10
entity	EndCrystal	0
entity	Evoker	1
entity	EvokerFangs	1
entity	ThrownExperienceBottle	0
entity	ExperienceOrb	10
entity	EyeOfEnder	1
entity	FallingBlockEntity	10
entity	LargeFireball	1
entity	FireworkRocketEntity	1
entity	Fox	1
entity	Frog	1
entity	MinecartFurnace	1
entity	Ghast	1
entity	HappyGhast	1
entity	Giant	0
entity	GlowItemFrame	1
entity	GlowSquid	1
entity	Goat	1
entity	Guardian	1
entity	Hoglin	1
entity	MinecartHopper	1
entity	Horse	1
entity	Husk	1
entity	Illusioner	1
entity	Interaction	0
entity	IronGolem	1
entity	ItemEntity	100
entity	Display$ItemDisplay	0
entity	ItemFrame	1
entity	LeashFenceKnotEntity	0
entity	LightningBolt	1
entity	Llama	1
entity	LlamaSpit	1
entity	MagmaCube	1
entity	Mannequin	0
entity	Marker	0
entity	Minecart	1
entity	MushroomCow	10
entity	Mule	1
entity	Nautilus	1
entity	Ocelot	1
entity	OminousItemSpawner	0
entity	Painting	0
entity	Panda	1
entity	Parched	1
entity	Parrot	1
entity	Phantom	1
entity	Pig	10
entity	Piglin	1
entity	PiglinBrute	1
entity	Pillager	1
entity	PolarBear	1
entity	ThrownSplashPotion	1
entity	ThrownLingeringPotion	0
entity	Pufferfish	1
entity	Rabbit	1
entity	Ravager	1
entity	Salmon	1
entity	Sheep	10
entity	Shulker	1
entity	ShulkerBullet	1
entity	Silverfish	1
entity	Skeleton	10
entity	SkeletonHorse	1
entity	Slime	10
entity	SmallFireball	1
entity	Sniffer	1
entity	Snowball	1
entity	SnowGolem	1
entity	MinecartSpawner	0
entity	SpectralArrow	1
entity	Spider	10
entity	Squid	1
entity	Stray	1
entity	Strider	1
entity	SulfurCube	1
entity	Tadpole	1
entity	Display$TextDisplay	0
entity	PrimedTnt	1
entity	MinecartTNT	1
entity	TraderLlama	1
entity	ThrownTrident	1
entity	TropicalFish	1
entity	Turtle	1
entity	Vex	1
entity	Villager	1
entity	Vindicator	1
entity	WanderingTrader	1
entity	Warden	1
entity	WindCharge	1
entity	Witch	1
entity	WitherBoss	1
entity	WitherSkeleton	1
entity	WitherSkull	1
entity	Wolf	10
entity	Zoglin	1
entity	Zombie	10
entity	ZombieHorse	1
entity	ZombieNautilus	1
entity	ZombieVillager	1
entity	ZombifiedPiglin	1
entity	Player	1000
entity	FishingHook	1
block	AbstractBannerBlock	1
block	AbstractCandleBlock	0
block	AbstractCauldronBlock	1
block	AbstractFurnaceBlock	10
block	AbstractSkullBlock	1
block	AmethystBlock	0
block	AmethystClusterBlock	0
block	AnvilBlock	1
block	AttachedStemBlock	1
block	AzaleaBlock	0
block	BambooSaplingBlock	1
block	BambooStalkBlock	1
block	BannerBlock	1
block	BarrelBlock	1
block	BarrierBlock	1
block	BaseCoralPlantTypeBlock	0
block	BaseCoralWallFanBlock	0
block	BaseEntityBlock	1
block	BaseFireBlock	10
block	BasePressurePlateBlock	10
block	BaseRailBlock	10
block	BaseTorchBlock	10
block	BeaconBlock	0
block	BedBlock	1
block	BeehiveBlock	1
block	BeetrootBlock	10
block	BellBlock	0
block	BigDripleafBlock	0
block	BigDripleafStemBlock	0
block	BlastFurnaceBlock	10
block	Block	1000
block	BonemealableFeaturePlacerBlock	0
block	BrewingStandBlock	1
block	BrushableBlock	0
block	BubbleColumnBlock	10
block	BuddingAmethystBlock	0
block	BushBlock	1
block	ButtonBlock	10
block	CactusBlock	10
block	CactusFlowerBlock	1
block	CakeBlock	0
block	CalibratedSculkSensorBlock	1
block	CampfireBlock	1
block	CandleBlock	0
block	CandleCakeBlock	0
block	CarpetBlock	10
block	CartographyTableBlock	0
block	CarvedPumpkinBlock	1
block	CauldronBlock	1
block	CaveVinesBlock	0
block	CaveVinesPlantBlock	0
block	CeilingHangingSignBlock	0
block	ChainBlock	1
block	ChiseledBookShelfBlock	1
block	ChorusFlowerBlock	0
block	ChorusPlantBlock	0
block	CocoaBlock	1
block	CommandBlock	0
block	ComparatorBlock	10
block	ComposterBlock	1
block	ConcretePowderBlock	10
block	ConduitBlock	0
block	CopperBulbBlock	10
block	CopperGolemStatueBlock	0
block	CoralBlock	0
block	CoralFanBlock	0
block	CoralPlantBlock	0
block	CoralWallFanBlock	0
block	CrafterBlock	10
block	CraftingTableBlock	0
block	CreakingHeartBlock	0
block	CropBlock	100
block	CrossCollisionBlock	10
block	DaylightDetectorBlock	10
block	DecoratedPotBlock	0
block	DetectorRailBlock	10
block	DiodeBlock	10
block	DirtPathBlock	10
block	DispenserBlock	10
block	DoorBlock	100
block	DoublePlantBlock	1
block	DragonEggBlock	0
block	DriedGhastBlock	0
block	DropperBlock	10
block	DryVegetationBlock	1
block	EnchantingTableBlock	1
block	EndGatewayBlock	0
block	EndPortalBlock	0
block	EndPortalFrameBlock	0
block	EndRodBlock	0
block	EyeblossomBlock	0
block	FaceAttachedHorizontalDirectionalBlock	10
block	FallingBlock	10
block	FarmlandBlock	10
block	FenceBlock	100
block	FenceGateBlock	10
block	FireBlock	10
block	FireflyBushBlock	0
block	FlowerBedBlock	1
block	FlowerBlock	10
block	FlowerPotBlock	0
block	FrogspawnBlock	0
block	FrostedIceBlock	1
block	FurnaceBlock	100
block	GlazedTerracottaBlock	10
block	GlowLichenBlock	0
block	GrassBlock	10
block	GrindstoneBlock	1
block	GrowingPlantBlock	1
block	GrowingPlantBodyBlock	1
block	GrowingPlantHeadBlock	1
block	HangingMossBlock	0
block	HangingRootsBlock	0
block	HayBlock	10
block	HeavyCoreBlock	0
block	HoneyBlock	10
block	HopperBlock	10
block	HugeMushroomBlock	1
block	IceBlock	10
block	InfestedBlock	0
block	InfestedRotatedPillarBlock	0
block	IronBarsBlock	10
block	JigsawBlock	0
block	JukeboxBlock	0
block	KelpBlock	1
block	KelpPlantBlock	1
block	LadderBlock	100
block	LanternBlock	1
block	LavaCauldronBlock	1
block	LayeredCauldronBlock	1
block	LeafLitterBlock	1
block	LeavesBlock	100
block	LecternBlock	1
block	LeverBlock	10
block	LightBlock	1
block	LightningRodBlock	1
block	LilyPadBlock	1
block	LiquidBlock	100
block	LoomBlock	0
block	MagmaBlock	10
block	MangroveLeavesBlock	1
block	MangrovePropaguleBlock	1
block	MangroveRootsBlock	1
block	MossyCarpetBlock	1
block	MudBlock	1
block	MultifaceBlock	1
block	MultifaceSpreadeableBlock	0
block	MushroomBlock	1
block	NetherFungusBlock	1
block	NetherPortalBlock	10
block	NetherRootsBlock	0
block	NetherSproutsBlock	0
block	NetherWartBlock	1
block	NetherrackBlock	10
block	NoteBlock	10
block	NyliumBlock	0
block	ObserverBlock	10
block	PipeBlock	1
block	PitcherCropBlock	1
block	PointedDripstoneBlock	1
block	PotentSulfurBlock	0
block	PowderSnowBlock	10
block	PoweredBlock	10
block	PoweredRailBlock	10
block	PressurePlateBlock	10
block	PumpkinBlock	1
block	RailBlock	100
block	RedStoneOreBlock	1
block	RedStoneWireBlock	100
block	RedstoneLampBlock	10
block	RedstoneTorchBlock	10
block	RedstoneWallTorchBlock	10
block	RepeaterBlock	10
block	RespawnAnchorBlock	1
block	RodBlock	1
block	RootedDirtBlock	1
block	RotatedPillarBlock	100
block	SaplingBlock	10
block	ScaffoldingBlock	10
block	SculkBlock	0
block	SculkCatalystBlock	1
block	SculkSensorBlock	1
block	SculkShriekerBlock	1
block	SculkVeinBlock	0
block	SeaPickleBlock	0
block	SeagrassBlock	10
block	ShelfBlock	0
block	ShortDryGrassBlock	1
block	ShulkerBoxBlock	1
block	SignBlock	1
block	SkullBlock	1
block	SlabBlock	100
block	SlimeBlock	10
block	SmallDripleafBlock	0
block	SmithingTableBlock	0
block	SmokerBlock	10
block	SnifferEggBlock	0
block	SnowLayerBlock	10
block	SnowyBlock	10
block	SoulFireBlock	1
block	SoulSandBlock	10
block	SpawnerBlock	1
block	SpeleothemBlock	1
block	SpongeBlock	0
block	SporeBlossomBlock	0
block	SpreadingSnowyBlock	1
block	StairBlock	100
block	StandingSignBlock	1
block	StemBlock	1
block	StonecutterBlock	0
block	StructureBlock	0
block	SugarCaneBlock	10
block	SulfurSpikeBlock	0
block	SweetBerryBushBlock	0
block	TallDryGrassBlock	1
block	TallFlowerBlock	1
block	TallGrassBlock	10
block	TallSeagrassBlock	1
block	TargetBlock	1
block	TestBlock	0
block	TestInstanceBlock	0
block	TntBlock	10
block	TorchflowerCropBlock	1
block	TrapDoorBlock	100
block	TrialSpawnerBlock	0
block	TripWireBlock	10
block	TripWireHookBlock	10
block	TurtleEggBlock	0
block	TwistingVinesBlock	0
block	VaultBlock	0
block	VegetationBlock	10
block	VineBlock	10
block	WallBannerBlock	1
block	WallBlock	10
block	WallHangingSignBlock	0
block	WallSignBlock	1
block	WallSkullBlock	1
block	WallTorchBlock	10
block	WaterloggedTransparentBlock	10
block	WeatheringCopperBarsBlock	0
block	WeatheringCopperBulbBlock	1
block	WeatheringCopperChainBlock	0
block	WeatheringCopperDoorBlock	1
block	WeatheringCopperFullBlock	1
block	WeatheringCopperGolemStatueBlock	0
block	WeatheringCopperGrateBlock	0
block	WeatheringCopperSlabBlock	1
block	WeatheringCopperStairBlock	1
block	WeatheringCopperTrapDoorBlock	1
block	WeatheringLanternBlock	0
block	WeatheringLightningRodBlock	0
block	WebBlock	10
block	WeepingVinesBlock	0
block	WeightedPressurePlateBlock	10
block	WetSpongeBlock	0
block	WitherRoseBlock	1
block	WitherSkullBlock	0
block	WitherWallSkullBlock	0
block	MovingPistonBlock	10
block	PistonBaseBlock	10
block	PistonHeadBlock	10
item	ArmorStandItem	1
item	ArrowItem	1
item	AxeItem	10
item	BannerItem	1
item	BedItem	1
item	BlockItem	100
item	BoatItem	1
item	BoneMealItem	1
item	BottleItem	0
item	BowItem	10
item	BrushItem	0
item	BucketItem	10
item	BundleItem	0
item	CompassItem	1
item	CrossbowItem	10
item	DebugStickItem	0
item	DiscFragmentItem	0
item	DoubleHighBlockItem	10
item	DyeItem	1
item	EggItem	0
item	EmptyMapItem	0
item	EndCrystalItem	0
item	EnderEyeItem	0
item	EnderpearlItem	10
item	ExperienceBottleItem	0
item	FireChargeItem	1
item	FireworkRocketItem	1
item	FishingRodItem	1
item	FlintAndSteelItem	1
item	GameMasterBlockItem	0
item	GlowInkSacItem	0
item	HangingEntityItem	1
item	HangingSignItem	0
item	HoeItem	10
item	HoneycombItem	0
item	InkSacItem	0
item	InstrumentItem	0
item	Item	100
item	ItemFrameItem	1
item	KnowledgeBookItem	0
item	LeadItem	0
item	LingeringPotionItem	0
item	MaceItem	1
item	MapItem	0
item	MinecartItem	1
item	MobBucketItem	0
item	NameTagItem	0
item	PlaceOnWaterBlockItem	1
item	PotionItem	1
item	ScaffoldingBlockItem	10
item	ShearsItem	1
item	ShovelItem	10
item	SignItem	1
item	SmithingTemplateItem	0
item	SnowballItem	1
item	SolidBucketItem	0
item	SpawnEggItem	1
item	SpectralArrowItem	0
item	SplashPotionItem	1
item	SpyglassItem	0
item	StandingAndWallBlockItem	10
item	TippedArrowItem	1
item	TridentItem	1
item	WindChargeItem	0
item	WritableBookItem	0
item	WrittenBookItem	0
effect	speed	10
effect	slowness	10
effect	haste	10
effect	mining_fatigue	10
effect	strength	10
effect	instant_health	10
effect	instant_damage	10
effect	jump_boost	10
effect	nausea	1
effect	regeneration	10
effect	resistance	10
effect	fire_resistance	10
effect	water_breathing	1
effect	invisibility	1
effect	blindness	1
effect	night_vision	1
effect	hunger	10
effect	weakness	10
effect	poison	10
effect	wither	10
effect	health_boost	1
effect	absorption	1
effect	saturation	1
effect	glowing	1
effect	levitation	1
effect	luck	1
effect	unluck	1
effect	slow_falling	1
effect	conduit_power	1
effect	dolphins_grace	1
effect	bad_omen	0
effect	hero_of_the_village	0
effect	darkness	0
effect	trial_omen	0
effect	raid_omen	0
effect	wind_charged	0
effect	weaving	0
effect	oozing	0
effect	infested	0
effect	breath_of_the_nautilus	0
blocks_entity	FurnaceBlockEntity	10
blocks_entity	SmokerBlockEntity	1
blocks_entity	BlastFurnaceBlockEntity	1
blocks_entity	HopperBlockEntity	10
blocks_entity	PistonMovingBlockEntity	10
blocks_entity	CampfireBlockEntity	1
blocks_entity	BrewingStandBlockEntity	1
blocks_entity	BeaconBlockEntity	0
blocks_entity	BeehiveBlockEntity	1
blocks_entity	BellBlockEntity	0
blocks_entity	SpawnerBlockEntity	1
blocks_entity	ConduitBlockEntity	0
blocks_entity	JukeboxBlockEntity	0
blocks_entity	ShulkerBoxBlockEntity	1
blocks_entity	SignBlockEntity	1
blocks_entity	CrafterBlockEntity	10
blocks_entity	CreakingHeartBlockEntity	0
blocks_entity	SculkCatalystBlockEntity	1
blocks_entity	SculkSensorBlockEntity	1
blocks_entity	CalibratedSculkSensorBlockEntity	1
blocks_entity	SculkShriekerBlockEntity	1
blocks_entity	DaylightDetectorBlockEntity	10
blocks_entity	TheEndGatewayBlockEntity	0
blocks_entity	TrialSpawnerBlockEntity	0
blocks_entity	VaultBlockEntity	0
blocks_entity	PotentSulfurBlockEntity	0
world	ServerLevel.tickChunk	10
world	LevelTicks.getTick	100
world	FlowingFluid.tick	100
world	FireBlock.tick	10
world	ServerLevel.tickBlockEntities	100
world	ServerLevel.advanceWeatherCycle	100
world	ServerLevel.tickPrecipitation	10
world	ServerLevel.findLightningTargetAround	1
world	Level.neighborChanged	100
world	Level.updateNeighbourForOutputSignal	10
world	ServerLevel.doBlockEvents	10
world	ServerLevel.explode	10
world	ServerLevel.tickTime	10
world	NaturalSpawner	10
world	CustomSpawner.tick	1
world	MobSpawnerBlockEntity	1
world	Mob.checkDespawn	10
world	Entity.push	100
world	ServerLevel.tickNonPassenger	100
world	ChunkMap.updateChunkTracking	100
world	SculkSpreader.spread	1
world	Raids	0
world	WorldBorder	0
world	BuiltInLootTables	10
```

## The map

`name<TAB>state<TAB>evidence<TAB>note`, one line per census row, ready for `scripts/port.map.tsv`. `state` is
`covered`, `partial` or `absent`; `evidence` is `module:<path>::<fn>` or `table:<name>.tsv#<test file>`, or `-`
when absent, and every non-`-` string was checked: the file exists, the function is declared in it, the table exists
and the test target exists. `note` names what is missing in his vocabulary when it is not plain.

```tsv
Boat	covered	module:engine/law/src/boat.rs::tick	the seats, the control, the water entry
ChestBoat	partial	module:engine/law/src/boat.rs::tick	the body and seats; the chest is a gap
Allay	absent	-	brain and flying; no row
AreaEffectCloud	absent	-	the cloud is the mechanism `DragonFireball` needs; not built
Armadillo	absent	-	brain; no row
ArmorStand	covered	table:decoration.tsv#decoration_witness	its box and aim; poses are rendering
Arrow	partial	table:projectiles_redstone.tsv#items_law_witness	the body, the sticking and the damage; potion arrows are gaps
Axolotl	partial	table:mob.tsv#mob_witness	a row; the amphibious navigation is a gap
ChestRaft	partial	module:engine/law/src/boat.rs::tick	as the chest boat
Raft	partial	module:engine/law/src/boat.rs::tick	the bamboo body is a row of the boat; the raft's own arm is a guess
Bat	partial	table:mob.tsv#mob_witness	a row; its own tick writes delta movement
Bee	absent	-	brain plus hive/flower goals; no row
Blaze	absent	-	no row (its attack goal is a burst)
Display$BlockDisplay	absent	-	rendering
Bogged	partial	table:mob.tsv#mob_witness	wander; the poison arrow is a ranged goal
Breeze	absent	-	brain and wind charges; no row
BreezeWindCharge	absent	-	as the wind charge, from a breeze
Camel	partial	table:mob.tsv#mob_witness	ridden rows in `mounts`; goals are a gap
CamelHusk	absent	-	no row at all
Cat	partial	table:mob.tsv#mob_witness	a row; the sit/relax/leap goals are gaps
CaveSpider	partial	table:mob.tsv#mob_witness	wander; leap and poison are gaps
MinecartChest	absent	-	the container half is `containers`; the cart is absent
Chicken	partial	table:mob.tsv#mob_witness	wander only; egg laying is a write no row holds
Cod	absent	-	no row; `basis/scale.rs` mentions the word, not the body
CopperGolem	absent	-	(see above)
MinecartCommandBlock	absent	-	absent
Cow	partial	table:mob.tsv#mob_witness	wander and melee rows; breed, tempt, panic, follow, look are named gaps
Creaking	partial	table:mob.tsv#mob_witness	melee-ish; the heart link and the freeze are gaps
Creeper	partial	table:mob.tsv#mob_witness	melee and wander; SwellGoal (the fuse) is a gap
Dolphin	partial	table:mob.tsv#mob_witness	melee and the swim navigation; the treasure and play goals are gaps
Donkey	absent	-	no row (its store and the crazy run are unmodelled)
DragonFireball	absent	-	it leaves an area-effect cloud, which is not built
Drowned	partial	table:mob.tsv#mob_witness	melee and wander; the trident throw is a ranged goal
ThrownEgg	partial	module:engine/law/src/projectiles.rs::arrow_free_tick	as the snowball; the chick is absent
ElderGuardian	absent	-	as the guardian, plus the mining-fatigue aura
EnderMan	partial	table:mob.tsv#mob_witness	melee; take-block, freeze-when-looked-at, teleport are gaps
Endermite	partial	table:mob.tsv#mob_witness	melee and wander
EnderDragon	absent	-	parts, phases, breath; absent
ThrownEnderpearl	covered	module:engine/law/src/pearl.rs::pearl_tick	the wormhole's exit row, 5 damage, the cooldown
EndCrystal	absent	-	the blast row exists; the body does not
Evoker	absent	-	its goals are spells plus summoning; no row
EvokerFangs	absent	-	no module
ThrownExperienceBottle	absent	-	no module
ExperienceOrb	covered	module:engine/law/src/experience.rs::tick	the ladder, merge and pickup
EyeOfEnder	absent	-	no module
FallingBlockEntity	covered	module:engine/law/src/falling.rs::flight_tick	delay 2, the anvil hurt, the inert kinds
LargeFireball	covered	table:fireball.tsv#fireball_witness	the body row, the burst, the fire
FireworkRocketEntity	partial	module:engine/law/src/elytra.rs::firework_boost	the boost the elytra spends; the entity's own flight is absent
Fox	partial	table:mob.tsv#mob_witness	wander; pounce, sleep, eat-berries are gaps
Frog	absent	-	brain, smooth-swimming move; no row
MinecartFurnace	absent	-	its push is unmodelled
Ghast	absent	-	its float and fireball goals write delta movement; no row
HappyGhast	absent	-	brain, ridden, flying; no row
Giant	partial	table:mob.tsv#mob_witness	a row with no AI in the jar either
GlowItemFrame	partial	table:decoration.tsv#decoration_witness	the frame's rows; the glow is a light number
GlowSquid	absent	-	the squid tick writes delta movement; no row
Goat	absent	-	brain; the ram and the horn are unmodelled
Guardian	absent	-	its beam attack is a ranged goal; no row
Hoglin	absent	-	brain; no row
MinecartHopper	absent	-	its transfer is unmodelled
Horse	partial	table:mob.tsv#mob_witness	ridden rows in `mounts`; the crazy run and breeding are gaps
Husk	partial	table:mob.tsv#mob_witness	melee and wander; the no-sun rule is a gap
Illusioner	absent	-	its goals are spells; no row
Interaction	absent	-	a hitbox; `entity_contact` names the word, not the body
IronGolem	absent	-	MISC category, so outside `mob.rs`' 86 rows; no body, no attack row
ItemEntity	covered	module:engine/law/src/items.rs::start	the body row, the four crossings, merge and pickup
Display$ItemDisplay	absent	-	rendering
ItemFrame	covered	table:decoration.tsv#decoration_witness	the box, the eight steps, the comparator
LeashFenceKnotEntity	absent	-	no module
LightningBolt	partial	module:engine/law/src/weather.rs::effect_at	the strike, the fire, the copper; the bolt's own descent is a guess
Llama	partial	table:mob.tsv#mob_witness	wander; the caravan and the spit are gaps
LlamaSpit	absent	-	no module
MagmaCube	partial	table:mob.tsv#mob_witness	the hop is its own motion; a kind row on the walker only
Mannequin	absent	-	a player-shaped decoration; no module
Marker	absent	-	no behaviour beyond the box
Minecart	covered	module:engine/law/src/minecart.rs::tick	the rail wire and the body
MushroomCow	partial	table:mob.tsv#mob_witness	wander; the mushroom shear is a write no row holds
Mule	partial	table:mob.tsv#mob_witness	wander; the chest is a gap
Nautilus	absent	-	brain and ridden; no row
Ocelot	partial	table:mob.tsv#mob_witness	a row; leap and attack are gaps
OminousItemSpawner	absent	-	no module
Painting	absent	-	`HangingEntityItem` places it; nothing holds the box
Panda	partial	table:mob.tsv#mob_witness	wander; roll, sit, sneeze are gaps
Parched	partial	table:mob.tsv#mob_witness	wander; sun avoidance and the arrow are gaps
Parrot	absent	-	flying navigation, shoulder landing; no row
Phantom	absent	-	its sweep and circle goals write delta movement; no row
Pig	partial	table:mob.tsv#mob_witness	wander and mounting; breed, tempt, panic are named gaps
Piglin	absent	-	brain; bartering and the gold armour rule are unmodelled
PiglinBrute	absent	-	brain; no row
Pillager	partial	table:mob.tsv#mob_witness	no row (its crossbow goal is ranged); open-door raid goal absent
PolarBear	partial	table:mob.tsv#mob_witness	no melee row (its attack goal overrides the check)
ThrownSplashPotion	absent	-	the projectile is unmodelled; `effects` holds the numbers it would apply
ThrownLingeringPotion	absent	-	as the splash potion, plus the cloud
Pufferfish	absent	-	the puff goal writes state; no row
Rabbit	partial	table:mob.tsv#mob_witness	wander; the hop and the garden raid are gaps
Ravager	partial	table:mob.tsv#mob_witness	melee and wander; doHurtTarget's shove is not in `Hit`
Salmon	absent	-	no row
Sheep	partial	table:mob.tsv#mob_witness	wander only; the wool and dye are a write no row holds
Shulker	partial	table:mob.tsv#mob_witness	`block_hooks` holds its box and sweep; the bullet and the peek are gaps
ShulkerBullet	absent	-	no module
Silverfish	partial	table:mob.tsv#mob_witness	melee; merge-with-stone is a gap
Skeleton	partial	table:mob.tsv#mob_witness	wander; the bow is a ranged goal no row spends
SkeletonHorse	partial	table:mob.tsv#mob_witness	wander; the crazy run and the trap are gaps
Slime	partial	table:mob.tsv#mob_witness	a kind row on the walker; the hop is its own motion. `SlimeBlock` hits above are the block, not this body
SmallFireball	covered	table:fireball.tsv#fireball_witness	as the large one
Sniffer	absent	-	brain; no row
Snowball	partial	module:engine/law/src/projectiles.rs::arrow_free_tick	a thrown body on the arrow's recurrence; the knockback row is missing
SnowGolem	absent	-	MISC category, outside the 86 rows; the snow trail it writes is unmodelled
MinecartSpawner	absent	-	absent
SpectralArrow	absent	-	`projectiles` names only the plain arrow
Spider	partial	table:mob.tsv#mob_witness	wander; leap and the wall climb are gaps
Squid	absent	-	its tick writes delta movement; no row
Stray	partial	table:mob.tsv#mob_witness	wander; the slowness arrow is a ranged goal
Strider	partial	table:mob.tsv#mob_witness	ridden rows in `mounts`; the lava walk goal is a gap
SulfurCube	partial	table:mob.tsv#mob_witness	as the magma cube
Tadpole	absent	-	no row
Display$TextDisplay	absent	-	rendering
PrimedTnt	covered	module:engine/law/src/tnt.rs::tick	the body, the 80-tick fuse, the burst
MinecartTNT	absent	-	its fuse is `tnt`'s row; the cart is absent
TraderLlama	partial	table:mob.tsv#mob_witness	wander
ThrownTrident	partial	table:projectiles_redstone.tsv#items_law_witness	loyalty and the launch are rows; the return trip is not
TropicalFish	absent	-	no row
Turtle	absent	-	its goals are all gaps (egg, water, home)
Vex	absent	-	no gravity, charges; no row
Villager	absent	-	`trading.rs` holds the trade maths and is marked scenery, not law; the body has no Row at all and is MISC in the registry, so `mob.rs` never saw it
Vindicator	partial	table:mob.tsv#mob_witness	melee; break-door and hold-ground are gaps
WanderingTrader	partial	table:mob.tsv#mob_witness	wander; the trade goal and the despawn clock are gaps
Warden	absent	-	brain only; the sonic boom is unmodelled
WindCharge	partial	module:engine/law/src/explosion.rs::wind_charge_free_tick	the block hit and the free tick; the breeze burst is not
Witch	partial	table:mob.tsv#mob_witness	wander; the potion throw is a ranged goal
WitherBoss	absent	-	boss bar and skulls; no row
WitherSkeleton	partial	table:mob.tsv#mob_witness	wander; sun avoidance and the stone sword are gaps
WitherSkull	absent	-	`hurtingprojectile` inherits the row, but the wither effect burst is unmodelled
Wolf	partial	table:mob.tsv#mob_witness	melee and wander; sit, beg, the collar are gaps
Zoglin	absent	-	brain; no row
Zombie	partial	table:mob.tsv#mob_witness	melee and wander; spear use, turtle egg, village walk, look are gaps
ZombieHorse	partial	table:mob.tsv#mob_witness	wander
ZombieNautilus	absent	-	brain and ridden; no row
ZombieVillager	partial	table:mob.tsv#mob_witness	melee and wander; curing is a write no row holds
ZombifiedPiglin	partial	table:mob.tsv#mob_witness	melee and wander; the anger bump is a gap
Player	covered	module:engine/law/src/core.rs::step	bit-exact motion, collision, food, breath, freeze; the bot itself
FishingHook	covered	module:engine/law/src/fishing.rs::tick	the body and four draws; the loot table is absent
AbstractBannerBlock	absent	-	the banner's placement and the wall/standing pair are unmodelled
AbstractCandleBlock	absent	-	candles light and count; no module
AbstractCauldronBlock	partial	module:engine/law/src/weather.rs::cauldron_fills	the rain and snow fills; the bucket and the potion fills are absent
AbstractFurnaceBlock	covered	module:engine/law/src/cooking.rs::tick	cooking, the lit flag, the analogue signal
AbstractSkullBlock	absent	-	skulls write the wither's spawn and a note block sound; no module
AmethystBlock	absent	-	a chime on a projectile hit; no module
AmethystClusterBlock	absent	-	the cluster's facing and its growth; no module
AnvilBlock	covered	module:engine/law/src/falling.rs::anvil_degrades	the fall, the degradation, the hurt
AttachedStemBlock	absent	-	the stem's fruit side; the growth is unmodelled
AzaleaBlock	absent	-	bonemeal into a tree; a feature, absent
BambooSaplingBlock	absent	-	bamboo's random-tick growth; no module
BambooStalkBlock	absent	-	as the sapling
BannerBlock	absent	-	as the banner base
BarrelBlock	absent	-	a container with no tick; `containers` is the hand-over, not the menu
BarrierBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
BaseCoralPlantTypeBlock	absent	-	coral dies out of water (a scheduled tick); no module
BaseCoralWallFanBlock	absent	-	as the coral base
BaseEntityBlock	absent	-	the block-entity base; `getTicker` is the machine hook, which no module holds
BaseFireBlock	covered	module:engine/law/src/fire.rs::next_tick	the age, the spread, the rain
BasePressurePlateBlock	covered	module:engine/law/src/world_hooks.rs::counts_on_plate	press, release and the weighted signal
BaseRailBlock	covered	module:engine/law/src/rail_wire.rs::tick	the rail wire's shape and direction
BaseTorchBlock	covered	module:engine/law/src/redstone.rs::input_signal	a torch as a signal source; the burnout rule is `redstone.rs::toggled_too_frequently`
BeaconBlock	absent	-	the beam and the effect grant; no module
BedBlock	partial	module:engine/law/src/blast.rs::exposure	the bed's explosion is a `blast` row; sleeping and the spawn point are absent
BeehiveBlock	absent	-	the hive's occupant list and the shear; no module
BeetrootBlock	covered	module:engine/law/src/growth.rs::act	the crop row (band 0..=3)
BellBlock	absent	-	the ring and the glow; no module
BigDripleafBlock	absent	-	the tilt (a scheduled tick); no module
BigDripleafStemBlock	absent	-	as the leaf
BlastFurnaceBlock	covered	module:engine/law/src/cooking.rs::tick	as the furnace, its own station row
Block	covered	module:engine/law/src/core.rs::step	the base hooks the body reads every tick: friction, jump factor, speed factor, the default fallOn and stepOn, the explosion resistance
BonemealableFeaturePlacerBlock	absent	-	a feature placement; absent
BrewingStandBlock	absent	-	brewing is a clock over a potion table; no module
BrushableBlock	absent	-	archaeology; no module
BubbleColumnBlock	covered	module:engine/law/src/basis/body.rs::bubble_column_contact	the column's lift and drag
BuddingAmethystBlock	absent	-	a random tick grows a cluster; no module
BushBlock	partial	module:engine/law/src/growth.rs::holds	the floor rule; the bush's own hurt (sweet berries) is absent
ButtonBlock	covered	module:engine/law/src/world_hooks.rs::button_after_removal	the press, the release, the arrow
CactusBlock	covered	module:engine/law/src/growth.rs::age_cycle	the counter row, the two-below need
CactusFlowerBlock	partial	module:engine/law/src/growth.rs::holds	`mayPlaceOn` is a row; the flower is decoration
CakeBlock	absent	-	eating a cake writes the slice; no module
CalibratedSculkSensorBlock	covered	module:engine/law/src/sensors.rs::next_change	the sensor's deadline and its recheck
CampfireBlock	partial	module:engine/law/src/block_hooks.rs::evaluate_entity_inside	the fire damage and the smoke; the cooking tick is in the block entity, absent
CandleBlock	absent	-	the light and the waterlog; a light number
CandleCakeBlock	absent	-	as the candle
CarpetBlock	partial	module:engine/law/src/neighbor.rs::shape_update	the support rule is the shape-update row; the per-class premise is not written
CartographyTableBlock	absent	-	a menu; no module
CarvedPumpkinBlock	absent	-	the shear into a pumpkin; no module
CauldronBlock	partial	module:engine/law/src/weather.rs::cauldron_fills	the rain fill; the bucket fills are absent
CaveVinesBlock	absent	-	glow berries and the age; no module
CaveVinesPlantBlock	absent	-	as the vine
CeilingHangingSignBlock	absent	-	text; no module
ChainBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
ChiseledBookShelfBlock	absent	-	the slot a book goes in; no module
ChorusFlowerBlock	absent	-	chorus growth; a feature
ChorusPlantBlock	absent	-	as the flower
CocoaBlock	absent	-	the age and the growth; no module
CommandBlock	absent	-	an operator block; out of scope by the map's own drop list (it is not a mechanism a bot meets)
ComparatorBlock	covered	table:redstone_parts.tsv#redstone_parts_witness	the comparator's four modes and its delay
ComposterBlock	absent	-	the fill level and the compost; no module
ConcretePowderBlock	covered	module:engine/law/src/falling.rs::spawn	the powder that falls when it loses its floor
ConduitBlock	absent	-	the conduit's frame and the effect; no module
CopperBulbBlock	covered	table:redstone_parts.tsv#redstone_parts_witness	one of the four parts: the lit latch, the oxidation
CopperGolemStatueBlock	absent	-	the statue's pose and its item; no module
CoralBlock	absent	-	the coral dies out of water; no module
CoralFanBlock	absent	-	as the coral
CoralPlantBlock	absent	-	as the coral
CoralWallFanBlock	absent	-	as the coral
CrafterBlock	covered	table:redstone_parts.tsv#redstone_parts_witness	one of the four parts: the craft and the eject
CraftingTableBlock	absent	-	a menu; no module
CreakingHeartBlock	absent	-	the heart's link; no module
CropBlock	covered	module:engine/law/src/growth.rs::crop	the speed, the bound, the age band, the light
CrossCollisionBlock	partial	module:engine/law/src/basis/cell.rs::rules	the fence and wall_or_gate flags are rows; the pane's own connection is a gap
DaylightDetectorBlock	covered	module:engine/law/src/world_hooks.rs::compute_signal_strength	the sky and block light into a signal
DecoratedPotBlock	absent	-	the shard pattern and the comparator; no module
DetectorRailBlock	covered	module:engine/law/src/rail_wire.rs::tick	the detector rail's signal
DiodeBlock	covered	table:redstone_parts.tsv#redstone_parts_witness	the repeater's delay and direction
DirtPathBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
DispenserBlock	partial	module:engine/law/src/containers.rs::hand_over	the container is a row; the dispense (a write per item) is absent
DoorBlock	covered	module:engine/law/src/interact.rs::is_within_block_interaction_range	open, close, the hinge, the signal; `place_door_*` rows
DoublePlantBlock	covered	module:engine/law/src/growth.rs::holds	the two-tall floor rule and the shear
DragonEggBlock	absent	-	the teleport on a hit; no module
DriedGhastBlock	absent	-	a new block; no module
DropperBlock	partial	module:engine/law/src/containers.rs::hand_over	as the dispenser
DryVegetationBlock	absent	-	the floor rule; no module
EnchantingTableBlock	covered	module:engine/law/src/anvil.rs::level_cost	the enchanting charge (`charge` rows); the book's particles are rendering
EndGatewayBlock	partial	module:engine/law/src/portal.rs::exit_position	the exit position; the gateway's own teleport is a gap
EndPortalBlock	covered	module:engine/law/src/portal.rs::handle_portal	the portal step
EndPortalFrameBlock	covered	module:engine/law/src/portal.rs::from_center_size	the frame's eye and the portal's shape
EndRodBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
EyeblossomBlock	absent	-	day/night state; no module
FaceAttachedHorizontalDirectionalBlock	absent	-	levers and buttons on a face: the shape and the state, no behaviour of its own
FallingBlock	covered	module:engine/law/src/falling.rs::spawn	the block that becomes an entity
FarmlandBlock	covered	module:engine/law/src/player.rs::farmland_trample_threshold	the trample threshold and the moisture
FenceBlock	covered	module:engine/law/src/basis/cell.rs::rules	the cell model's fence flag the body reads; the connection state is a gap
FenceGateBlock	covered	module:engine/law/src/interact.rs::is_within_block_interaction_range	open, close, the signal
FireBlock	covered	module:engine/law/src/fire.rs::next_tick	the age, the spread, the odds
FireflyBushBlock	absent	-	particles
FlowerBedBlock	covered	module:engine/law/src/growth.rs::holds	the four-slot floor rule
FlowerBlock	covered	module:engine/law/src/growth.rs::act	the flower rows (suspicious stew, the light need)
FlowerPotBlock	absent	-	the potted state; no module
FrogspawnBlock	absent	-	the hatch clock; no module
FrostedIceBlock	covered	module:engine/law/src/weather.rs::ice_melts	the melt by light
FurnaceBlock	covered	module:engine/law/src/cooking.rs::tick	the station row and the lit flag
GlazedTerracottaBlock	absent	-	an orientation, not a behaviour
GlowLichenBlock	absent	-	the spread; no module
GrassBlock	absent	-	the spread to dirt (a random tick); no module
GrindstoneBlock	covered	module:engine/law/src/anvil.rs::repair_units	the repair and the charge
GrowingPlantBlock	absent	-	the vine/kelp column base: the growth is in `growth`, the column shape is a shape
GrowingPlantBodyBlock	absent	-	as the column base
GrowingPlantHeadBlock	absent	-	as the column base; the head's own growth is unmodelled
HangingMossBlock	partial	module:engine/law/src/neighbor.rs::shape_update	the support rule is the shape-update row; the per-class premise is not written
HangingRootsBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
HayBlock	covered	module:engine/law/src/core.rs::fall_on	the 0.2 landing multiplier
HeavyCoreBlock	absent	-	the mace's rise; no module
HoneyBlock	covered	module:engine/law/src/block_hooks.rs::evaluate_entity_inside	the slide, the climb-down, the 0.5 jump factor
HopperBlock	covered	module:engine/law/src/containers.rs::hand_over	the transfer, the cooldown, the direction
HugeMushroomBlock	absent	-	an orientation and a shape
IceBlock	covered	module:engine/law/src/weather.rs::ice_melts	the melt by light and the 0.98 friction
InfestedBlock	absent	-	the silverfish release; no module
InfestedRotatedPillarBlock	absent	-	as the infested block
IronBarsBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
JigsawBlock	absent	-	structure generation; out of scope by the map's drop list
JukeboxBlock	absent	-	the disc and the song; no module
KelpBlock	covered	module:engine/law/src/growth.rs::act	the kelp rows
KelpPlantBlock	covered	module:engine/law/src/growth.rs::act	as the kelp
LadderBlock	covered	module:engine/law/src/climb.rs::climb	the 2.352 m/s climb and the sneak hold
LanternBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
LavaCauldronBlock	partial	module:engine/law/src/weather.rs::cauldron_fills	the level; the lava fill is absent
LayeredCauldronBlock	partial	module:engine/law/src/weather.rs::cauldron_fills	the rain and snow fills and the level; the bucket and the potion are absent
LeafLitterBlock	absent	-	the floor rule and the litter; no module
LeavesBlock	absent	-	decay is not ported (a random tick over distance)
LecternBlock	absent	-	the book's page and the comparator; no module
LeverBlock	covered	module:engine/law/src/world_hooks.rs::signal	the on/off and the face
LightBlock	covered	module:engine/law/src/light.rs::brightness	the light level
LightningRodBlock	covered	module:engine/law/src/weather.rs::effect_at	the strike rod and the copper
LilyPadBlock	absent	-	a shape
LiquidBlock	covered	module:engine/law/src/fluid_flow.rs::relax	the relaxation, the four orders, the waterlog
LoomBlock	absent	-	a menu; no module
MagmaBlock	covered	module:engine/law/src/env_damage.rs::ask	the one damage per ten ticks, the sneak exemption
MangroveLeavesBlock	absent	-	as leaves; plus the propagule
MangrovePropaguleBlock	absent	-	the age and the plant; no module
MangroveRootsBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
MossyCarpetBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
MudBlock	covered	module:engine/law/src/basis/cell.rs::rules	passability is the cell model's flag
MultifaceBlock	absent	-	the six-face state; a shape
MultifaceSpreadeableBlock	absent	-	the lichen's spread; no module
MushroomBlock	absent	-	the spread; no module
NetherFungusBlock	absent	-	a shape and a floor rule
NetherPortalBlock	covered	module:engine/law/src/portal.rs::handle_portal	the portal step and the 80-tick wait
NetherRootsBlock	absent	-	a shape
NetherSproutsBlock	absent	-	a shape
NetherWartBlock	absent	-	the age and the growth; no module
NetherrackBlock	absent	-	fire's floor; a shape
NoteBlock	covered	module:engine/law/src/redstone.rs::pitch	the note, the pitch, the instrument
NyliumBlock	absent	-	the spread; no module
ObserverBlock	covered	table:redstone_parts.tsv#redstone_parts_witness	the pulse and the direction
PipeBlock	absent	-	the pipe shape family; a shape
PitcherCropBlock	absent	-	a two-tall crop; the crop row does not hold the second half
PointedDripstoneBlock	covered	module:engine/law/src/falling.rs::stalactite_hurt	the stalactite's fall and hurt
PotentSulfurBlock	absent	-	a new block with a block entity; no module
PowderSnowBlock	covered	module:engine/law/src/block_hooks.rs::evaluate_entity_inside	the freeze, the sink, the fall exemption
PoweredBlock	covered	module:engine/law/src/redstone.rs::strength	the constant source
PoweredRailBlock	covered	module:engine/law/src/rail_wire.rs::tick	the powered rail's acceleration
PressurePlateBlock	covered	module:engine/law/src/world_hooks.rs::counts_on_plate	the press and the signal
PumpkinBlock	absent	-	the shear into a carved pumpkin; no module
RailBlock	covered	module:engine/law/src/rail_wire.rs::tick	the rail's shape and the connection
RedStoneOreBlock	absent	-	the light on a step; no module
RedStoneWireBlock	covered	module:engine/law/src/neighbor.rs::redstone_wire_target_strength	the wire's strength, the side signal, the cross
RedstoneLampBlock	covered	module:engine/law/src/redstone.rs::strength	the lit latch
RedstoneTorchBlock	covered	module:engine/law/src/redstone.rs::toggled_too_frequently	the burnout and the source
RedstoneWallTorchBlock	covered	module:engine/law/src/redstone.rs::toggled_too_frequently	as the torch
RepeaterBlock	covered	table:redstone_parts.tsv#redstone_parts_witness	the delay and the lock
RespawnAnchorBlock	partial	module:engine/law/src/blast.rs::exposure	the anchor's explosion and charge; the respawn is a gap
RodBlock	absent	-	an orientation, not a behaviour
RootedDirtBlock	absent	-	a shape
RotatedPillarBlock	absent	-	an orientation, not a behaviour
SaplingBlock	absent	-	bonemeal and the random tick into a tree; a feature
ScaffoldingBlock	covered	module:engine/law/src/place.rs::scaffolding_state	the climb, the stability, the place
SculkBlock	absent	-	the sculk spread; no module
SculkCatalystBlock	covered	module:engine/law/src/sensors.rs::next_change	the catalyst's bloom deadline
SculkSensorBlock	covered	module:engine/law/src/sensors.rs::next_change	the vibration, the level, the recheck
SculkShriekerBlock	covered	module:engine/law/src/sensors.rs::next_change	the shriek deadline
SculkVeinBlock	absent	-	the spread; no module
SeaPickleBlock	absent	-	the light and the water; no module
SeagrassBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
ShelfBlock	absent	-	a container; no module
ShortDryGrassBlock	absent	-	a shape
ShulkerBoxBlock	covered	module:engine/law/src/block_hooks.rs::shulker_collision_aabb	the box, the sweep, the open state; the contents are `containers`
SignBlock	absent	-	the sign's text and the editor; no module
SkullBlock	absent	-	as the skull base
SlabBlock	covered	module:engine/law/src/place.rs::slab_get_state_for_placement	the place, the replace, the two boxes
SlimeBlock	covered	module:engine/law/src/block_hooks.rs::evaluate_entity_inside	the bounce, the 0.8 friction, the piston pull
SmallDripleafBlock	absent	-	the growth; no module
SmithingTableBlock	absent	-	a menu; no module
SmokerBlock	covered	module:engine/law/src/cooking.rs::tick	as the furnace
SnifferEggBlock	absent	-	the hatch clock; no module
SnowLayerBlock	covered	module:engine/law/src/weather.rs::effect_at	the snow cap and the melt
SnowyBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
SoulFireBlock	covered	module:engine/law/src/fire.rs::next_tick	the soul fire's age and spread
SoulSandBlock	covered	module:engine/law/src/basis/body.rs::friction_drag	the 0.4 speed factor and the bubble column
SpawnerBlock	absent	-	the spawn cycle is `NaturalSpawner`'s cousin; no module
SpeleothemBlock	covered	module:engine/law/src/falling.rs::stalactite_hurt	the dripstone that falls and hurts
SpongeBlock	absent	-	the water absorption; no module
SporeBlossomBlock	absent	-	particles
SpreadingSnowyBlock	absent	-	snowy mycelium/podzol spread; no module
StairBlock	covered	module:engine/law/src/place.rs::stair_get_state_for_placement	the place, the shape, the step-up
StandingSignBlock	absent	-	text
StemBlock	absent	-	the stem's age and the fruit; no module
StonecutterBlock	absent	-	a menu; no module
StructureBlock	absent	-	structure generation; out of scope
SugarCaneBlock	covered	module:engine/law/src/growth.rs::age_cycle	the counter row and the two-below need
SulfurSpikeBlock	absent	-	a new block; no module
SweetBerryBushBlock	absent	-	the age, the hurt, the pick; no module
TallDryGrassBlock	absent	-	a shape
TallFlowerBlock	covered	module:engine/law/src/growth.rs::holds	the two-tall floor rule
TallGrassBlock	absent	-	a shape and the bonemeal
TallSeagrassBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
TargetBlock	absent	-	the arrow's signal; no module
TestBlock	absent	-	the test framework's block; never in his world
TestInstanceBlock	absent	-	as the test block
TntBlock	covered	module:engine/law/src/tnt.rs::respond	the ignite, the prime, the burst
TorchflowerCropBlock	partial	module:engine/law/src/growth.rs::act	the crop rows; the flower's own placement is a gap
TrapDoorBlock	covered	module:engine/law/src/place.rs::trapdoor_get_state_for_placement	the place, the open, the signal, the shape
TrialSpawnerBlock	absent	-	the trial cycle; no module
TripWireBlock	covered	module:engine/law/src/world_hooks.rs::tripwire_tick	the wire, the hook, the signal
TripWireHookBlock	covered	module:engine/law/src/world_hooks.rs::tripwire_hook_calculate_state	as the wire
TurtleEggBlock	absent	-	the hatch and the trample; no module
TwistingVinesBlock	absent	-	the growth and the head; no module
VaultBlock	absent	-	the vault's cycle; no module
VegetationBlock	partial	module:engine/law/src/growth.rs::holds	the floor rule `mayPlaceOn` is a row; bonemeal is absent
VineBlock	partial	module:engine/law/src/climb.rs::climb	the climb is the cell model's climbable flag; the spread is not ported
WallBannerBlock	absent	-	as the banner
WallBlock	partial	module:engine/law/src/basis/cell.rs::rules	the wall_or_gate flag is a row; the wall's own connection is a gap
WallHangingSignBlock	absent	-	text
WallSignBlock	absent	-	text
WallSkullBlock	absent	-	as the skull
WallTorchBlock	covered	module:engine/law/src/redstone.rs::input_signal	as the torch
WaterloggedTransparentBlock	partial	module:engine/law/src/place.rs::horizontal_direction	the placement rule for this shape is in `place`; the per-class row is not written
WeatheringCopperBarsBlock	absent	-	oxidation is a random tick; no module
WeatheringCopperBulbBlock	partial	table:redstone_parts.tsv#redstone_parts_witness	the bulb's latch is a row; the oxidation is absent
WeatheringCopperChainBlock	absent	-	oxidation; no module
WeatheringCopperDoorBlock	partial	module:engine/law/src/interact.rs::is_within_block_interaction_range	the door; the oxidation is absent
WeatheringCopperFullBlock	absent	-	oxidation; no module
WeatheringCopperGolemStatueBlock	absent	-	oxidation and the statue; no module
WeatheringCopperGrateBlock	absent	-	oxidation; no module
WeatheringCopperSlabBlock	partial	module:engine/law/src/place.rs::slab_get_state_for_placement	the slab; the oxidation is absent
WeatheringCopperStairBlock	partial	module:engine/law/src/place.rs::stair_get_state_for_placement	the stair; the oxidation is absent
WeatheringCopperTrapDoorBlock	partial	module:engine/law/src/place.rs::trapdoor_get_state_for_placement	the trapdoor; the oxidation is absent
WeatheringLanternBlock	absent	-	oxidation; no module
WeatheringLightningRodBlock	partial	module:engine/law/src/weather.rs::effect_at	the rod; the oxidation is absent
WebBlock	covered	module:engine/law/src/block_hooks.rs::evaluate_entity_inside	the slow and the 0.25 speed
WeepingVinesBlock	absent	-	the growth; no module
WeightedPressurePlateBlock	covered	module:engine/law/src/world_hooks.rs::weighted_or_binary_signal	the count into a signal
WetSpongeBlock	absent	-	the dry-out; no module
WitherRoseBlock	covered	module:engine/law/src/block_hooks.rs::evaluate_entity_inside	the wither effect on touch
WitherSkullBlock	absent	-	the wither's spawn; no module
WitherWallSkullBlock	absent	-	as the skull
MovingPistonBlock	covered	module:engine/law/src/piston.rs::movement	the push's moving block
PistonBaseBlock	covered	module:engine/law/src/piston.rs::to_push	the push graph, the stickiness, the limits
PistonHeadBlock	covered	module:engine/law/src/piston.rs::bounds	the head's box and its arm
ArmorStandItem	partial	table:decoration.tsv#decoration_witness	the stand's box and aim; the placement's own rules are a gap
ArrowItem	partial	table:projectiles_redstone.tsv#items_law_witness	the arrow body; the tipped arrow's effect is a gap
AxeItem	covered	table:mining_tool_rules.tsv#jar	the tool rules, the strip and the scrape are a gap
BannerItem	absent	-	the banner placement; no module
BedItem	absent	-	the bed's two-block place and the spawn point; no module
BlockItem	covered	module:engine/law/src/place.rs::horizontal_direction	the placement as a word; `place_*` tables
BoatItem	covered	module:engine/law/src/boat.rs::place_boat	the boat's placement on water
BoneMealItem	absent	-	the growth tick per crop is in `growth`; the item's own use is not
BottleItem	absent	-	the water bottle and the dragon breath; no module
BowItem	covered	module:engine/law/src/projectiles.rs::bow_power_for_time	the charge, the power, the crit, the release
BrushItem	absent	-	archaeology; no module
BucketItem	covered	table:world_hooks.tsv#sensors_witness	the bucket's four cases (pick up, place, the fluid write)
BundleItem	absent	-	the bundle's insert; no module
CompassItem	absent	-	the lodestone bind; no module
CrossbowItem	covered	module:engine/law/src/projectiles.rs::crossbow_charge_duration	the charge, the multishot fan, the launch
DebugStickItem	absent	-	an operator item
DiscFragmentItem	absent	-	a fragment; no behaviour
DoubleHighBlockItem	covered	module:engine/law/src/place.rs::door_get_state_for_placement	the two-tall place
DyeItem	absent	-	the dye writes a colour; no module
EggItem	partial	module:engine/law/src/projectiles.rs::arrow_free_tick	the thrown body; the chick is absent
EmptyMapItem	absent	-	the map; no module
EndCrystalItem	absent	-	the crystal's place; no module
EnderEyeItem	absent	-	the eye into a frame; no module
EnderpearlItem	covered	module:engine/law/src/pearl.rs::use_ender_pearl	the throw, the cooldown, the landing
ExperienceBottleItem	absent	-	the bottle; no module
FireChargeItem	covered	module:engine/law/src/fire.rs::ignites	the ignite on a block
FireworkRocketItem	partial	module:engine/law/src/elytra.rs::firework_boost	the boost an elytra spends; the rocket's own flight is absent
FishingRodItem	covered	module:engine/law/src/fishing.rs::new	the cast and the reel
FlintAndSteelItem	covered	module:engine/law/src/fire.rs::ignites	the ignite, the durability
GameMasterBlockItem	absent	-	an operator item
GlowInkSacItem	absent	-	a sign glow; no module
HangingEntityItem	absent	-	the painting and the item frame place; `decoration` holds the frame body, not the place
HangingSignItem	partial	module:engine/law/src/place.rs::door_get_state_for_placement	the two-block place; the text is a gap
HoeItem	covered	table:mining_tool_rules.tsv#jar	the tool rules and the till; `growth`/`farmland` rows hold the moisture
HoneycombItem	absent	-	the wax and the copper scrape; no module
InkSacItem	absent	-	a sign dye; no module
InstrumentItem	absent	-	the goat horn; no module
Item	covered	module:engine/law/src/items.rs::start	the base use and useOn: the use clock, the cooldown, the consumable rows
ItemFrameItem	partial	table:decoration.tsv#decoration_witness	the frame's body; the place is a gap
KnowledgeBookItem	absent	-	an operator item
LeadItem	absent	-	the lead's knot and the tug; no module
LingeringPotionItem	absent	-	the cloud; no module
MaceItem	partial	module:engine/law/src/combat.rs::resolve_player_attack	the smash damage; the wind burst and the fall reset are gaps
MapItem	absent	-	the map's scale and the markers; no module
MinecartItem	covered	module:engine/law/src/minecart.rs::of_property	the cart's placement on a rail
MobBucketItem	absent	-	the mob in a bucket; no module
NameTagItem	absent	-	the name; no module
PlaceOnWaterBlockItem	covered	module:engine/law/src/place.rs::horizontal_direction	the lily pad's place
PotionItem	partial	module:engine/law/src/effects.rs::add_effect	the effect book and the duration scale; the drink is a gap
ScaffoldingBlockItem	covered	module:engine/law/src/place.rs::scaffolding_state	the scaffold's place and its reach
ShearsItem	absent	-	the shear per block is unmodelled; `mining` has no shear rule
ShovelItem	covered	table:mining_tool_rules.tsv#jar	the tool rules and the path; `DirtPathBlock` is a shape
SignItem	partial	module:engine/law/src/place.rs::door_get_state_for_placement	the two-block place; the text is a gap
SmithingTemplateItem	absent	-	the template's recipe; no module
SnowballItem	partial	module:engine/law/src/projectiles.rs::arrow_free_tick	the thrown body
SolidBucketItem	absent	-	the powder snow and the fish bucket; no module
SpawnEggItem	absent	-	the spawn names an entity type and its NBT; no module
SpectralArrowItem	absent	-	the spectral arrow; `projectiles` has only the plain one
SplashPotionItem	absent	-	the splash; no module
SpyglassItem	absent	-	the zoom is rendering
StandingAndWallBlockItem	covered	module:engine/law/src/place.rs::horizontal_direction	the standing/wall pair's place
TippedArrowItem	partial	table:projectiles_redstone.tsv#items_law_witness	the arrow body; the effect is a gap
TridentItem	partial	module:engine/law/src/items.rs::riptide_push	the riptide and the throw; loyalty's return trip is absent
WindChargeItem	partial	module:engine/law/src/explosion.rs::wind_charge_block_hit_center	the block hit; the entity burst is absent
WritableBookItem	absent	-	text
WrittenBookItem	absent	-	text
speed	covered	module:engine/law/src/attributes.rs::abilities	the movement-speed modifier
slowness	covered	module:engine/law/src/attributes.rs::abilities	the negative movement-speed modifier
haste	covered	module:engine/law/src/mining.rs::dig_speed_amplification	the dig-speed modifier
mining_fatigue	covered	module:engine/law/src/mining.rs::mob_effect_amplifier	the negative dig-speed modifier
strength	covered	module:engine/law/src/combat.rs::attack_strength_scale	the attack-damage modifier
instant_health	partial	module:engine/law/src/effects.rs::apply_instantaneous	the instant path; the undead reversal is a gap
instant_damage	partial	module:engine/law/src/effects.rs::apply_instantaneous	as instant health, the other sign
jump_boost	partial	module:engine/law/src/attributes.rs::abilities	the jump-strength attribute; the fall-damage reduction is a gap
nausea	absent	-	the screen warp; rendering
regeneration	covered	table:regen.tsv#server_tick_witness	the 80/10-tick period at food 18 and the amplified one
resistance	partial	module:engine/law/src/core.rs::hurt	the damage reduction; the amplifier cap is a gap
fire_resistance	covered	module:engine/law/src/env_damage.rs::ask	the fire and lava immunity
water_breathing	covered	module:engine/law/src/breath.rs::has_water_breathing	the air-clock exemption
invisibility	absent	-	no mob's sight consults it
blindness	absent	-	the fog; rendering
night_vision	absent	-	the light; rendering
hunger	partial	module:engine/law/src/effects.rs::apply_effect_tick	the exhaustion add; the food drain is a gap
weakness	covered	module:engine/law/src/combat.rs::attack_strength_scale	the negative attack modifier
poison	partial	module:engine/law/src/effects.rs::apply_effect_tick	the 1.0 magic a period; the floor at one health is a gap
wither	partial	module:engine/law/src/effects.rs::apply_effect_tick	the 1.0 a period; the death path is a gap
health_boost	partial	module:engine/law/src/attributes.rs::abilities	the max-health attribute; the removal clamp is a gap
absorption	partial	module:engine/law/src/effects.rs::apply_effect_tick	the absorption resource; the decay is a gap
saturation	partial	module:engine/law/src/effects.rs::apply_effect_tick	the saturation add; the food restore is a gap
glowing	absent	-	an outline; rendering
levitation	absent	-	the vertical push; `basis::body` has no row
luck	absent	-	the loot luck; no loot table exists
unluck	absent	-	as luck
slow_falling	absent	-	the fall speed; `basis::body` has no row
conduit_power	absent	-	the grant; no conduit
dolphins_grace	absent	-	the swim speed; no swim modifier row
bad_omen	absent	-	the raid trigger; no raid
hero_of_the_village	partial	module:engine/law/src/trading.rs::hero_diff	the trade discount is a row; the gift is absent
darkness	absent	-	the fog; rendering
trial_omen	absent	-	the trial spawner; no module
raid_omen	absent	-	the raid; no module
wind_charged	absent	-	the wind-charge burst; no module
weaving	absent	-	the cobweb burst; no module
oozing	absent	-	the slime burst; no module
infested	absent	-	the silverfish burst; no module
breath_of_the_nautilus	absent	-	a new effect; `breath` holds the air clock only
FurnaceBlockEntity	covered	module:engine/law/src/cooking.rs::tick	the station's tick: input, fuel, cook
SmokerBlockEntity	covered	module:engine/law/src/cooking.rs::tick	as the furnace
BlastFurnaceBlockEntity	covered	module:engine/law/src/cooking.rs::tick	as the furnace
HopperBlockEntity	covered	module:engine/law/src/containers.rs::hand_over	the push and the pull
PistonMovingBlockEntity	covered	module:engine/law/src/piston.rs::movement	the moving block's progress
CampfireBlockEntity	partial	module:engine/law/src/cooking.rs::row	the campfire is a cooking station row; the cooldown tick and the spit are gaps
BrewingStandBlockEntity	absent	-	the brew clock; no module
BeaconBlockEntity	absent	-	the beam and the effect grant; no module
BeehiveBlockEntity	absent	-	the occupant list and its release; no module
BellBlockEntity	absent	-	the ring clock; no module
SpawnerBlockEntity	absent	-	the spawn cycle; no module
ConduitBlockEntity	absent	-	the frame count and the effect; no module
JukeboxBlockEntity	absent	-	the song clock; no module
ShulkerBoxBlockEntity	partial	module:engine/law/src/block_hooks.rs::shulker_collision_aabb	the box and the open state; the contents are a container row
SignBlockEntity	absent	-	text and the editor; no module
CrafterBlockEntity	covered	table:redstone_parts.tsv#redstone_parts_witness	the craft on the trigger and the eject
CreakingHeartBlockEntity	absent	-	the heart's link; no module
SculkCatalystBlockEntity	covered	module:engine/law/src/sensors.rs::next_change	the bloom deadline
SculkSensorBlockEntity	partial	module:engine/law/src/sensors.rs::next_change	the vibration deadline; the recalibration clock is a gap
CalibratedSculkSensorBlockEntity	partial	module:engine/law/src/sensors.rs::next_change	as the sensor, its own frequency filter
SculkShriekerBlockEntity	partial	module:engine/law/src/sensors.rs::next_change	the shriek deadline; the warning level is a gap
DaylightDetectorBlockEntity	covered	module:engine/law/src/world_hooks.rs::compute_signal_strength	the light into a signal
TheEndGatewayBlockEntity	absent	-	the gateway's beam and teleport; no module
TrialSpawnerBlockEntity	absent	-	the trial cycle; no module
VaultBlockEntity	absent	-	the vault's cycle; no module
PotentSulfurBlockEntity	absent	-	the new machine; no module
ServerLevel.tickChunk	partial	module:engine/law/src/growth.rs::fires	the random tick: three cells per section a tick, each a `growth`/`weather`/`fire` row. The driver itself is the world model's, and a travelling bot holds no player ticket so the tick is off by default
LevelTicks.getTick	partial	module:engine/law/src/fire.rs::next_tick	a scheduled block tick; fire and the fluid carry deadlines, and no general `LevelTicks` exists
FlowingFluid.tick	covered	module:engine/law/src/fluid_flow.rs::relax	the fluid's scheduled tick, its four orders and the write
FireBlock.tick	covered	module:engine/law/src/fire.rs::next_tick	the spread, the age, the rain
ServerLevel.tickBlockEntities	partial	module:engine/law/src/cooking.rs::tick	a block entity tick; five of the 24 are rows, the rest are not
ServerLevel.advanceWeatherCycle	covered	table:weather.tsv#weather_witness	the rain and thunder timers
ServerLevel.tickPrecipitation	covered	module:engine/law/src/weather.rs::effect_at	the snow cap, the ice, the cauldron fill
ServerLevel.findLightningTargetAround	partial	module:engine/law/src/weather.rs::effect_at	the strike's choice of rod or ground is a row; the bolt's descent is a guess
Level.neighborChanged	covered	module:engine/law/src/neighbor.rs::neighbor_changed	the update fan-out, the shape update, the wire's strength
Level.updateNeighbourForOutputSignal	covered	module:engine/law/src/redstone.rs::container_analog_from_fill	the comparator's read of a container
ServerLevel.doBlockEvents	covered	module:engine/law/src/piston.rs::trigger_event	the scheduled block event; the piston and the note block
ServerLevel.explode	covered	module:engine/law/src/explosion.rs::explosion_entity_effect	the blast, the entity damage, the drops
ServerLevel.tickTime	partial	module:engine/law/src/weather.rs::advance	the sky's timers; the day clock that moves the light level is a gap
NaturalSpawner	absent	-	the spawn cycle: a weighted pick per chunk per tick. No module
CustomSpawner.tick	absent	-	the five: patrol, cat, phantom, wandering trader, village siege. No module
MobSpawnerBlockEntity	absent	-	the spawner's own cycle. No module
Mob.checkDespawn	absent	-	the despawn distance and the random despawn. No module
Entity.push	partial	module:engine/law/src/entity_contact.rs::push_pair	the pair's push is a law row with **no producer**: `sim` never calls it
ServerLevel.tickNonPassenger	partial	module:engine/law/src/sim.rs::step_tick	an entity ticks; `sim` drives the item, the falling block and the fluid only
ChunkMap.updateChunkTracking	absent	-	loaded, ticking and sendable: the server's three levels. `server.md` fixes the meaning; nothing builds it
SculkSpreader.spread	absent	-	the catalyst's bloom across cells; `sensors` holds the deadline, not the spread
Raids	absent	-	the raid's waves and the village POI. No module
WorldBorder	absent	-	the border the body cannot cross. No module
BuiltInLootTables	absent	-	the loot table behind a break, a fishing cast and a chest. No reader exists anywhere in the tree
```

## What I refused, and why

1. **I did not measure the frequencies.** The honest measurement is one command over his world — `world-probe` over
   each track's corridor — and it is not the same thing as what a bot meets: a straight A→B corridor is not the
   bot's path, and the tracks name `minecraft:overworld` while his maps are imported dimensions, so mapping a track
   to a corridor needs a decision the map does not state. Running it would have produced a number wearing a
   measurement's clothes. The weights are guesses, labelled.
2. **I did not enumerate registrations.** `Blocks` registers 881 block fields and `Items` 1,177 item fields; the
   spec says *class*, and a row per registration would count one mechanism eleven times (`Boat` is 11 registrations
   of 4 classes). This is the one definition the census must settle before it freezes — see "Disagreements".
3. **I did not write a module, a row or a table.** No code in this lane, so every `covered` line names something
   that already exists in the tree, and every evidence string was checked against the file it names (106 distinct
   strings: every `module:` path and function exists, every `table:` and its witness binary exist, and the 9 cited
   binaries were run — 97 tests, 0 failed).
4. **I did not repair the 24 covered rows no test names.** They rest on `next_change` (5), `horizontal_direction`
   (3), `toggled_too_frequently` (2), `counts_on_plate` (2), `compute_signal_strength` (2), `age_cycle` (2),
   `abilities` (2), `weighted_or_binary_signal`, `pearl_tick`, `has_water_breathing`, `from_center_size`,
   `container_analog_from_fill`, `button_after_removal`. Naming them is a test edit in files this lane does not own,
   and inventing the test to make the number move is exactly the metric the spec forbids.
5. **I did not let a `partial` become `covered` because a module exists.** The judgement is per row: a class is
   `partial` when the mechanism is in the law and *this class's* row is not (`LeavesBlock` is absent although
   `growth` exists; `SmokerBlockEntity` is covered because the cooking row is the same function as the furnace's).
6. **I did not touch `crowd.tsv`** — still failing `provenance` at this base because its first line is prose — or any
   other lane's table. `kinds.md`'s finding stands and is still open.
7. **I did not add a weight to make the number look better.** The 156 rows at weight 0 are named, not dropped: a
   mechanism that cannot reach him in a thousand ticks is still in nature's inventory, and the census may not shrink
   to flatter the ratio.

## Disagreements, for the census to settle

The spec says the census wins where it and this list disagree, so here are the differences rather than a second
opinion.

1. **86 mob kinds, or 90?** `map/now.md` says "the 86 kinds the jar registers". The jar registers **90**: `EntityTypes`
   declares 160 `EntityType<C>` fields over 142 classes, and 90 of those classes extend `Mob`. The 86 is the set
   outside `MobCategory.MISC`, and the four the filter dropped — `Villager`, `IronGolem`, `SnowGolem`,
   `CopperGolem` — have no `Row` at all. `Villager` is `trading.rs`, which the map marks "scenery, not law". Either
   the map's sentence becomes "the 86 the registry files outside MISC" or the four get rows.
2. **559 rows, or ~1,486?** The spec's example line ("612 of 1486") implies a bit under 1,500 rows. On the spec's own
   wording the jar gives **559**. If `block` and `item` meant *every registration* (881 + 1,177, and 160 entity types) instead of
   every class, the denominator would be 2,331 and the first printed coverage materially lower. This is the one
   definition that changes the number by an order of magnitude, and it must be settled before the hash is taken.
3. **"What the law holds" is a list of modules, not of mechanisms.** `now.md` names weather, light, mining, placing
   and explosions as held. The census agrees the modules exist and measures them: `world` 62 % weighted,
   `effect` 71 %, `block` 87.9 %, `blocks_entity` 89.5 %. The sentence is true of the law and misleading about the
   port; the meter replaces it with the numbers.
4. **No disagreement on the hook counts.** `map/detail/engine.md` says 25 classes override `entityInside`, 9
   `fallOn`, 7 `stepOn`; my scan of declared members gives exactly 25, 9 and 7. It also gives the numbers the map
   does not print: 46 `randomTick`, 52 `tick`, 26 `neighborChanged`, 25 `useItemOn`, 50 `useWithoutItem`,
   30 `getTicker`.
5. **The basis is where the biggest absence lands.** `map/architecture.md` says `basis/` is "seven silos, not a
   composed basis"; from the census's side, four of the five biggest absences want *no new basis call at all*, and
   the one that does (three more media for `basis::body`) is the only place the absence is a missing generator
   rather than a missing row. That is evidence for the map's own reading: the work is rows, and the seam is `body`.

## The yardstick line, unchanged

`law 44609 lines with the tests (23081 code, 21528 test), 124 files; judged 3778 of 26990 (14.0%); witnesses 12200
rows in 98 tables, floor 12200, 64 count-protected`

No row moved, no table was added, so this commit changes none of it.

## The one thing the integrator must know before merging

**Settle class-versus-registration before `scripts/port.census` freezes.** It is the only question that moves the
first printed coverage by a factor of four (559 rows against 2,331), and once the census is hashed to the jar version
the spec forbids changing it quietly. My reading is *class* — the spec says "every class `EntityTypes` registers"
and "every block **class**" — which gives 559 rows; if the fleet wants registrations, the census is 2,331 rows and
this file's classification still applies, one class standing for its registrations.
