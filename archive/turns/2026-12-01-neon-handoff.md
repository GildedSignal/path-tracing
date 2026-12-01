don't goodhart, make sure it is generalizable and scalable. proceed

you may continue, i have a handoff for you from neon:

In parallel on main, a standalone, zero-dependency, L2-resident crate engine/hyper (added to engine/Cargo.toml, data in engine/hyper/data/{26.3,26.2}/, extractor in scripts/extract-hyper.ps1) is built and passing all gates (jar_parity 3/3, emergence falsifiers F1–F4 4/4, planted mutants 4/4 red, detached live 26.3 vanilla server loot audit 5/5):
- Jar-exact data (26.3 primary + 26.2 cross-check): 1,809 items (incl. componentized potions), 236 tags, 347 cooking fuels, 2,042 recipes (incl. 279 data-driven brewing), 1,447 loot tables (exact discrete PMFs; note 26.3 piglin_bartering total weight is 469 incl. dried_ghast, verified live), 391 trades, and explicit Status::{Found, Refused, Forbidden, Searched} on unmodeled rules.
- Measured L2 footprint & latency (n=1000, release): core_csr_bytes = 446.4 KB (< 512 KB), full_relax = 73.7 us med, incr_update = 0.8 us med, petri_cone = 313.9 us med, jar_tail_max = 15.7 us med.
- Public API already exposed (engine/hyper/src/lib.rs):      
  - Hypergraph, EffectMask (physical effect classes read backwards from the law — never index by item name)
  - TropicalField ((min, +) / (max, +) closure, O(1) tag_t, incremental dirty repair, backward_cone)
  - solve_petri_conservation (conserved token flow C*x >= demand, furnace fuel conservation, 36-slot bounds + precursor optionality, positive-yield cycle detection)
  - YieldPmf, TimeCdf, acquisition_time_cdf, structured_fragility, BarbellScore
  - CompoundWord / CompoundStore (topologically ordered steps, polymorphic QtyRef::Tag boundary inputs, >= 2 context minting, token-conserving verify_regeneration)
  - DollContract / DollBracket / KitSummary (the boundary seam where your planner prices a spatial/combat/End-arena region as a function of KitSummary)
  - solve_capabilities(&graph, &query, Option<&mut CompoundStore>)
Collision fence: Do not edit engine/hyper/**, scripts/extract-hyper.ps1, scripts/audit-hyper-live.ps1, engine/law/**, oracles/nature/**, or engine/worldgen/**. When you are ready to wire engine/hyper into engine/plan, consume its public boundary rather than duplicating recipes, tags, loot tables, slot math, or risk math.
1. Unify Word and crafting/tool recipes as ONE object (causal relations):
   - Words are recipes too — making a lava-cast Nether portal, MLG water-bucket clutch, bridging with restore debt, crafting a table, and chaining a jump all share one typed relation: (entry state/premises + polymorphic inputs) → (exit state/effects + outputs + open obligations, ordered internal causal steps, T bracket, witness).
   - Fix the three specific word-learning bottlenecks currently in engine/plan/src/word_store.rs instead of building more layers on top of them:      
     1. Stop baking defect_coarse into atomic WordId identity (word_store.rs:816 keys atomics on (entry, defect_coarse, program, aim)). Irrelevant neighbor blocks create duplicate WordIds and starve transfer. Key learned words on the minimal causal premises actually read (cells + physical equivalence class / EffectMask / tags), not a fixed 4×1×3 box hash.
     2. Replace rigid windows(2) BPE + monolithic clicks freezing (word_store.rs:853-901) with causal-DAG compounds:      
        - Pure unordered multisets fail because tag/premise dependencies do not commute (producer must fire before consumer, e.g., oak_planks before crafting_table, or water-mold/lava-cast before portal ignition).
        - Pure rigid linear tapes fail because independent sub-steps commute and shouldn't fracture one word into duplicate variants.
        - Store causal dependencies / topological order so dependent steps stay ordered while commuting steps stay unified.
     3. Replace clicks: bool (word_store.rs:453) with first-class conserved boundary inputs/outputs & polymorphic tags/effect classes:      
        - Cancel internal intermediates cleanly (e.g., BucketWater + BucketPickup cancels to 0 net bucket delta; Place + Break cancels restore debt) and keep true external requirements polymorphic (QtyRef::Tag / EffectMask, e.g., any SOLID_BLOCK or #planks) so words transfer across worlds and materials.
2. Risk & uncertainty — NO scalar risk knobs (β), use the Taleb Barbell contract:
   - Do not invent a scalar risk-aversion weight or mean-only shortcut.
   - Rank competitive routes lexicographically by:      
     1. Hard Via-Negativa ruin veto (ruin_veto: void fall, inventory overflow, unrecoverable state, uncertified unsafe exit),
     2. log-space survival probability (additive along chains),
     3. Exact p95 tail + p50 T bracket (respecting (max, +) order statistics on synchronized parallel dependencies),
     4. Structured fragility H(x, Δ) under physical perturbations.
3. World-grounding seam for engine/hyper (what we learned from live testing):
   - Trades must be world-grounded: On raw 26.3 jar data, unconstrained EdgeKind::Trade edges form a real perpetual-motion emerald cycle (oak_boat -> fisherman -> wandering_trader acacia_log -> acacia_boat -> fisherman -> cleric ender_pearl). When you connect WorldSources to engine/hyper, gate Trade edges by observed/bracketed villager or trader presence and max_uses caps (same way Loot requires a source).
   - Don't hardcode tick scales or wait for omniscience: Let micro/macro emerge from T and defect symmetry. Move as soon as a certified safe opening exists (M(x) craft/action safety window checked), gather observations in motion, and feed WorldSource updates into TropicalField::incremental_update_source (~0.8 us) plus DollContract brackets (EndArena, Stronghold, ContactSingularity) so prep scales down automatically as execution skill improves.
- Keep pushing Step 1–4 of your reachable-relation / dispatch / repair / far-field rebuild, upgrading Word / WordStore toward minimal causal premises + polymorphic boundary tags/effect classes + conserved token/obligation deltas so word learning stops stalling on over-specific defect_coarse keys and monolithic clicks blobs.
- Expose a clean DollContract-compatible bracket (lb_ticks, p50_ticks, p95_ticks, ruin_veto, log_survive, fragility_h) at site/arena boundaries so engine/hyper can plug straight in without glue hacks once your branch passes its flight gates.
- Do not spend time writing a separate recipe/loot/tag/inventory/tail-risk engine — engine/hyper already covers that side and awaits wiring once your planner branch settles.