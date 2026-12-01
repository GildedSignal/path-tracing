//! Zero-dependency TSV loader packing jar-extracted tables into L2-resident CSR arrays.

use std::{
    collections::HashMap,
    fs,
    mem::size_of,
    path::{Path, PathBuf},
};

use crate::{
    bitboard::{EdgeBits, NodeBits, TagBits},
    schema::*,
};

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct LootPoolSpec {
    pub entry_start: u32,
    pub rolls_min: u8,
    pub rolls_max: u8,
    pub entry_len: u16,
    pub total_weight: u32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct LootEntrySpec {
    pub weight: u16,
    /// `0xFFFF` = empty, bit 15 set (`0x8000 | tid`) = Tag, else Item(nid).
    pub target_packed: u16,
    pub count_min: u8,
    pub count_max: u8,
    pub cond_mask: u16,
}

impl LootEntrySpec {
    #[inline]
    pub fn pack_target(target: Option<QtyRef>) -> u16 {
        match target {
            None => 0xFFFF,
            Some(QtyRef::Item(NodeId(id))) => id & 0x7FFF,
            Some(QtyRef::Tag(TagId(id))) => 0x8000 | (id & 0x3FFF),
        }
    }

    #[inline]
    pub fn target(&self) -> Option<QtyRef> {
        if self.target_packed == 0xFFFF {
            None
        } else if (self.target_packed & 0x8000) != 0 {
            Some(QtyRef::Tag(TagId(self.target_packed & 0x3FFF)))
        } else {
            Some(QtyRef::Item(NodeId(self.target_packed)))
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hypergraph {
    pub mc_version: String,
    pub data_version: u32,
    pub items: Vec<ItemMeta>,
    pub item_names: Vec<String>,
    pub item_components: Vec<String>,
    pub name_to_node: HashMap<String, NodeId>,
    pub tag_names: Vec<String>,
    pub tag_to_id: HashMap<String, TagId>,
    pub tag_members: Vec<NodeBits>,
    pub tag_member_lists: Vec<Vec<NodeId>>,
    pub fuel_burn_ticks: Vec<u32>, // indexed by NodeId.0 (0 if non-fuel)
    pub edges: Vec<Hyperedge>,
    pub edge_names: Vec<String>,
    pub inputs: Vec<QtyTerm>,
    pub outputs: Vec<QtyTerm>,
    pub loot_pools: Vec<LootPoolSpec>,
    pub loot_entries: Vec<LootEntrySpec>,
    pub loot_pool_ranges: Vec<(u32, u16)>, // indexed by edge.yield_idx when kind == Loot
    pub pmf_terms: Vec<PmfTerm>,
    /// Reverse CSR: `node_prod_offsets[nid..nid+2]` slices `node_prod_edges`.
    pub node_prod_offsets: Vec<u32>,
    pub node_prod_edges: Vec<EdgeId>,
    /// Effect bit -> NodeBits ("law read backwards")
    pub effect_index: [NodeBits; 32],
    /// Edges that carry `Status::Refused`
    pub refused_edges: EdgeBits,
    /// Tag bits per node (which tags contain this node)
    pub node_tags: Vec<TagBits>,
    /// Per-node mining tier & break ticks derived from `mining.tsv`.
    pub mining_rules: Vec<MiningRule>,
    /// Packed catalyst requirement per edge (`0xFFFF` = none, `0x8000 | tid` = Tag, else Item).
    pub edge_catalyst: Vec<u16>,
    /// Trade metadata indexed via `edge.yield_idx` when `edge.kind == EdgeKind::Trade`.
    pub trade_meta: Vec<TradeMeta>,
    pub trade_prof_to_id: HashMap<String, u16>,
}

impl Hypergraph {
    pub fn default_data_dir(mc_version: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(mc_version)
    }

    pub fn load_version(mc_version: &str) -> Result<Self, String> {
        Self::load_dir(&Self::default_data_dir(mc_version), mc_version)
    }

    pub fn load_dir(dir: &Path, mc_version: &str) -> Result<Self, String> {
        let ver_txt = fs::read_to_string(dir.join("version.txt"))
            .map_err(|e| format!("read version.txt in {}: {e}", dir.display()))?;
        let data_version: u32 = ver_txt
            .trim()
            .parse()
            .map_err(|e| format!("parse version.txt: {e}"))?;

        // 1. items.tsv
        let items_txt = fs::read_to_string(dir.join("items.tsv"))
            .map_err(|e| format!("read items.tsv: {e}"))?;
        let mut items = Vec::new();
        let mut item_names = Vec::new();
        let mut item_components = Vec::new();
        let mut name_to_node = HashMap::new();
        let mut comp_intern: HashMap<String, u16> = HashMap::new();
        comp_intern.insert("-".to_string(), 0);
        let mut effect_index = [NodeBits::new(); 32];

        for (line_no, line) in items_txt.lines().enumerate() {
            if line_no == 0 || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 8 {
                return Err(format!("items.tsv line {line_no}: expected 8 cols"));
            }
            let nid: u16 = cols[0].parse().map_err(|e| format!("items id: {e}"))?;
            let item_name = cols[1].to_string();
            let comp_str = cols[2].to_string();
            let base_item: u16 = cols[3].parse().map_err(|e| format!("base_item: {e}"))?;
            let mut max_stack: u8 = cols[4].parse().map_err(|e| format!("max_stack: {e}"))?;
            if cfg!(feature = "mutant-ignore-slots") {
                max_stack = 64;
            }
            let food_nutrition: u8 = cols[5].parse().unwrap_or(0);
            let food_sat_milli: u16 = cols[6].parse().unwrap_or(0);
            let eff_raw = u64::from_str_radix(cols[7].trim(), 16).unwrap_or(0);

            let comp_id = if cfg!(feature = "mutant-drop-brewing-component") {
                0
            } else {
                let next_id = comp_intern.len() as u16;
                *comp_intern.entry(comp_str.clone()).or_insert(next_id)
            };

            let key = if comp_str == "-" {
                item_name.clone()
            } else {
                format!("{item_name}[{comp_str}]")
            };
            name_to_node.insert(key, NodeId(nid));
            let meta = ItemMeta {
                id: NodeId(nid),
                base_item,
                component_tag: comp_id,
                max_stack,
                food_nutrition,
                food_sat_milli,
                effect_mask: EffectMask(eff_raw),
            };
            items.push(meta);
            item_names.push(item_name);
            item_components.push(comp_str);

            for bit in 0..32 {
                if (eff_raw & (1u64 << bit)) != 0 {
                    effect_index[bit].set(nid as usize);
                }
            }
        }

        // Virtual capability nodes (`<= 4`, well inside `NodeBits = BitSet<30>`)
        for (vname, veff) in [
            ("hyper:world_water", EffectMask::FLUID_WATER),
            ("hyper:world_lava", EffectMask::FLUID_LAVA),
            ("hyper:nether_portal", EffectMask::PORTAL_FRAME),
            ("hyper:end_portal", EffectMask::PORTAL_FRAME),
        ] {
            let vid = items.len() as u16;
            items.push(ItemMeta {
                id: NodeId(vid),
                base_item: vid,
                component_tag: 0,
                max_stack: 1,
                food_nutrition: 0,
                food_sat_milli: 0,
                effect_mask: veff,
            });
            item_names.push(vname.to_string());
            item_components.push("-".to_string());
            name_to_node.insert(vname.to_string(), NodeId(vid));
            for bit in 0..32 {
                if (veff.0 & (1u64 << bit)) != 0 {
                    effect_index[bit].set(vid as usize);
                }
            }
        }

        // 2. tags.tsv
        let tags_txt = fs::read_to_string(dir.join("tags.tsv"))
            .map_err(|e| format!("read tags.tsv: {e}"))?;
        let mut tag_names = Vec::new();
        let mut tag_to_id = HashMap::new();
        let mut tag_members = Vec::new();
        let mut tag_member_lists = Vec::new();
        let mut node_tags = vec![TagBits::new(); items.len()];

        for (line_no, line) in tags_txt.lines().enumerate() {
            if line_no == 0 || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 3 {
                return Err(format!("tags.tsv line {line_no}: expected 3 cols"));
            }
            let tid: u16 = cols[0].parse().map_err(|e| format!("tag_id: {e}"))?;
            let tname = cols[1].to_string();
            tag_to_id.insert(tname.clone(), TagId(tid));
            tag_names.push(tname);
            let mut bits = TagBits::new();
            let _ = &mut bits;
            let mut nbits = NodeBits::new();
            let mut list = Vec::new();
            if cols[2] != "-" {
                for tok in cols[2].split(',') {
                    if let Ok(nid) = tok.parse::<u16>() {
                        nbits.set(nid as usize);
                        list.push(NodeId(nid));
                        if (nid as usize) < node_tags.len() {
                            node_tags[nid as usize].set(tid as usize);
                        }
                    }
                }
            }
            tag_members.push(nbits);
            tag_member_lists.push(list);
        }

        // 3. fuels.tsv
        let fuels_txt = fs::read_to_string(dir.join("fuels.tsv"))
            .map_err(|e| format!("read fuels.tsv: {e}"))?;
        let mut fuel_burn_ticks = vec![0u32; items.len()];
        for (line_no, line) in fuels_txt.lines().enumerate() {
            if line_no == 0 || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 2 {
                if let Some(&nid) = name_to_node.get(cols[0]) {
                    fuel_burn_ticks[nid.0 as usize] = cols[1].parse().unwrap_or(0);
                }
            }
        }

        let mut edges = Vec::new();
        let mut edge_names = Vec::new();
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let mut loot_pools = Vec::new();
        let mut loot_entries = Vec::new();
        let mut loot_pool_ranges = Vec::new();
        let pmf_terms = Vec::new();
        let mut node_producers = vec![Vec::new(); items.len()];
        let mut refused_edges = EdgeBits::new();
        let mut refusal_intern: HashMap<String, u16> = HashMap::new();

        let parse_qty_ref = |raw: &str| -> Option<QtyRef> {
            if let Some(rest) = raw.strip_prefix("item:") {
                #[cfg(feature = "mutant-drop-brewing-component")]
                let lookup_key = rest.split('[').next().unwrap_or(rest);
                #[cfg(not(feature = "mutant-drop-brewing-component"))]
                let lookup_key = rest;
                name_to_node.get(lookup_key).copied().map(QtyRef::Item)
            } else if let Some(rest) = raw.strip_prefix("tag:") {
                tag_to_id.get(rest).copied().map(QtyRef::Tag)
            } else if let Some(rest) = raw.strip_prefix("alt:") {
                // First concrete option as fallback ref if an array ingredient isn't a tag
                let first = rest.split('|').next()?;
                let key = if first.contains(':') {
                    first.to_string()
                } else {
                    format!("minecraft:{first}")
                };
                name_to_node.get(&key).copied().map(QtyRef::Item)
            } else {
                None
            }
        };

        let parse_spec = |spec: &str, dst: &mut Vec<QtyTerm>| -> (u32, u16) {
            let start = dst.len() as u32;
            if spec == "-" || spec.is_empty() {
                return (start, 0);
            }
            for tok in spec.split(';') {
                if let Some((left, cnt_s)) = tok.rsplit_once(':') {
                    if let (Some(qref), Ok(cnt)) = (parse_qty_ref(left), cnt_s.parse::<u16>()) {
                        dst.push(QtyTerm { target: qref, count: cnt });
                    }
                }
            }
            let len = (dst.len() as u32 - start) as u16;
            (start, len)
        };

        // 4. recipes.tsv
        let recipes_txt = fs::read_to_string(dir.join("recipes.tsv"))
            .map_err(|e| format!("read recipes.tsv: {e}"))?;
        for (line_no, line) in recipes_txt.lines().enumerate() {
            if line_no == 0 || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 9 {
                return Err(format!("recipes.tsv line {line_no}: expected 9 cols"));
            }
            let eid = EdgeId(edges.len() as u32);
            let name = cols[1].to_string();
            let station = parse_station(cols[3]);
            let ticks: u32 = cols[4].parse().unwrap_or(1);
            let (in_start, in_len) = parse_spec(cols[5], &mut inputs);
            let (out_start, out_len) = parse_spec(cols[6], &mut outputs);
            let status = if cols[7] == "Found" {
                Status::Found
            } else {
                let rcode = refusal_intern.len() as u16 + 1;
                let c = *refusal_intern.entry(cols[8].to_string()).or_insert(rcode);
                refused_edges.set(eid.0 as usize);
                Status::Refused(c)
            };
            edges.push(Hyperedge {
                id: eid,
                kind: EdgeKind::Recipe,
                station,
                status,
                base_ticks: ticks,
                input_start: in_start,
                input_len: in_len,
                output_start: out_start,
                output_len: out_len,
                condition_mask: 0,
                yield_idx: u32::MAX,
                obligation_ticks: 0,
            });
            edge_names.push(name);
            if status == Status::Found {
                for t in &outputs[out_start as usize..(out_start as usize + out_len as usize)] {
                    if let QtyRef::Item(nid) = t.target {
                        node_producers[nid.0 as usize].push(eid);
                    }
                }
            }
        }

        // 5. loot.tsv
        let loot_txt = fs::read_to_string(dir.join("loot.tsv"))
            .map_err(|e| format!("read loot.tsv: {e}"))?;
        for (line_no, line) in loot_txt.lines().enumerate() {
            if line_no == 0 || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 7 {
                return Err(format!("loot.tsv line {line_no}: expected 7 cols"));
            }
            let eid = EdgeId(edges.len() as u32);
            let source_name = cols[2].to_string();
            let cond_mask = u32::from_str_radix(cols[3], 16).unwrap_or(0);
            let pools_str = cols[4];
            let status = if cols[5] == "Found" {
                Status::Found
            } else {
                let rcode = refusal_intern.len() as u16 + 1;
                let c = *refusal_intern.entry(cols[6].to_string()).or_insert(rcode);
                refused_edges.set(eid.0 as usize);
                Status::Refused(c)
            };

            let pool_start = loot_pools.len() as u32;
            let out_start = outputs.len() as u32;
            let mut seen_out: Vec<NodeId> = Vec::new();
            if pools_str != "-" {
                for pool_tok in pools_str.split('|') {
                    let pparts: Vec<&str> = pool_tok.splitn(3, '@').collect();
                    if pparts.len() < 3 {
                        continue;
                    }
                    let (rmin, rmax) = parse_range_u16(pparts[0], 1, 1);
                    let total_weight: u32 = pparts[1].parse().unwrap_or(1).max(1);
                    let e_start = loot_entries.len() as u32;
                    let entries_str = pparts[2];
                    if !entries_str.is_empty() {
                        for en_tok in entries_str.split(';') {
                            let ep: Vec<&str> = en_tok.split('@').collect();
                            if ep.len() < 4 {
                                continue;
                            }
                            let w: u32 = ep[0].parse().unwrap_or(1);
                            let target = if ep[1] == "empty" || ep[1].starts_with("table:") {
                                None
                            } else {
                                parse_qty_ref(ep[1])
                            };
                            let (cmin, cmax) = parse_range_u16(ep[2], 1, 1);
                            let econd = u32::from_str_radix(ep[3], 16).unwrap_or(0);
                            if let Some(QtyRef::Item(nid)) = target {
                                if !seen_out.contains(&nid) {
                                    seen_out.push(nid);
                                    outputs.push(QtyTerm { target: QtyRef::Item(nid), count: cmax.max(1) });
                                }
                            } else if let Some(QtyRef::Tag(tid)) = target {
                                outputs.push(QtyTerm { target: QtyRef::Tag(tid), count: cmax.max(1) });
                            }
                            loot_entries.push(LootEntrySpec {
                                weight: w.min(u16::MAX as u32) as u16,
                                target_packed: LootEntrySpec::pack_target(target),
                                count_min: cmin.min(255) as u8,
                                count_max: cmax.min(255) as u8,
                                cond_mask: (econd & 0xFFFF) as u16,
                            });
                        }
                    }
                    let e_len = (loot_entries.len() as u32 - e_start) as u16;
                    loot_pools.push(LootPoolSpec {
                        entry_start: e_start,
                        rolls_min: rmin.min(255) as u8,
                        rolls_max: rmax.min(255) as u8,
                        entry_len: e_len,
                        total_weight,
                    });
                }
            }
            let pool_len = (loot_pools.len() as u32 - pool_start) as u16;
            let yield_idx = loot_pool_ranges.len() as u32;
            loot_pool_ranges.push((pool_start, pool_len));
            let out_len = (outputs.len() as u32 - out_start) as u16;

            edges.push(Hyperedge {
                id: eid,
                kind: EdgeKind::Loot,
                station: Station::None,
                status,
                base_ticks: 20, // nominal action cost; travel/fight T lives on WorldSource / Doll
                input_start: 0,
                input_len: 0,
                output_start: out_start,
                output_len: out_len,
                condition_mask: cond_mask,
                yield_idx,
                obligation_ticks: 0,
            });
            edge_names.push(source_name);
            if status == Status::Found {
                for nid in seen_out {
                    node_producers[nid.0 as usize].push(eid);
                }
            }
        }

        // 6. trades.tsv
        let mut trade_meta = Vec::new();
        let mut trade_prof_to_id: HashMap<String, u16> = HashMap::new();
        let trades_txt = fs::read_to_string(dir.join("trades.tsv"))
            .map_err(|e| format!("read trades.tsv: {e}"))?;
        for (line_no, line) in trades_txt.lines().enumerate() {
            if line_no == 0 || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 10 {
                return Err(format!("trades.tsv line {line_no}: expected 10 cols"));
            }
            let eid = EdgeId(edges.len() as u32);
            let prof = cols[1];
            let lvl = cols[2];
            let next_pid = trade_prof_to_id.len() as u16;
            let prof_id = *trade_prof_to_id.entry(prof.to_string()).or_insert(next_pid);
            let max_uses: u8 = cols[5].parse::<u16>().unwrap_or(12).min(255) as u8;
            let (in_start, in_len) = parse_spec(cols[3], &mut inputs);
            let (out_start, out_len) = parse_spec(cols[4], &mut outputs);
            let status = if cols[8] == "Found" {
                Status::Found
            } else {
                let rcode = refusal_intern.len() as u16 + 1;
                let c = *refusal_intern.entry(cols[9].to_string()).or_insert(rcode);
                refused_edges.set(eid.0 as usize);
                Status::Refused(c)
            };
            let lvl_num: u32 = lvl.parse().unwrap_or(1).max(1);
            let trade_ticks = if prof == "wandering_trader" {
                80
            } else {
                20 * lvl_num
            };
            let tidx = trade_meta.len() as u32;
            trade_meta.push(TradeMeta {
                prof_id,
                level: lvl_num.min(255) as u8,
                max_uses,
            });
            edges.push(Hyperedge {
                id: eid,
                kind: EdgeKind::Trade,
                station: Station::None,
                status,
                base_ticks: trade_ticks,
                input_start: in_start,
                input_len: in_len,
                output_start: out_start,
                output_len: out_len,
                condition_mask: 0,
                yield_idx: tidx,
                obligation_ticks: 0,
            });
            edge_names.push(format!("trade:{prof}:L{lvl}"));
            if status == Status::Found {
                for t in &outputs[out_start as usize..(out_start as usize + out_len as usize)] {
                    if let QtyRef::Item(nid) = t.target {
                        node_producers[nid.0 as usize].push(eid);
                    }
                }
            }
        }

        // 7. World-law capability hyperedges (`EdgeKind::LawEffect`, jar-derived physical transformations)
        let mut law_catalysts: HashMap<u32, u16> = HashMap::new();
        let mut push_law_edge = |name: &str,
                                 ins: &[(NodeId, u16)],
                                 outs: &[(NodeId, u16)],
                                 ticks: u32,
                                 catalyst: Option<QtyRef>| {
            let eid = EdgeId(edges.len() as u32);
            let in_start = inputs.len() as u32;
            for &(nid, cnt) in ins {
                inputs.push(QtyTerm { target: QtyRef::Item(nid), count: cnt });
            }
            let out_start = outputs.len() as u32;
            for &(nid, cnt) in outs {
                outputs.push(QtyTerm { target: QtyRef::Item(nid), count: cnt });
                node_producers[nid.0 as usize].push(eid);
            }
            edges.push(Hyperedge {
                id: eid,
                kind: EdgeKind::LawEffect,
                station: Station::None,
                status: Status::Found,
                base_ticks: ticks,
                input_start: in_start,
                input_len: ins.len() as u16,
                output_start: out_start,
                output_len: outs.len() as u16,
                condition_mask: 0,
                yield_idx: u32::MAX,
                obligation_ticks: 0,
            });
            edge_names.push(name.to_string());
            if let Some(cat) = catalyst {
                law_catalysts.insert(eid.0, LootEntrySpec::pack_target(Some(cat)));
            }
        };

        if let (Some(bucket), Some(w_src), Some(wb), Some(lava), Some(obs), Some(np), Some(fs), Some(fc), Some(eye), Some(ep)) = (
            name_to_node.get("minecraft:bucket").copied(),
            name_to_node.get("hyper:world_water").copied(),
            name_to_node.get("minecraft:water_bucket").copied(),
            name_to_node.get("hyper:world_lava").copied(),
            name_to_node.get("minecraft:obsidian").copied(),
            name_to_node.get("hyper:nether_portal").copied(),
            name_to_node.get("minecraft:flint_and_steel").copied(),
            name_to_node.get("minecraft:fire_charge").copied(),
            name_to_node.get("minecraft:ender_eye").copied(),
            name_to_node.get("hyper:end_portal").copied(),
        ) {
            push_law_edge("law:water_fill", &[(bucket, 1), (w_src, 1)], &[(wb, 1)], 5, None);
            push_law_edge("law:lava_cast_obsidian", &[(lava, 1)], &[(obs, 1)], 20, Some(QtyRef::Item(wb)));
            push_law_edge("law:nether_portal_flint", &[(obs, 10)], &[(np, 1)], 40, Some(QtyRef::Item(fs)));
            push_law_edge("law:nether_portal_fire_charge", &[(obs, 10), (fc, 1)], &[(np, 1)], 40, None);
            push_law_edge("law:end_portal_activate", &[(eye, 12)], &[(ep, 1)], 30, None);
        }

        // Build per-edge catalyst table (stations + LawEffect catalysts)
        let mut edge_catalyst = vec![0xFFFFu16; edges.len()];
        let st_ct = name_to_node.get("minecraft:crafting_table").copied();
        let st_fu = name_to_node.get("minecraft:furnace").copied();
        let st_bf = name_to_node.get("minecraft:blast_furnace").copied();
        let st_sm = name_to_node.get("minecraft:smoker").copied();
        let st_sc = name_to_node.get("minecraft:stonecutter").copied();
        let st_st = name_to_node.get("minecraft:smithing_table").copied();
        let st_bw = name_to_node.get("minecraft:brewing_stand").copied();
        for (i, e) in edges.iter().enumerate() {
            if let Some(&packed) = law_catalysts.get(&(i as u32)) {
                edge_catalyst[i] = packed;
                continue;
            }
            let st_item = match e.station {
                Station::CraftingTable => st_ct,
                Station::Furnace => st_fu,
                Station::BlastFurnace => st_bf,
                Station::Smoker => st_sm,
                Station::Stonecutter => st_sc,
                Station::SmithingTable => st_st,
                Station::BrewingStand => st_bw,
                _ => None,
            };
            if let Some(nid) = st_item {
                edge_catalyst[i] = LootEntrySpec::pack_target(Some(QtyRef::Item(nid)));
            }
        }

        // 8. mining.tsv
        let mut mining_rules = vec![MiningRule::default(); items.len()];
        let mut has_canonical_block = vec![false; items.len()];
        if let Ok(mining_txt) = fs::read_to_string(dir.join("mining.tsv")) {
            for (line_no, line) in mining_txt.lines().enumerate() {
                if line_no == 0 || line.trim().is_empty() {
                    continue;
                }
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() < 8 {
                    continue;
                }
                let block_name = cols[0];
                let drop_name = cols[1];
                let Some(&drop_nid) = name_to_node.get(drop_name) else { continue };
                let req_tool: u8 = cols[3].parse().unwrap_or(0);
                let min_tier: u8 = cols[5].parse().unwrap_or(0);
                let ticks_tier: u16 = cols[7].parse().unwrap_or(20);
                let di = drop_nid.0 as usize;

                // Skip crafted utility blocks whose own recipe consumes this drop (e.g. ender_chest -> obsidian)
                let is_crafted_from_drop = name_to_node.get(block_name).is_some_and(|&bnid| {
                    bnid != drop_nid
                        && node_producers[bnid.0 as usize].iter().any(|&peid| {
                            let pe = &edges[peid.0 as usize];
                            pe.kind == EdgeKind::Recipe
                                && inputs[pe.input_start as usize..(pe.input_start as usize + pe.input_len as usize)]
                                    .iter()
                                    .any(|t| t.target == QtyRef::Item(drop_nid))
                        })
                });
                if is_crafted_from_drop {
                    continue;
                }

                let is_exact_block = block_name == drop_name;
                let rule = MiningRule {
                    min_pick_tier: if cfg!(feature = "mutant-ignore-tool-tier") { 0 } else { min_tier },
                    requires_tool: if cfg!(feature = "mutant-ignore-tool-tier") { 0 } else { req_tool },
                    ticks_min_tool: ticks_tier,
                };
                if is_exact_block || (!has_canonical_block[di] && mining_rules[di].ticks_min_tool == 0) {
                    mining_rules[di] = rule;
                    if is_exact_block {
                        has_canonical_block[di] = true;
                    }
                } else if !has_canonical_block[di] && rule.min_pick_tier < mining_rules[di].min_pick_tier {
                    mining_rules[di] = rule;
                }
            }
        }

        // Flatten `node_producers` into compact CSR `(node_prod_offsets, node_prod_edges)`
        let mut node_prod_offsets = Vec::with_capacity(items.len() + 1);
        let mut node_prod_edges = Vec::new();
        for list in node_producers {
            node_prod_offsets.push(node_prod_edges.len() as u32);
            node_prod_edges.extend(list);
        }
        node_prod_offsets.push(node_prod_edges.len() as u32);

        Ok(Self {
            mc_version: mc_version.to_string(),
            data_version,
            items,
            item_names,
            item_components,
            name_to_node,
            tag_names,
            tag_to_id,
            tag_members,
            tag_member_lists,
            fuel_burn_ticks,
            edges,
            edge_names,
            inputs,
            outputs,
            loot_pools,
            loot_entries,
            loot_pool_ranges,
            pmf_terms,
            node_prod_offsets,
            node_prod_edges,
            effect_index,
            refused_edges,
            node_tags,
            mining_rules,
            edge_catalyst,
            trade_meta,
            trade_prof_to_id,
        })
    }

    #[inline]
    pub fn edge_catalyst_ref(&self, eid: EdgeId) -> Option<QtyRef> {
        let p = self.edge_catalyst[eid.0 as usize];
        LootEntrySpec {
            weight: 0,
            target_packed: p,
            count_min: 0,
            count_max: 0,
            cond_mask: 0,
        }
        .target()
    }

    #[inline]
    pub fn trade_info(&self, eid: EdgeId) -> Option<TradeMeta> {
        let e = &self.edges[eid.0 as usize];
        if e.kind == EdgeKind::Trade && (e.yield_idx as usize) < self.trade_meta.len() {
            Some(self.trade_meta[e.yield_idx as usize])
        } else {
            None
        }
    }

    #[inline]
    pub fn trade_prof_id(&self, prof: &str) -> Option<u16> {
        self.trade_prof_to_id.get(prof).copied()
    }

    /// Builds a `WorldSource` whose `per_unit_ticks` and `required_catalyst` (`hyper:pickaxe_tier_K`)
    /// emerge directly from jar-extracted `mining.tsv`.
    pub fn mining_source(
        &self,
        node: NodeId,
        travel_lb: u32,
        travel_p50: u32,
        travel_p95: u32,
        stock_limit: Option<u32>,
    ) -> WorldSource {
        let rule = self.mining_rules.get(node.0 as usize).copied().unwrap_or_default();
        let req_cat = if rule.min_pick_tier >= 1 && !cfg!(feature = "mutant-ignore-tool-tier") {
            let tname = format!("hyper:pickaxe_tier_{}", rule.min_pick_tier.min(4));
            self.tag(&tname).map(QtyRef::Tag)
        } else {
            None
        };
        WorldSource {
            node,
            travel_lb,
            travel_p50,
            travel_p95,
            per_unit_ticks: (rule.ticks_min_tool as u32).max(10),
            yield_dist: YieldDist::Exact(1),
            stock_limit,
            safe_craft_window: 200,
            fragility_delta: 20,
            required_catalyst: req_cat,
        }
    }

    /// Convenience constructor for non-mining world sources (drops, pools, looted entities).
    pub fn simple_source(
        &self,
        node: NodeId,
        travel_lb: u32,
        travel_p50: u32,
        travel_p95: u32,
        per_unit_ticks: u32,
        stock_limit: Option<u32>,
    ) -> WorldSource {
        WorldSource {
            node,
            travel_lb,
            travel_p50,
            travel_p95,
            per_unit_ticks,
            yield_dist: YieldDist::Exact(1),
            stock_limit,
            safe_craft_window: 200,
            fragility_delta: 20,
            required_catalyst: None,
        }
    }

    #[inline]
    pub fn producers(&self, nid: NodeId) -> &[EdgeId] {
        let i = nid.0 as usize;
        if i + 1 >= self.node_prod_offsets.len() {
            return &[];
        }
        let s = self.node_prod_offsets[i] as usize;
        let e = self.node_prod_offsets[i + 1] as usize;
        &self.node_prod_edges[s..e]
    }

    #[inline]
    pub fn node(&self, name: &str) -> Option<NodeId> {
        self.name_to_node.get(name).copied()
    }

    #[inline]
    pub fn tag(&self, name: &str) -> Option<TagId> {
        self.tag_to_id.get(name).copied()
    }

    #[inline]
    pub fn edge_inputs(&self, eid: EdgeId) -> &[QtyTerm] {
        let e = &self.edges[eid.0 as usize];
        &self.inputs[e.input_start as usize..(e.input_start as usize + e.input_len as usize)]
    }

    #[inline]
    pub fn edge_outputs(&self, eid: EdgeId) -> &[QtyTerm] {
        let e = &self.edges[eid.0 as usize];
        &self.outputs[e.output_start as usize..(e.output_start as usize + e.output_len as usize)]
    }

    /// Law read backwards: O(1) bitboard union over physical effect classes (zero name pruning).
    pub fn nodes_with_any_effect(&self, mask: EffectMask) -> NodeBits {
        let mut out = NodeBits::new();
        for bit in 0..32 {
            if (mask.0 & (1u64 << bit)) != 0 {
                out.union_with(&self.effect_index[bit]);
            }
        }
        out
    }

    /// Core CSR hypergraph structural bytes (excluding debug display strings),
    /// matching the hot working set kept L2-resident on the solver thread.
    pub fn core_csr_bytes(&self) -> usize {
        let items_b = self.items.len() * size_of::<ItemMeta>();
        let tags_b = self.tag_members.len() * size_of::<NodeBits>()
            + self.node_tags.len() * size_of::<TagBits>();
        let fuels_b = self.fuel_burn_ticks.len() * size_of::<u32>();
        let edges_b = self.edges.len() * size_of::<Hyperedge>()
            + self.inputs.len() * size_of::<QtyTerm>()
            + self.outputs.len() * size_of::<QtyTerm>()
            + self.loot_pools.len() * size_of::<LootPoolSpec>()
            + self.loot_entries.len() * size_of::<LootEntrySpec>()
            + self.loot_pool_ranges.len() * size_of::<(u32, u16)>();
        let prod_b = self.node_prod_offsets.len() * size_of::<u32>()
            + self.node_prod_edges.len() * size_of::<EdgeId>();
        let mining_b = self.mining_rules.len() * size_of::<MiningRule>();
        let cat_b = self.edge_catalyst.len() * size_of::<u16>();
        let trade_b = self.trade_meta.len() * size_of::<TradeMeta>();
        items_b + tags_b + fuels_b + edges_b + prod_b + mining_b + cat_b + trade_b
            + size_of::<[NodeBits; 32]>() + size_of::<EdgeBits>()
    }
}

fn parse_station(s: &str) -> Station {
    match s {
        "Hand2x2" => Station::Hand2x2,
        "CraftingTable" => Station::CraftingTable,
        "Furnace" => Station::Furnace,
        "BlastFurnace" => Station::BlastFurnace,
        "Smoker" => Station::Smoker,
        "Campfire" => Station::Campfire,
        "Stonecutter" => Station::Stonecutter,
        "SmithingTable" => Station::SmithingTable,
        "BrewingStand" => Station::BrewingStand,
        _ => Station::None,
    }
}

fn parse_range_u16(s: &str, dmin: u16, dmax: u16) -> (u16, u16) {
    if let Some((a, b)) = s.split_once("..") {
        (a.parse().unwrap_or(dmin), b.parse().unwrap_or(dmax))
    } else if let Ok(v) = s.parse::<u16>() {
        (v, v)
    } else {
        (dmin, dmax)
    }
}
