//! Cached parallel Anvil `.mca` chunk loader for offline/unloaded Virtual corridors.
//!
//! The `.mca` file, its location table, the compression and the NBT tree are `world`'s reader.
//! What a corridor needs from it beyond a per-cell query is here: the region bytes cached across
//! calls, the decode spread over worker threads, and the palette as the law's canonical states.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};
use crate::world_mirror::Cell;

/// One saved section as the mirror stores it: the file's palette as canonical law states, and the
/// packing the file wrote. `indices[ly*256 + lz*16 + lx]` addresses the palette; `None` means the
/// palette names one state and every cell of the section is that state.
pub struct DiskSection {
    pub y: i32,
    pub palette: Vec<Cell>,
    pub indices: Option<Box<[u16; 4096]>>,
}

pub struct DiskWorld {
    region_dir: PathBuf,
    regions: HashMap<[i32; 2], Option<Arc<[u8]>>>,
}

impl DiskWorld {
    pub fn open(world_dir: impl AsRef<Path>) -> Self {
        let region_dir = world_dir
            .as_ref()
            .join("dimensions")
            .join("minecraft")
            .join("overworld")
            .join("region");
        Self {
            region_dir,
            regions: HashMap::new(),
        }
    }

    fn get_region(&mut self, region_coord: [i32; 2]) -> Option<Arc<[u8]>> {
        if let Some(hit) = self.regions.get(&region_coord) {
            return hit.clone();
        }
        let path = self
            .region_dir
            .join(format!("r.{}.{}.mca", region_coord[0], region_coord[1]));
        let loaded = world::region_bytes(&path).ok().map(Arc::<[u8]>::from);
        self.regions.insert(region_coord, loaded.clone());
        loaded
    }

    /// Reads any uncached `.mca` files once on the caller thread, then unpacks requested chunks in
    /// parallel across worker threads. A chunk the reader refuses is absent: a corridor is never
    /// planned through terrain no reader can vouch for.
    pub fn load_chunks_parallel(
        &mut self,
        coords: &[[i32; 2]],
    ) -> Vec<([i32; 2], Vec<DiskSection>)> {
        if coords.is_empty() || !self.region_dir.is_dir() {
            return Vec::new();
        }
        let mut unique_regions = HashSet::new();
        for &c in coords {
            unique_regions.insert([c[0].div_euclid(32), c[1].div_euclid(32)]);
        }
        for r in unique_regions {
            let _ = self.get_region(r);
        }

        let tasks: Vec<([i32; 2], Arc<[u8]>)> = coords
            .iter()
            .filter_map(|&c| {
                let rc = [c[0].div_euclid(32), c[1].div_euclid(32)];
                let bytes = self.regions.get(&rc).and_then(|o| o.as_ref()).cloned()?;
                Some((c, bytes))
            })
            .collect();
        if tasks.is_empty() {
            return Vec::new();
        }

        let threads = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .min(12)
            .min(tasks.len());
        if threads <= 1 || tasks.len() < 4 {
            return tasks
                .into_iter()
                .filter_map(|(coord, region)| {
                    decode_chunk(&region, coord).map(|secs| (coord, secs))
                })
                .collect();
        }

        let chunk_size = tasks.len().div_ceil(threads);
        let mut out = Vec::with_capacity(tasks.len());
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(threads);
            for slice in tasks.chunks(chunk_size) {
                handles.push(scope.spawn(move || {
                    let mut local = Vec::with_capacity(slice.len());
                    for (coord, region) in slice {
                        if let Some(secs) = decode_chunk(region, *coord) {
                            local.push((*coord, secs));
                        }
                    }
                    local
                }));
            }
            for h in handles {
                if let Ok(mut part) = h.join() {
                    out.append(&mut part);
                }
            }
        });
        out
    }
}

fn decode_chunk(region: &[u8], coord: [i32; 2]) -> Option<Vec<DiskSection>> {
    let chunk = world::raw_chunk(region, coord).ok()?;
    Some(
        chunk
            .sections
            .into_iter()
            .enumerate()
            .map(|(at, section)| DiskSection {
                y: world::MIN_SECTION as i32 + at as i32,
                palette: section.palette.iter().map(world::state_id).collect(),
                indices: section.indices,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, path::PathBuf};
    use world::WorldReader;

    /// The world the checked-in region fixtures live in; `PATHTRACING_TRACK_WORLD` names a real
    /// track world instead, as `world`'s own reader test does.
    fn fixture() -> PathBuf {
        std::env::var_os("PATHTRACING_TRACK_WORLD")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../world/tests/fixtures/world")
            })
    }

    /// The chunks a `.mca` file's own location table declares, read here so the list under test is
    /// the file's ground truth and not the reader's answer.
    fn chunk_slots(region: &[u8], file: [i32; 2]) -> Vec<[i32; 2]> {
        let mut out = Vec::new();
        for slot in 0..1024 {
            let Some(word) = region.get(slot * 4..slot * 4 + 4) else { break };
            let location = u32::from_be_bytes(word.try_into().unwrap());
            if location >> 8 < 2 || location & 255 == 0 {
                continue;
            }
            let (x, z) = ((slot % 32) as i32, (slot / 32) as i32);
            out.push([file[0] * 32 + x, file[1] * 32 + z]);
        }
        out
    }

    /// The 4096 canonical states of one section, in the disk order `indices[ly*256 + lz*16 + lx]`.
    fn cells(section: &DiskSection) -> Vec<Cell> {
        match &section.indices {
            None => vec![section.palette[0].clone(); 4096],
            Some(indices) => indices
                .iter()
                .map(|&at| section.palette[at as usize].clone())
                .collect(),
        }
    }

    fn fnv(bytes: impl Iterator<Item = u64>) -> u64 {
        let mut hash = 0xcbf29ce484222325u64;
        for byte in bytes {
            hash = (hash ^ byte).wrapping_mul(0x100000001b3);
        }
        hash
    }

    /// One line per section: the canonical `StateId` palette in first-seen order, then a digest of
    /// the packing. Two readers agree on a section iff their lines are identical.
    fn canonical_lines(coord: [i32; 2], sections: &[DiskSection]) -> Vec<String> {
        sections
            .iter()
            .map(|section| {
                let cells = cells(section);
                let mut palette: Vec<&Cell> = Vec::new();
                let mut indices = Vec::with_capacity(cells.len());
                for cell in &cells {
                    let at = palette.iter().position(|p| *p == cell).unwrap_or_else(|| {
                        palette.push(cell);
                        palette.len() - 1
                    });
                    indices.push(at as u16);
                }
                let palette = palette
                    .iter()
                    .map(|cell| match cell {
                        Ok(id) => id.0.to_string(),
                        Err(why) => format!("!{why}"),
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{} {} {} |{palette}| {:016x}\n",
                    coord[0],
                    coord[1],
                    section.y,
                    fnv(indices.into_iter().map(u64::from))
                )
            })
            .collect()
    }

    #[test]
    fn every_fixture_section_is_the_states_the_world_reader_answers() {
        let dir = fixture();
        let region_dir = dir.join("dimensions/minecraft/overworld/region");
        assert!(region_dir.is_dir(), "no region directory at {}", region_dir.display());
        let mut wanted = Vec::new();
        for entry in std::fs::read_dir(&region_dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let Some(stem) = name.strip_prefix("r.").and_then(|n| n.strip_suffix(".mca")) else {
                continue;
            };
            let mut parts = stem.split('.');
            let (Some(x), Some(z), None) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let file = [x.parse().unwrap(), z.parse().unwrap()];
            wanted.extend(chunk_slots(&std::fs::read(&path).unwrap(), file));
        }
        wanted.sort();
        wanted.dedup();
        assert!(wanted.len() >= 8, "the fixture holds {} chunks", wanted.len());

        let mut decoded = DiskWorld::open(&dir)
            .load_chunks_parallel(&wanted)
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        let chunks = decoded.len();
        let mut reader = WorldReader::with_cache_limit(&dir, usize::MAX).unwrap();

        let mut lines = Vec::new();
        for coord in &wanted {
            let Some(chunk) = decoded.remove(coord) else {
                // A skipped chunk must be one the world refuses too, or a corridor reads air where
                // the world holds terrain.
                assert!(
                    reader.block_state([coord[0] * 16, -64, coord[1] * 16]).is_err(),
                    "{coord:?}: the disk loader skips a chunk the world reader answers"
                );
                continue;
            };
            lines.extend(canonical_lines(*coord, &chunk));
            for section in &chunk {
                let disk = cells(section);
                let mut world = Vec::with_capacity(4096);
                for ly in 0..16 {
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let state = reader
                                .block_state([
                                    coord[0] * 16 + lx,
                                    section.y * 16 + ly,
                                    coord[1] * 16 + lz,
                                ])
                                .unwrap();
                            world.push(world::state_id(state));
                        }
                    }
                }
                assert_eq!(
                    disk, world,
                    "chunk {coord:?} section Y={}: the disk palette and the world reader disagree",
                    section.y
                );
            }
        }

        let mut dump = format!("chunks {chunks} sections {}\n", lines.len());
        for line in lines {
            dump.push_str(&line);
        }
        if let Some(path) = std::env::var_os("PATHTRACING_MIND_DUMP") {
            std::fs::write(path, &dump).unwrap();
        }
        eprintln!("{}", dump.lines().next().unwrap());
    }
}
