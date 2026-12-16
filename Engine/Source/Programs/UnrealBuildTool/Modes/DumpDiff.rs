use super::Outcome;
use render_core::dump_gpu;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[path = "DumpRadianceCache.rs"]
mod cache;
#[path = "DumpRadianceCacheRays.rs"]
mod cache_rays;
#[path = "DumpHistogram.rs"]
mod histogram;
#[path = "DumpHZB.rs"]
mod hzb;
#[path = "DumpRadianceCacheMark.rs"]
mod marks;
#[path = "DumpNanite.rs"]
mod nanite;
#[path = "DumpParameters.rs"]
mod parameters;
#[path = "DumpProbe.rs"]
mod probes;
#[path = "DumpRegions.rs"]
mod regions;

/// Match transient targets to the capture rectangle grid, including tile-resolution history.
fn card_capture_stride(name: &str) -> Option<usize> {
    match name {
        "Lumen.ResampledCardCaptureNumFramesAccumulated" => Some(8),
        "Lumen.ResampledCardCaptureDirectLighting"
        | "Lumen.ResampledCardCaptureIndirectLighting" => Some(1),
        _ if name.starts_with("Lumen.CardCapture")
            && !name.starts_with("Lumen.CardCapture.")
            && name.ends_with("Atlas") =>
        {
            Some(1)
        }
        _ => None,
    }
}

/// Preserve page UVs independently from the transient physical allocator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct FCardPageProjection {
    uv: [u32; 4],
    size: [usize; 2],
}

#[derive(Clone, Copy)]
struct FCardPhysicalPage {
    projection: FCardPageProjection,
    origin: [usize; 2],
    index: usize,
}

impl FCardPhysicalPage {
    /// Decode a mapped page and reject stale tails outside the virtual mip.
    fn decode(row: &[u32; 16], index: usize, atlas: [usize; 2]) -> Option<Self> {
        let size = [row[2], row[3]].map(f32::from_bits);
        if !size.iter().all(|&v| {
            (8.0..=128.0).contains(&v) && v.fract() == 0. && (v as usize).is_power_of_two()
        }) {
            return None;
        }
        let size = size.map(|v| v as usize);
        let mut origin = [0; 2];
        for axis in 0..2 {
            let start = f32::from_bits(row[8 + axis]);
            let end = f32::from_bits(row[10 + axis]);
            if !(0.0..1.).contains(&start) || !(start..=1.).contains(&end) {
                return None;
            }
            origin[axis] = (start * atlas[axis] as f32).round() as usize;
            let limit = (end * atlas[axis] as f32).round() as usize;
            if origin[axis] + size[axis] != limit || !origin[axis].is_multiple_of(8) {
                return None;
            }
        }
        let uv = [row[4], row[5], row[6], row[7]];
        let [u, v, s, t] = uv.map(f32::from_bits);
        if !uv.map(f32::from_bits).iter().all(|f| f.is_finite()) || u >= s || v >= t {
            return None;
        }
        Some(Self {
            index,
            origin,
            projection: FCardPageProjection { uv, size },
        })
    }

    /// Count complete shadow mask tiles represented by a page.
    fn tiles(&self) -> usize {
        let [w, h] = self.projection.size;
        w * h / 64
    }
}

#[derive(Clone)]
struct FCardProjection {
    direction: u32,
    axes: u32,
    center: [f32; 3],
    extent: [f32; 3],
    pages: Vec<FCardPhysicalPage>,
}

impl FCardProjection {
    /// Read the local projection and retain the locked and high-resolution mip ranges only.
    fn decode(row: &[u32; 28], pages: &[FCardPhysicalPage]) -> Option<Self> {
        let center = [row[20], row[21], row[22]].map(f32::from_bits);
        let extent = [row[24], row[25], row[26]].map(f32::from_bits);
        let direction = (row[3] >> 16) & 15;
        if direction >= 6
            || !center.iter().all(|v| v.is_finite())
            || !extent.iter().all(|v| v.is_finite() && *v >= 0.)
        {
            return None;
        }
        let visible = row[3] & (1 << 24) != 0;
        let pages = pages
            .iter()
            .filter(|page| {
                visible
                    && [16, 18].into_iter().any(|field| {
                        let width = row[field] & 65535;
                        let height = row[field] >> 16;
                        let start = row[field + 1] as usize;
                        let count = (width * height) as usize;
                        page.index >= start && page.index - start < count
                    })
            })
            .copied()
            .collect();
        Some(Self {
            direction,
            axes: row[23],
            center,
            extent,
            pages,
        })
    }

    /// Return the largest local-space geometry difference for this pair of projections.
    fn geometry_error(&self, other: &Self) -> [f32; 2] {
        let maximum = |a: [f32; 3], b: [f32; 3]| {
            a.into_iter()
                .zip(b)
                .map(|(x, y)| (x - y).abs())
                .fold(0., f32::max)
        };
        [
            maximum(self.center, other.center),
            maximum(self.extent, other.extent),
        ]
    }
}

struct FMeshCardProjection {
    buffer_index: usize,
    origin: [f64; 3],
    rotation: [f32; 9],
    faces: Vec<FCardProjection>,
}

impl FMeshCardProjection {
    /// Resolve a mesh from its split world translation, rotation and allocated card span.
    fn decode(
        buffer_index: usize,
        row: &[u32; 24],
        cards: &[[u32; 28]],
        pages: &std::collections::BTreeMap<usize, Vec<FCardPhysicalPage>>,
    ) -> Option<Self> {
        let count = (row[17] & 65535) as usize;
        let first = row[16] as usize;
        if !(1..=32).contains(&count) {
            return None;
        }
        let records = cards.get(first..first.checked_add(count)?)?;
        let origin = std::array::from_fn(|i| {
            f64::from(f32::from_bits(row[i])) + f64::from(f32::from_bits(row[7 + 4 * i]))
        });
        let rotation = std::array::from_fn(|i| f32::from_bits(row[4 + i / 3 * 4 + i % 3]));
        if !origin.iter().all(|v| v.is_finite())
            || !rotation.as_chunks::<3>().0.iter().all(|axis| {
                let length = axis.iter().map(|x| x * x).sum::<f32>();
                (length - 1.).abs() <= 32. * f32::EPSILON
            })
        {
            return None;
        }
        let mut faces = Vec::with_capacity(count);
        for (offset, record) in records.iter().enumerate() {
            let mapped = pages.get(&(first + offset)).map_or(&[][..], Vec::as_slice);
            faces.push(FCardProjection::decode(record, mapped)?);
        }
        Some(Self {
            buffer_index,
            origin,
            rotation,
            faces,
        })
    }

    /// Allow only representation roundoff when identifying equivalent instance transforms.
    fn same_transform(&self, other: &Self) -> bool {
        self.origin.into_iter().zip(other.origin).all(|(a, b)| {
            (a - b).abs() <= 8. * f64::from(f32::EPSILON) * a.abs().max(b.abs()).max(1.)
        }) && self
            .rotation
            .into_iter()
            .zip(other.rotation)
            .all(|(a, b)| (a - b).abs() <= 8. * f32::EPSILON)
    }

    /// Distinguish co-located instances using the actual ordered card basis.
    fn same_basis(&self, other: &Self) -> bool {
        self.faces.len() == other.faces.len()
            && self
                .faces
                .iter()
                .zip(&other.faces)
                .all(|(a, b)| (a.direction, a.axes) == (b.direction, b.axes))
    }
}

#[derive(Default)]
struct FSurfaceCacheLayout {
    meshes: Vec<FMeshCardProjection>,
    cards: usize,
    residents: usize,
    pages: usize,
    tiles: usize,
}

impl FSurfaceCacheLayout {
    /// Read whole structured records and disregard the unused power-of-two buffer tail.
    fn stream<const N: usize>(frame: &Frame, name: &str) -> Outcome<Vec<[u32; N]>> {
        let bytes = frame
            .radiosity_buffer(name)
            .map_err(|e| format!("Load surface layout {name}: {e}"))?;
        if !bytes.len().is_multiple_of(16) {
            return Err(format!("Unaligned surface stream {name}"));
        }
        Ok(bytes
            .chunks_exact(N * 4)
            .map(|record| {
                let words = record.as_chunks::<4>().0;
                std::array::from_fn(|i| u32::from_le_bytes(words[i]))
            })
            .collect())
    }

    /// Interpret page addresses using each capture's own physical atlas dimensions.
    fn read(frame: &Frame) -> Outcome<Option<Self>> {
        if ["Lumen.MeshCards", "Lumen.Cards", "Lumen.PageBuffer"]
            .iter()
            .any(|name| frame.locate(name).is_none())
        {
            return Ok(None);
        }
        let Some(name) = [
            "Lumen.SceneFinalLighting",
            "Lumen.SceneDirectLighting",
            "Lumen.SurfaceCache.Depth",
            "Lumen.SceneDepth",
        ]
        .into_iter()
        .find(|name| frame.resources.iter().any(|d| d["Name"] == *name)) else {
            return Ok(None);
        };
        let atlas = frame
            .radiosity_extent(name)
            .map_err(|e| format!("Resolve physical atlas: {e}"))?;
        let mesh_data = Self::stream::<24>(frame, "Lumen.MeshCards")
            .map_err(|e| format!("Read mesh projections: {e}"))?;
        let cards = Self::stream::<28>(frame, "Lumen.Cards")
            .map_err(|e| format!("Read card projections: {e}"))?;
        let raw = Self::stream::<16>(frame, "Lumen.PageBuffer")
            .map_err(|e| format!("Read mapped pages: {e}"))?;
        let mut pages = std::collections::BTreeMap::<usize, Vec<FCardPhysicalPage>>::new();
        for (index, row) in raw.iter().enumerate() {
            let card = row[0] as usize;
            if card < cards.len()
                && let Some(page) = FCardPhysicalPage::decode(row, index, atlas)
            {
                pages.entry(card).or_default().push(page);
            }
        }
        let mut result = Self::default();
        for (index, row) in mesh_data.iter().enumerate() {
            let Some(mesh) = FMeshCardProjection::decode(index, row, &cards, &pages) else {
                continue;
            };
            result.cards += mesh.faces.len();
            for face in &mesh.faces {
                result.residents += usize::from(!face.pages.is_empty());
                result.pages += face.pages.len();
                result.tiles += face
                    .pages
                    .iter()
                    .map(FCardPhysicalPage::tiles)
                    .sum::<usize>();
            }
            result.meshes.push(mesh);
        }
        result
            .meshes
            .sort_by(|a, b| a.origin[0].total_cmp(&b.origin[0]));
        Ok(Some(result))
    }

    /// Search only the narrow X interval containing possible shared mesh transforms.
    fn candidate(&self, mesh: &FMeshCardProjection) -> Option<usize> {
        let x = mesh.origin[0];
        let delta = 16. * f64::from(f32::EPSILON) * x.abs().max(1.);
        let first = self.meshes.partition_point(|v| v.origin[0] < x - delta);
        let mut found = None;
        let mut same_basis = None;
        let mut multiple = false;
        for (index, other) in self.meshes.iter().enumerate().skip(first) {
            if other.origin[0] > x + delta {
                break;
            }
            if !mesh.same_transform(other) {
                continue;
            }
            multiple |= found.is_some();
            found = Some(index);
            if mesh.same_basis(other) && same_basis.replace(index).is_some() {
                return None;
            }
        }
        if multiple { same_basis } else { found }
    }

    /// Report resident coverage separately from the intersection used for numeric error.
    fn report(&self, label: &str) {
        eprintln!(
            "{label} surface meshes={} cards={} resident={} pages={} tiles={}",
            self.meshes.len(),
            self.cards,
            self.residents,
            self.pages,
            self.tiles
        );
    }
}

#[derive(Default)]
struct FCardVisibility {
    tiles: std::collections::BTreeMap<[u32; 2], [u8; 64]>,
    full_rays: usize,
    quad_rays: usize,
    visible: usize,
}

impl FCardVisibility {
    /// Read one logical stream without relying on the allocation size of the reference frame.
    fn stream(frame: &Frame, label: &str, suffix: &str) -> Outcome<Vec<u8>> {
        let name = format!("Lumen.DirectLighting.{label}{suffix}");
        let (_, file, _) = frame
            .locate(&name)
            .ok_or_else(|| format!("Missing card lighting stream {name}"))?;
        fs::read(frame.folder.join("Resources").join(file)).map_err(|e| format!("Read {name}: {e}"))
    }

    /// Decode the allocator before visiting a reused queue.
    fn count(frame: &Frame, label: &str, suffix: &str) -> Outcome<usize> {
        let bytes =
            Self::stream(frame, label, suffix).map_err(|e| format!("Read allocator: {e}"))?;
        let word = bytes
            .first_chunk::<4>()
            .ok_or_else(|| format!("Empty {label}"))?;
        Ok(u32::from_le_bytes(*word) as usize)
    }

    /// Resolve the trace count into single-receiver and shared-quad coverage.
    fn rays(&mut self, frame: &Frame, suffix: &str, tiles: usize) -> Outcome<()> {
        let n = Self::count(frame, "ShadowTraceAllocator", suffix)
            .map_err(|e| format!("Read trace count: {e}"))?;
        if n == 0 {
            return Ok(());
        }
        let raw = Self::stream(frame, "ShadowTraces", suffix)
            .map_err(|e| format!("Read trace stream: {e}"))?;
        let traces = raw
            .as_chunks::<4>()
            .0
            .get(..n)
            .ok_or_else(|| format!("Truncated queue of {n} shadow rays"))?;
        for bytes in traces {
            let trace = u32::from_le_bytes(*bytes);
            if (trace & 0xffffff) as usize >= tiles {
                return Err(format!(
                    "Shadow trace {trace:#x} outside {tiles} light tiles"
                ));
            }
            match trace >> 30 {
                0 => self.full_rays += 1,
                1 => self.quad_rays += 1,
                level => return Err(format!("Unsupported shadow downsample level {level}")),
            }
        }
        Ok(())
    }

    /// Index by packed light, view, page and tile coordinates independently of atomic append order.
    fn batch(&mut self, frame: &Frame, suffix: &str) -> Outcome<()> {
        let n = Self::count(frame, "LightTileAllocator", suffix)
            .map_err(|e| format!("Read card light count: {e}"))?;
        if n == 0 {
            return Ok(());
        }
        let raw = Self::stream(frame, "CompactedLightTiles", suffix)
            .map_err(|e| format!("Read compacted tiles: {e}"))?;
        let data = Self::stream(frame, "ShadowMaskTiles", suffix)
            .map_err(|e| format!("Read packed visibility: {e}"))?;
        let tiles = raw
            .as_chunks::<8>()
            .0
            .get(..n)
            .ok_or("Truncated compacted light tiles")?;
        let masks = data
            .as_chunks::<64>()
            .0
            .get(..n)
            .ok_or("Truncated shadow factors")?;
        for (tile, mask) in tiles.iter().zip(masks) {
            let key = tile.as_chunks::<4>().0;
            let id = [u32::from_le_bytes(key[0]), u32::from_le_bytes(key[1])];
            if self.tiles.insert(id, *mask).is_some() {
                return Err(format!("Duplicate compacted light tile {id:?}"));
            }
            self.visible += mask.iter().filter(|&&v| v > 129).count();
        }
        self.rays(frame, suffix, n)
            .map_err(|e| format!("Inspect adaptive traces: {e}"))
    }

    /// Combine independent bounded batches using their original page addresses.
    fn read(frame: &Frame) -> Outcome<Option<Self>> {
        let mut result = Self::default();
        let mut found = false;
        for entry in &frame.resources {
            let Some(suffix) = entry["Name"]
                .as_str()
                .and_then(|name| name.strip_prefix("Lumen.DirectLighting.LightTileAllocator"))
            else {
                continue;
            };
            if !suffix.is_empty() && !suffix.starts_with(".Batch") {
                continue;
            }
            if frame
                .locate(&format!(
                    "Lumen.DirectLighting.ShadowTraceAllocator{suffix}"
                ))
                .is_none()
            {
                return Ok(None);
            }
            found = true;
            result
                .batch(frame, suffix)
                .map_err(|e| format!("Inspect direct light batch {suffix}: {e}"))?;
        }
        Ok(found.then_some(result))
    }

    /// Compare visibility on common tile addresses and report unmatched work separately.
    fn compare(left: &Frame, right: &Frame, layout: &FSurfaceCorrespondence) -> Outcome<bool> {
        let Some(b) = Self::read(right).map_err(|e| format!("Candidate card shadows: {e}"))? else {
            return Ok(false);
        };
        let Some(a) = Self::read(left).map_err(|e| format!("Reference card shadows: {e}"))? else {
            return Ok(false);
        };
        let mut matched = 0usize;
        let mut error = 0u64;
        let mut squared = 0u64;
        let mut covered = 0usize;
        let mut incomplete = 0usize;
        for (key, x) in &a.tiles {
            let Some(y) = layout
                .shadow_key(*key)
                .and_then(|mapped| b.tiles.get(&mapped))
            else {
                continue;
            };
            matched += 1;
            for (&u, &v) in x.iter().zip(y) {
                if u & v & 128 == 0 {
                    incomplete += 1;
                    continue;
                }
                let delta = u64::from((u & 127).abs_diff(v & 127));
                error += delta;
                squared += delta * delta;
                covered += 1;
            }
        }
        for (label, frame) in [("reference", &a), ("candidate", &b)] {
            eprintln!(
                "{label} card shadows tiles={} full={} quad={} receivers={} visible={}",
                frame.tiles.len(),
                frame.full_rays,
                frame.quad_rays,
                frame.full_rays + 4 * frame.quad_rays,
                frame.visible
            );
        }
        eprintln!(
            "Card shadow addresses matched={matched} reference_only={} candidate_only={} incomplete={incomplete}",
            a.tiles.len() - matched,
            b.tiles.len() - matched
        );
        if covered > 0 {
            let mae = error as f64 / covered as f64 / 127.;
            let rmse = (squared as f64 / covered as f64).sqrt() / 127.;
            eprintln!(
                "Card shadow visibility receivers={covered} linear_MAE={mae:.7} linear_RMSE={rmse:.7}"
            );
        }
        Ok(covered > 0)
    }
}

#[derive(Default)]
struct FSurfaceCorrespondence {
    pairs: Vec<[FCardPhysicalPage; 2]>,
    owners: std::collections::BTreeMap<usize, FCardOwner>,
    page_indices: std::collections::BTreeMap<usize, usize>,
    common_meshes: usize,
    common_faces: usize,
    common_tiles: usize,
    geometry_peak: [f32; 2],
    one_sided: [usize; 2],
    different_mips: usize,
}

impl FSurfaceCorrespondence {
    /// Resolve matching card projections without comparing arbitrary physical page numbers.
    fn build(left: &Frame, right: &Frame) -> Outcome<Option<Self>> {
        let Some(a) = FSurfaceCacheLayout::read(left)
            .map_err(|e| format!("Reference surface layout: {e}"))?
        else {
            return Ok(None);
        };
        let Some(b) = FSurfaceCacheLayout::read(right)
            .map_err(|e| format!("Candidate surface layout: {e}"))?
        else {
            return Ok(None);
        };
        a.report("reference");
        b.report("candidate");
        let mut result = Self::default();
        let mut reverse = std::collections::BTreeSet::new();
        for (index, mesh) in a.meshes.iter().enumerate() {
            let Some(candidate) = b.candidate(mesh) else {
                continue;
            };
            let other = &b.meshes[candidate];
            if a.candidate(other) != Some(index) {
                continue;
            }
            result.common_meshes += 1;
            for direction in 0..6 {
                let left_faces = mesh.faces.iter().filter(|f| f.direction == direction);
                let right_faces = other.faces.iter().filter(|f| f.direction == direction);
                if left_faces.clone().count() != right_faces.clone().count() {
                    continue;
                }
                for (x, y) in left_faces.zip(right_faces) {
                    if x.axes == y.axes {
                        let start = result.pairs.len();
                        result.add_face(x, y);
                        let owner = FCardOwner {
                            reference: mesh.buffer_index,
                            candidate: other.buffer_index,
                            direction,
                            origin: mesh.origin,
                        };
                        for [page, _] in &result.pairs[start..] {
                            result.owners.insert(page.index, owner);
                        }
                    }
                }
            }
        }
        for [reference, candidate] in &result.pairs {
            if result
                .page_indices
                .insert(reference.index, candidate.index)
                .is_some()
                || !reverse.insert(candidate.index)
            {
                return Err(format!(
                    "Ambiguous surface page {} -> {}",
                    reference.index, candidate.index
                ));
            }
        }
        eprintln!(
            "Surface correspondence meshes={} faces={} pages={} tiles={} reference_only_tiles={} candidate_only_tiles={} unmatched_residency={:?} changed_mips={} peak_center_extent={:?}",
            result.common_meshes,
            result.common_faces,
            result.pairs.len(),
            result.common_tiles,
            a.tiles - result.common_tiles,
            b.tiles - result.common_tiles,
            result.one_sided,
            result.different_mips,
            result.geometry_peak
        );
        Ok(Some(result))
    }

    /// Pair identical virtual rectangles only, without resizing or translating texels.
    fn add_face(&mut self, left: &FCardProjection, right: &FCardProjection) {
        self.common_faces += 1;
        for (peak, delta) in self
            .geometry_peak
            .iter_mut()
            .zip(left.geometry_error(right))
        {
            *peak = peak.max(delta);
        }
        match (left.pages.is_empty(), right.pages.is_empty()) {
            (true, true) => return,
            (true, false) => {
                self.one_sided[1] += 1;
                return;
            }
            (false, true) => {
                self.one_sided[0] += 1;
                return;
            }
            (false, false) => {}
        }
        let mut projections = std::collections::BTreeMap::new();
        for page in &right.pages {
            projections
                .entry(page.projection)
                .and_modify(|v| *v = None)
                .or_insert(Some(*page));
        }
        let start = self.pairs.len();
        for page in &left.pages {
            if let Some(Some(other)) = projections.remove(&page.projection) {
                self.pairs.push([*page, other]);
                self.common_tiles += page.tiles();
            }
        }
        let matched = self.pairs.len() - start;
        if matched != left.pages.len() || matched != right.pages.len() {
            self.different_mips += 1;
        }
    }

    /// Preserve light, view and tile-local coordinates while translating the virtual page.
    fn shadow_key(&self, [light, packed]: [u32; 2]) -> Option<[u32; 2]> {
        let page = (packed & 0x00ff_ffff) as usize;
        let candidate = *self.page_indices.get(&page)?;
        if candidate > 0x00ff_ffff {
            return None;
        }
        Some([light, (packed & 0xff00_0000) | candidate as u32])
    }

    /// Identify persistent atlas layers whose physical allocation is private to each capture.
    fn is_layer(name: &str) -> bool {
        matches!(
            name,
            "Lumen.SceneDepth"
                | "Lumen.SceneAlbedo"
                | "Lumen.SceneNormal"
                | "Lumen.SceneEmissive"
                | "Lumen.SceneDirectLighting"
                | "Lumen.SceneIndirectLighting"
                | "Lumen.SceneFinalLighting"
                | "Lumen.Radiosity.NumFramesAccumulatedAtlas"
                | "Lumen.Radiosity.TraceRadianceAtlas"
                | "Lumen.Radiosity.TraceHitDistanceAtlas"
                | "Lumen.Radiosity.FilteredTraceRadianceAtlas"
                | "Lumen.Radiosity.ProbeSHRedAtlas"
                | "Lumen.Radiosity.ProbeSHGreenAtlas"
                | "Lumen.Radiosity.ProbeSHBlueAtlas"
        )
    }

    /// Associate temporary render rectangles with their persistent physical destinations.
    fn capture_origins(
        frame: &Frame,
    ) -> Outcome<std::collections::BTreeMap<[usize; 4], [usize; 2]>> {
        let mut map = std::collections::BTreeMap::new();
        let Some((desc, _, _)) = frame.locate("Lumen.CardCaptureRects") else {
            return Ok(map);
        };
        if frame.locate("Lumen.SurfaceCacheRects").is_none() {
            return Ok(map);
        }
        let local = FSurfaceCacheLayout::stream::<4>(frame, "Lumen.CardCaptureRects")
            .map_err(|e| format!("Read temporary rectangles: {e}"))?;
        let physical = FSurfaceCacheLayout::stream::<4>(frame, "Lumen.SurfaceCacheRects")
            .map_err(|e| format!("Read destination rectangles: {e}"))?;
        let count = frame
            .capture_count(desc, local.len())
            .map_err(|e| format!("Resolve material captures: {e}"))?;
        if count > physical.len() || count > local.len() {
            return Err(format!(
                "Incomplete capture rectangle pairs for {count} pages"
            ));
        }
        for (dst, src) in physical.iter().zip(&local).take(count) {
            let [x, y, r, b] = src.map(|v| v as usize);
            let [u, v, s, t] = dst.map(|v| v as usize);
            if x >= r || y >= b || u >= s || v >= t || r - x != s - u || b - y != t - v {
                return Err(format!("Mismatched surface copy {src:?} -> {dst:?}"));
            }
            if map.insert([u, v, s - u, t - v], [x, y]).is_some() {
                return Err(format!("Repeated surface destination {dst:?}"));
            }
        }
        Ok(map)
    }

    /// Project the common resident pages back into the transient pass that produced them.
    fn capture_layout(&self, left: &Frame, right: &Frame) -> Outcome<Self> {
        let a = Self::capture_origins(left)
            .map_err(|e| format!("Reference capture projection: {e}"))?;
        let b = Self::capture_origins(right)
            .map_err(|e| format!("Candidate capture projection: {e}"))?;
        let mut result = Self::default();
        for &[mut x, mut y] in &self.pairs {
            let key = |page: &FCardPhysicalPage| {
                let [u, v] = page.origin;
                let [w, h] = page.projection.size;
                [u, v, w, h]
            };
            if let (Some(&source), Some(&dest)) = (a.get(&key(&x)), b.get(&key(&y))) {
                x.origin = source;
                y.origin = dest;
                result.pairs.push([x, y]);
                if let Some(&owner) = self.owners.get(&x.index) {
                    result.owners.insert(x.index, owner);
                }
            }
        }
        eprintln!(
            "Transient surface pages common={} reference={} candidate={}",
            result.pairs.len(),
            a.len(),
            b.len()
        );
        Ok(result)
    }

    /// Gather directly corresponding samples in stable page and row order.
    fn compare_layer(
        &self,
        name: &str,
        reference: &Surface,
        candidate: &Surface,
        comparison: &mut FCardComparison<'_>,
    ) -> Outcome<bool> {
        if self.pairs.is_empty() {
            return Ok(false);
        }
        let output = comparison.output;
        let mut result = FCardLayerError::new(name, reference, output.is_some());
        let grid = FCardSampleGrid::new(comparison.reference, name, reference)
            .map_err(|e| format!("Reference {name} mapping: {e}"))?;
        let other = FCardSampleGrid::new(comparison.candidate, name, candidate)
            .map_err(|e| format!("Candidate {name} mapping: {e}"))?;
        if grid != other {
            eprintln!("{name} incompatible sampling grids, skipping");
            return Ok(false);
        }
        let history = comparison
            .history
            .as_ref()
            .filter(|_| card_capture_stride(name).is_none());
        for &[mut a, mut b] in &self.pairs {
            for page in [&mut a, &mut b] {
                page.origin = grid.rect(page.origin);
            }
            let [width, height] = grid.rect(a.projection.size);
            let mut page_error = FCardPageError {
                extent: [width, height],
                ..Default::default()
            };
            for (page, surface) in [(&a, reference), (&b, candidate)] {
                if page.origin[0] + width > surface.width
                    || page.origin[1] + height > surface.height
                {
                    return Err(format!("Card page {} outside {name} extent", page.index));
                }
            }
            for y in 0..height {
                let source = (a.origin[1] + y) * reference.width + a.origin[0];
                let dest = (b.origin[1] + y) * candidate.width + b.origin[0];
                for x in 0..width {
                    let active = |surface: &Surface, index: usize| {
                        surface.valid_trace.as_ref().is_none_or(|mask| mask[index])
                    };
                    let l = active(reference, source + x);
                    let r = active(candidate, dest + x);
                    result.coverage[usize::from(l) * 2 + usize::from(r)] += 1;
                    if !(l && r) {
                        continue;
                    }
                    let left = Self::sample(reference, source + x)
                        .map_err(|e| format!("Read reference page {}: {e}", a.index))?;
                    let right = Self::sample(candidate, dest + x)
                        .map_err(|e| format!("Read candidate page {}: {e}", b.index))?;
                    let ages = history.map(|atlas| {
                        atlas.ages(
                            grid,
                            [a.origin[0] + x, a.origin[1] + y],
                            [b.origin[0] + x, b.origin[1] + y],
                        )
                    });
                    result.add(source + x, left, right, ages);
                    page_error.add([left, right], result.channels, [x, y]);
                }
            }
            if page_error.stats.samples > 0 {
                result
                    .pages
                    .push((page_error, [a, b], self.owners.get(&a.index).copied()));
            }
        }
        if name == "Lumen.Radiosity.TraceRadianceAtlas" {
            result
                .bind_hit_distances(
                    [comparison.reference, comparison.candidate],
                    [reference, candidate],
                )
                .map_err(|e| format!("Correlate traced card distances: {e}"))?;
        }
        comparison.layers.push(result.summary(name));
        result
            .report(name, reference, output)
            .map_err(|e| format!("Report aligned card samples: {e}"))
    }

    /// Decode the storage format at a validated physical texel.
    fn sample(surface: &Surface, index: usize) -> Outcome<[f32; 4]> {
        let offset = index * surface.stride;
        dump_gpu::pixel(&surface.format, &surface.bytes[offset..])
            .ok_or_else(|| format!("Invalid {} sample at {index}", surface.format))
    }
}

/// A card projection can cover texels, probe coefficients, rays or eight-texel tiles.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FCardSampleGrid {
    step: usize,
    lanes: usize,
}

impl FCardSampleGrid {
    /// Resolve the physical-to-sample transform separately for each dump.
    fn new(frame: &Frame, name: &str, surface: &Surface) -> Outcome<Self> {
        if let Some(step) = card_capture_stride(name) {
            return Ok(Self { step, lanes: 1 });
        }
        let physical = frame
            .radiosity_extent("Lumen.SceneFinalLighting")
            .map_err(|e| format!("Read physical extent for {name}: {e}"))?;
        let extent = [surface.width, surface.height];
        let grid = match name {
            "Lumen.Radiosity.NumFramesAccumulatedAtlas" => Self { step: 8, lanes: 1 },
            "Lumen.Radiosity.ProbeSHRedAtlas"
            | "Lumen.Radiosity.ProbeSHGreenAtlas"
            | "Lumen.Radiosity.ProbeSHBlueAtlas" => {
                let step = physical[0] / extent[0].max(1);
                if !matches!(step, 1 | 2 | 4 | 8) {
                    return Err(format!("Invalid probe spacing for {name}: {step}"));
                }
                Self { step, lanes: 1 }
            }
            "Lumen.Radiosity.TraceHitDistanceAtlas"
            | "Lumen.Radiosity.TraceRadianceAtlas"
            | "Lumen.Radiosity.FilteredTraceRadianceAtlas" => {
                let probes = frame
                    .radiosity_extent("Lumen.Radiosity.ProbeSHRedAtlas")
                    .map_err(|e| format!("Read probe grid for {name}: {e}"))?;
                let step = physical[0] / probes[0];
                let lanes = extent[0] / probes[0];
                if !matches!(step, 1 | 2 | 4 | 8)
                    || !(1..=16).contains(&lanes)
                    || probes.map(|v| v * step) != physical
                {
                    return Err(format!(
                        "Invalid probe grid {probes:?} for card extent {physical:?}"
                    ));
                }
                Self { step, lanes }
            }
            _ => Self { step: 1, lanes: 1 },
        };
        if physical.map(|v| v / grid.step * grid.lanes) != extent {
            return Err(format!(
                "Card layer {name} has extent {extent:?} incompatible with {physical:?}"
            ));
        }
        Ok(grid)
    }

    /// Express page rectangles in this layer's coordinates without rescaling samples.
    fn rect(self, rect: [usize; 2]) -> [usize; 2] {
        rect.map(|v| v / self.step * self.lanes)
    }

    /// Recover the tile containing this probe, ray or physical lighting texel.
    fn tile(self, xy: [usize; 2]) -> [usize; 2] {
        xy.map(|v| v / self.lanes * self.step / 8)
    }
}

/// Persistent age textures are stored at one byte per card tile.
struct FCardHistory {
    reference: Surface,
    candidate: Surface,
}

impl FCardHistory {
    /// Load the two independent history surfaces once per comparison.
    fn open(left: &Frame, right: &Frame) -> Outcome<Option<Self>> {
        let name = "Lumen.Radiosity.NumFramesAccumulatedAtlas";
        let Some(reference) = left
            .surface(name)
            .map_err(|e| format!("Read reference card age: {e}"))?
        else {
            return Ok(None);
        };
        let Some(candidate) = right
            .surface(name)
            .map_err(|e| format!("Read candidate card age: {e}"))?
        else {
            return Ok(None);
        };
        for (frame, surface) in [(left, &reference), (right, &candidate)] {
            FCardSampleGrid::new(frame, name, surface)
                .map_err(|e| format!("Validate age atlas: {e}"))?;
            if surface.stride != 1 || surface.bytes.len() != surface.width * surface.height {
                return Err(format!(
                    "Expected byte-addressed card ages, found {}",
                    surface.format
                ));
            }
        }
        Ok(Some(Self {
            reference,
            candidate,
        }))
    }

    /// Fetch the age codes for corresponding card tiles in two unrelated allocations.
    fn ages(&self, grid: FCardSampleGrid, source: [usize; 2], dest: [usize; 2]) -> [u8; 2] {
        let [x, y] = grid.tile(source);
        let [u, v] = grid.tile(dest);
        [
            self.reference.bytes[y * self.reference.width + x],
            self.candidate.bytes[v * self.candidate.width + u],
        ]
    }
}

#[derive(Default)]
struct FCardHistoryError {
    samples: u64,
    sum: [[f64; 4]; 2],
    absolute: [f64; 4],
    squared: [f64; 4],
}

impl FCardHistoryError {
    /// Accumulate only the common valid channels for a pair of history lengths.
    fn add(&mut self, a: [f32; 4], b: [f32; 4], channels: usize) {
        self.samples += 1;
        for channel in 0..channels {
            let reference = f64::from(a[channel]);
            let candidate = f64::from(b[channel]);
            let delta = candidate - reference;
            self.sum[0][channel] += reference;
            self.sum[1][channel] += candidate;
            self.absolute[channel] += delta.abs();
            self.squared[channel] += delta * delta;
        }
    }

    /// Publish means, signed bias and absolute contributions on identical footprints.
    fn summary(&self, ages: [u8; 2], channels: usize, total: f64) -> Value {
        let mut row = self.metrics(channels, total);
        row["ReferenceAge"] = ages[0].into();
        row["CandidateAge"] = ages[1].into();
        row
    }

    /// Quantify the signed channel energy without dividing by a zero reference.
    fn metrics(&self, channels: usize, total: f64) -> Value {
        let n = self.samples as f64;
        let [a, b] = self.sum.map(|s| s.map(|v| v / n));
        let absolute = self.absolute.iter().sum::<f64>();
        let comparisons = n * channels as f64;
        let ratio: [Option<f64>; 4] = std::array::from_fn(|i| (a[i] != 0.).then(|| b[i] / a[i]));
        serde_json::json!({
            "Samples":self.samples,
            "Reference":&a[..channels],"Candidate":&b[..channels],
            "CandidateOverReference":&ratio[..channels],
            "Bias":(0..channels).map(|i|b[i]-a[i]).collect::<Vec<_>>(),
            "MAE":absolute/comparisons,"RMSE":(self.squared.iter().sum::<f64>()/comparisons).sqrt(),
            "AbsoluteErrorShare":absolute/total.max(f64::MIN_POSITIVE)
        })
    }
}

struct FCardComparison<'a> {
    reference: &'a Frame,
    candidate: &'a Frame,
    history: Option<FCardHistory>,
    output: Option<&'a Path>,
    layers: Vec<Value>,
}

#[derive(Clone, Copy)]
struct FCardOwner {
    reference: usize,
    candidate: usize,
    direction: u32,
    origin: [f64; 3],
}

#[derive(Default)]
struct FCardPageError {
    stats: FCardHistoryError,
    black: [u64; 4],
    peak: Option<([usize; 2], f64)>,
    extent: [usize; 2],
    distances: [Option<Value>; 2],
}

impl FCardPageError {
    /// Separate zero-radiance disagreements from differences between lit samples.
    fn add(&mut self, values: [[f32; 4]; 2], channels: usize, xy: [usize; 2]) {
        if values
            .iter()
            .any(|v| v[..channels].iter().any(|x| !x.is_finite()))
        {
            return;
        }
        let [a, b] = values;
        self.stats.add(a, b, channels);
        let [l, r] = values.map(|v| usize::from(v[..channels].iter().all(|&x| x == 0.)));
        self.black[2 * l + r] += 1;
        let error = a
            .iter()
            .zip(b)
            .take(channels)
            .map(|(&x, y)| (f64::from(x) - f64::from(y)).abs())
            .sum::<f64>();
        if self.peak.is_none_or(|(_, v)| v < error) {
            self.peak = Some((xy, error));
        }
    }

    /// Report the trace distribution without imposing an arbitrary near-hit cutoff.
    fn distribution(samples: &mut [f32]) -> Value {
        if samples.is_empty() {
            return Value::Null;
        }
        samples.sort_unstable_by(f32::total_cmp);
        let quantile = |q: usize| samples[(samples.len() - 1) * q / 100];
        serde_json::json!({"Count":samples.len(),"Min":samples[0],"P10":quantile(10),
            "Median":quantile(50),"P90":quantile(90),"Max":samples.last()})
    }

    /// Gather world distances on exactly the same dispatched rays as the radiance comparison.
    fn inspect(
        &self,
        planes: [&Surface; 2],
        pages: [FCardPhysicalPage; 2],
        side: usize,
        distance: &Surface,
    ) -> Outcome<Value> {
        let mut lost = Vec::new();
        let mut retained = Vec::new();
        let mut other = Vec::new();
        let [w, h] = self.extent;
        for y in 0..h {
            for x in 0..w {
                let indices: [usize; 2] = std::array::from_fn(|i| {
                    let [u, v] = pages[i].origin;
                    (v + y) * planes[i].width + u + x
                });
                if planes
                    .into_iter()
                    .zip(indices)
                    .any(|(s, i)| s.valid_trace.as_ref().is_some_and(|v| !v[i]))
                {
                    continue;
                }
                let index = indices[side];
                if distance.valid_trace.as_ref().is_some_and(|v| !v[index]) {
                    continue;
                }
                let t = FSurfaceCorrespondence::sample(distance, index)
                    .map_err(|e| format!("Read ray distance {index}: {e}"))?[0];
                if !t.is_finite() || t < 0. {
                    continue;
                }
                let mut lit = [false; 2];
                let mut valid = true;
                for i in 0..2 {
                    let rgb = FSurfaceCorrespondence::sample(planes[i], indices[i])
                        .map_err(|e| format!("Read ray energy {}: {e}", indices[i]))?;
                    valid &= rgb[..3].iter().all(|v| v.is_finite());
                    lit[i] = rgb[..3].iter().any(|&v| v != 0.);
                }
                if valid {
                    match lit {
                        [true, false] => lost.push(t),
                        [true, true] => retained.push(t),
                        _ => other.push(t),
                    }
                }
            }
        }
        Ok(
            serde_json::json!({"ReferenceLitOnly":Self::distribution(&mut lost),
            "BothLit":Self::distribution(&mut retained),"ReferenceBlack":Self::distribution(&mut other)}),
        )
    }

    /// Return the full energy delta so that sparse and large pages rank consistently.
    fn magnitude(&self) -> f64 {
        self.stats.absolute.iter().sum()
    }

    /// Preserve physical coordinates and instance associations alongside aggregate errors.
    fn report(
        &self,
        pages: [FCardPhysicalPage; 2],
        owner: Option<FCardOwner>,
        channels: usize,
        total: f64,
    ) -> Value {
        let mut item = self.stats.metrics(channels, total);
        item["PageIndices"] = pages.map(|p| p.index).into();
        item["Origins"] = serde_json::json!(pages.map(|p| p.origin));
        item["Extent"] = self.extent.into();
        item["PeakOffset"] = self.peak.map(|p| p.0).into();
        item["ReferenceLitOnly"] = self.black[1].into();
        item["CandidateLitOnly"] = self.black[2].into();
        item["BothBlack"] = self.black[3].into();
        if let Some(id) = owner {
            item["MeshIndices"] = [id.reference, id.candidate].into();
            item["Direction"] = id.direction.into();
            item["WorldOrigin"] = id.origin.into();
        }
        if self.distances.iter().any(Option::is_some) {
            item["HitDistance"] = serde_json::json!(&self.distances);
        }
        item
    }
}

struct FCardLayerError {
    channels: usize,
    count: u64,
    exact: u64,
    invalid: u64,
    depth_coverage: Option<[u64; 4]>,
    coverage: [u64; 4],
    history: std::collections::BTreeMap<[u8; 2], FCardHistoryError>,
    absolute: [f64; 4],
    signed: [f64; 4],
    pages: Vec<(FCardPageError, [FCardPhysicalPage; 2], Option<FCardOwner>)>,
    square: f64,
    peak: (f64, usize),
    preview: Option<Vec<u8>>,
}

impl FCardLayerError {
    /// Allocate a reference-space preview only when a difference directory was requested.
    fn new(name: &str, surface: &Surface, preview: bool) -> Self {
        let channels = match name {
            "Lumen.SceneDepth"
            | "Lumen.Radiosity.NumFramesAccumulatedAtlas"
            | "Lumen.Radiosity.TraceHitDistanceAtlas" => 1,
            "Lumen.SceneNormal" => 2,
            "Lumen.Radiosity.ProbeSHRedAtlas"
            | "Lumen.Radiosity.ProbeSHGreenAtlas"
            | "Lumen.Radiosity.ProbeSHBlueAtlas" => 4,
            _ => 3,
        };
        Self {
            channels,
            count: 0,
            exact: 0,
            invalid: 0,
            depth_coverage: (name == "Lumen.SceneDepth").then_some([0; 4]),
            coverage: [0; 4],
            history: Default::default(),
            absolute: [0.; 4],
            signed: [0.; 4],
            pages: Vec::new(),
            square: 0.,
            peak: (0., 0),
            preview: preview.then(|| vec![0; surface.width * surface.height * 3]),
        }
    }

    /// Count valid depth disagreements separately from errors in the depth values.
    fn add(&mut self, index: usize, a: [f32; 4], b: [f32; 4], ages: Option<[u8; 2]>) {
        if a[..self.channels]
            .iter()
            .chain(&b[..self.channels])
            .any(|v| !v.is_finite())
        {
            self.invalid += 1;
            return;
        }
        if let Some(coverage) = self.depth_coverage.as_mut() {
            coverage[usize::from(a[0] < 1.) * 2 + usize::from(b[0] < 1.)] += 1;
        }
        self.count += 1;
        if let Some(key) = ages {
            self.history
                .entry(key)
                .or_default()
                .add(a, b, self.channels);
        }
        self.exact += u64::from(a[..self.channels] == b[..self.channels]);
        for channel in 0..self.channels {
            let delta = f64::from(b[channel]) - f64::from(a[channel]);
            self.absolute[channel] += delta.abs();
            self.signed[channel] += delta;
            self.square += delta * delta;
            if delta.abs() > self.peak.0 {
                self.peak = (delta.abs(), index);
            }
            if let Some(image) = self.preview.as_mut() {
                let byte = (delta.abs() * 255.).round().min(255.) as u8;
                if self.channels == 1 {
                    image[index * 3..index * 3 + 3].fill(byte);
                } else if channel < 3 {
                    image[index * 3 + channel] = byte;
                } else {
                    for component in &mut image[index * 3..index * 3 + 3] {
                        *component = (*component).max(byte);
                    }
                }
            }
        }
    }

    /// Attach optional distance evidence without treating missing reference planes as zeros.
    fn bind_hit_distances(&mut self, frames: [&Frame; 2], planes: [&Surface; 2]) -> Outcome<()> {
        for (i, frame) in frames.into_iter().enumerate() {
            let Some(distance) = frame
                .surface("Lumen.Radiosity.TraceHitDistanceAtlas")
                .map_err(|e| format!("Load distance plane {i}: {e}"))?
            else {
                continue;
            };
            if [distance.width, distance.height] != [planes[i].width, planes[i].height] {
                return Err(format!(
                    "Distance plane {i} does not cover the trace lattice"
                ));
            }
            for (page, pair, _) in &mut self.pages {
                page.distances[i] = Some(
                    page.inspect(planes, *pair, i, &distance)
                        .map_err(|e| format!("Measure hits for page {}: {e}", pair[i].index))?,
                );
            }
        }
        Ok(())
    }

    /// Keep a bounded list of the largest contributors in the existing layer report.
    fn rank_pages(&self, total: f64) -> Vec<Value> {
        let mut ranked: Vec<_> = self.pages.iter().filter(|p| p.0.magnitude() > 0.).collect();
        ranked.sort_by(|a, b| {
            b.0.magnitude()
                .total_cmp(&a.0.magnitude())
                .then(a.1[0].index.cmp(&b.1[0].index))
        });
        ranked
            .into_iter()
            .take(32)
            .map(|(page, pair, owner)| page.report(*pair, *owner, self.channels, total))
            .collect()
    }

    /// Separate resident page overlap from actual dispatch coverage and history.
    fn summary(&self, name: &str) -> Value {
        let total = self.absolute.iter().sum::<f64>();
        let mut equal = 0;
        let mut equal_error = 0.;
        let mut groups = Vec::new();
        for (&ages, stats) in &self.history {
            if ages[0] == ages[1] {
                equal += stats.samples;
                equal_error += stats.absolute.iter().sum::<f64>();
            }
            groups.push(stats.summary(ages, self.channels, total));
        }
        let [unused, extra, missing, common] = self.coverage;
        let mean = |error: f64, n: u64| (n > 0).then(|| error / (n as f64 * self.channels as f64));
        let matching = mean(equal_error, equal);
        let differing = mean(total - equal_error, self.count - equal);
        if !groups.is_empty() {
            eprintln!(
                "{name} common={common} reference_only={missing} candidate_only={extra} equal_age={equal} equal_MAE={matching:?} unequal_MAE={differing:?}"
            );
        }
        serde_json::json!({
            "Name":name,"Channels":self.channels,"Samples":self.count,"NonFinite":self.invalid,
            "Pages":self.rank_pages(total), "ChannelBias":self.signed[..self.channels].iter().map(|v|v/self.count.max(1) as f64).collect::<Vec<_>>(),
            "Unused":unused,"ReferenceOnly":missing,"CandidateOnly":extra,"Shared":common,
            "MAE":mean(total,self.count),"RMSE":mean(self.square,self.count).map(f64::sqrt),
            "EqualAgeSamples":equal,"EqualAgeMAE":matching,
            "UnequalAgeMAE":(!groups.is_empty()).then_some(differing),"History":groups
        })
    }

    /// Emit errors in stored linear units over the common resident projection set.
    fn report(self, name: &str, surface: &Surface, output: Option<&Path>) -> Outcome<bool> {
        if self.count == 0 {
            return Ok(false);
        }
        let n = self.count as f64 * self.channels as f64;
        let mae = self.absolute.iter().sum::<f64>() / n;
        let rmse = (self.square / n).sqrt();
        let bias = self.signed.map(|v| v / self.count as f64);
        let bias = &bias[..self.channels];
        let x = self.peak.1 % surface.width;
        let y = self.peak.1 / surface.width;
        eprintln!(
            "{name} aligned valid={} skipped={} exact={} MAE={mae:.7} RMSE={rmse:.7} bias={bias:.7?} peak={:.7} at {x},{y}",
            self.count, self.invalid, self.exact, self.peak.0
        );
        if let Some([empty, extra, missing, both]) = self.depth_coverage {
            eprintln!(
                "Card depth empty={empty} reference_only={missing} candidate_only={extra} common={both}"
            );
        }
        if let (Some(dir), Some(pixels)) = (output, self.preview) {
            let path = dir.join(format!("{name}.png"));
            dump_gpu::preview(
                &path,
                [surface.width as u32, surface.height as u32],
                &pixels,
            )
            .map_err(|e| format!("Write {name} atlas difference: {e}"))?;
        }
        Ok(true)
    }
}

struct Frame {
    pre_exposure: Option<f32>,
    folder: PathBuf,
    passes: Vec<Value>,
    resources: Vec<Value>,
    view: Option<[usize; 2]>,
}

struct Surface {
    valid_trace: Option<Vec<bool>>,
    eye: Option<dump_gpu::FEyeAdaptationBuffer>,
    bytes: Vec<u8>,
    format: String,
    stride: usize,
    width: usize,
    height: usize,
    active: [usize; 2],
    pass: String,
    pre_exposure: Option<f32>,
}

/// Read UE's concatenated JSON objects without rewriting string contents.
fn read_stream(path: &Path) -> Outcome<Vec<Value>> {
    let data = fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let input = data.strip_prefix(&[239, 187, 191]).unwrap_or(&data);
    serde_json::Deserializer::from_slice(input)
        .into_iter()
        .collect::<Result<_, _>>()
        .map_err(|e| format!("Parse {}: {e}", path.display()))
}

/// Extract the viewport before allocation padding from a native post-process event.
fn view_extent(name: &str) -> Option<[usize; 2]> {
    let dims = name
        .rsplit('/')
        .next()?
        .strip_prefix("Tonemap ")?
        .split_whitespace()
        .next()?;
    let (x, y) = dims.split_once('x')?;
    Some([x.parse().ok()?, y.parse().ok()?])
}

/// Identify the scene divisor for packed post-processing planes.
fn post_divisor(name: &str) -> Option<usize> {
    match name {
        "BloomSetup" | "PostProcessing.SceneColor.HalfRes" | "BloomX" | "BloomY" => Some(2),
        "SceneDownsample4" | "BloomX1" | "BloomY1" => Some(4),
        "SceneDownsample8" | "BloomX2" | "BloomY2" => Some(8),
        "SceneDownsample16" | "BloomX3" | "BloomY3" => Some(16),
        "SceneDownsample32" | "BloomX4" | "BloomY4" => Some(32),
        "SceneDownsample64" | "BloomX5" | "BloomY5" => Some(64),
        _ => None,
    }
}

/// Parse the explicit subresource suffix used for standalone depth hierarchy planes.
fn hierarchy_mip(name: &str) -> Option<(&str, u32)> {
    let (plane, suffix) = name.split_once(".mip")?;
    if !matches!(plane, "HZBClosest" | "HZBFurthest") {
        return None;
    }
    let index = suffix.parse::<u32>().ok()?;
    (index < 16).then_some((plane, index))
}

/// Normalize the public resource names shared by the two render graphs.
fn semantic(name: &str) -> &str {
    match name {
        "Scene(1/4)" => "SceneDownsample4",
        "Scene(1/8)" => "SceneDownsample8",
        "Scene(1/16)" => "SceneDownsample16",
        "Scene(1/32)" => "SceneDownsample32",
        "Scene(1/64)" => "SceneDownsample64",
        "Lumen.RadianceCache.ProbeTraceData" => "ProbeTraceData",
        "Lumen.RadianceCache.DepthProbeAtlasTexture" => "DepthProbeAtlasTexture",
        "Lumen.RadianceCache.RadianceProbeAtlasTextureSource" => "RadianceCacheSource",
        "Lumen.RadianceCache.FinalRadianceAtlas" => "RadianceCache",
        "Lumen.RadianceCache.TempRadianceProbeAtlas" => "TempRadianceProbeAtlas",
        "Lumen.ScreenProbeGather.AdaptiveProbePlacementMask" => "AdaptiveProbePlacementMask",
        "Lumen.ScreenProbeGather.ScreenTileAdaptiveProbeHeader" => "ScreenTileAdaptiveProbeHeader",
        "Lumen.ScreenProbeGather.AdaptiveScreenProbeData" => "AdaptiveScreenProbeData",
        "Lumen.ScreenProbeGather.NumAdaptiveScreenProbes" => "NumAdaptiveScreenProbes",
        "Lumen.ScreenProbeGather.ScreenProbeRadianceSHAmbient" => "ScreenProbeRadianceSHAmbient",
        "Lumen.ScreenProbeGather.ScreenProbeRadianceSHDirectional" => {
            "ScreenProbeRadianceSHDirectional"
        }
        "Lumen.ScreenProbeGather.LightingProbabilityDensityFunction" => {
            "LightingProbabilityDensityFunction"
        }
        "Lumen.ScreenProbeGather.RayInfosForTracing" => "RayInfosForTracing",
        "Lumen.ScreenProbeGather.BRDFProbabilityDensityFunctionSH" => {
            "BRDFProbabilityDensityFunctionSH"
        }
        "Lumen.ScreenProbeGather.TraceRadiance" => "ScreenProbeTraceAtlas",
        "Lumen.ScreenProbeGather.ScreenProbeRadiance" => "ScreenProbeRadianceAtlas",
        "Lumen.ScreenProbeGather.ScreenProbeHitDistance" => "ScreenProbeHitDistance",
        "Lumen.ScreenProbeGather.ScreenProbeFilteredRadiance" => "ScreenProbeFilteredRadiance",
        "Lumen.CardPhysicalRects" => "Lumen.SurfaceCacheRects",
        "Lumen.SurfaceCache.Depth" => "Lumen.SceneDepth",
        "Lumen.SurfaceCache.Albedo" => "Lumen.SceneAlbedo",
        "Lumen.SurfaceCache.Normal" => "Lumen.SceneNormal",
        "Lumen.SurfaceCache.Emissive" => "Lumen.SceneEmissive",
        "Lumen.Radiosity.SceneIndirectLighting" => "Lumen.SceneIndirectLighting",
        "SceneDepthZ" => "SceneDepth",
        "Lumen.ScreenProbeGather.ShortRangeAO" => "ScreenSpaceBentNormal",
        "Lumen.ScreenProbeGather.TemporalShortRangeAO" => "TemporalScreenSpaceBentNormal",
        "Lumen.ScreenProbeGather.TemporalDiffuseIndirect" => "TemporalDiffuseIndirect",
        "Lumen.ScreenProbeGather.TemporalRoughSpecularIndirect" => "TemporalRoughSpecularIndirect",
        "Lumen.ScreenProbeGather.HistoryFastUpdateMode_NumFramesAccumulated" => {
            "FastUpdateMode_NumFramesAccumulated"
        }
        "Lumen.ScreenProbeGather.LightIsMoving" => "LightIsMoving",
        "Lumen.ScreenProbeGather.ScreenProbeMoving" => "ScreenProbeMoving",
        "Lumen.ScreenProbeGather.ScreenProbeDisocclusion" => "ScreenProbeDisocclusion",
        "Lumen.ScreenProbeGather.ScreenProbeSceneDepth" => "ScreenProbeSceneDepth",
        "Lumen.ScreenProbeGather.ScreenProbeWorldNormal" => "ScreenProbeWorldNormal",
        "Lumen.ScreenProbeGather.ScreenProbeTranslatedWorldPosition" => {
            "ScreenProbeTranslatedWorldPosition"
        }
        "Lumen.ScreenProbeGather.DiffuseIndirect" => "DiffuseIndirect",
        "Lumen.ScreenProbeGather.RoughSpecularIndirect" => "RoughSpecularIndirect",
        "Lumen.Reflections.ReflectionDownsampledDepth" => "ReflectionTraceDepth",
        "Lumen.Reflections.ReflectionRayBuffer" => "ReflectionScreenRayData",
        "Lumen.Reflections.NumFramesAccumulated" => "ReflectionNumFramesAccumulated",
        "Lumen.Reflections.SpecularAndSecondMoment" => "ReflectionTemporal",
        "Lumen.Reflections.SpecularIndirect" => "ReflectionSpatial",
        "Lumen.Reflections.TraceRadiance" => "ReflectionWorld",
        "Lumen.Reflections.ResolvedSpecularIndirectDepth" => "ReflectionResolveDepth",
        "Lumen.Reflections.ResolvedSpecularIndirect" => "ReflectionResolve",
        "Translucency.AfterDOF.Color" => "Translucency",
        "EyeAdaptationBuffer" => "EyeAdaptation",
        "PreviousEyeAdaptationBuffer" => "PreviousEyeAdaptation",
        n if n.starts_with("SlateOutputTexture") => "SlateOutputTexture",
        n => n,
    }
}

impl Frame {
    /// Read the last produced buffer including imported resources from the native render graph.
    fn radiosity_buffer(&self, name: &str) -> Outcome<Vec<u8>> {
        let (_, file, _) = self
            .locate(name)
            .ok_or_else(|| format!("Missing radiosity binding {name}"))?;
        fs::read(self.folder.join("Resources").join(file)).map_err(|e| format!("Read {name}: {e}"))
    }

    /// Resolve an atlas extent without recursively decoding the texture.
    fn radiosity_extent(&self, name: &str) -> Outcome<[usize; 2]> {
        let desc = self
            .resources
            .iter()
            .find(|r| r["Name"] == name)
            .ok_or_else(|| format!("Missing atlas descriptor {name}"))?;
        let dimension = |field: &str| {
            desc[field]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| (1..=16384).contains(&n))
                .ok_or_else(|| format!("Invalid {field} for {name}"))
        };
        Ok([dimension("ExtentX")?, dimension("ExtentY")?])
    }

    /// Restrict a transient filter target to the sub-tiles actually dispatched for this frame.
    fn radiosity_mask(&self, extent: [usize; 2]) -> Outcome<Vec<bool>> {
        let physical = self
            .radiosity_extent("Lumen.SceneFinalLighting")
            .map_err(|e| format!("Read card extent: {e}"))?;
        let probes = self
            .radiosity_extent("Lumen.Radiosity.ProbeSHRedAtlas")
            .map_err(|e| format!("Read probe extent: {e}"))?;
        let spacing = physical[0] / probes[0];
        let side = extent[0] / probes[0];
        if !matches!(spacing, 1 | 2 | 4 | 8)
            || !(1..=16).contains(&side)
            || probes.map(|n| n * spacing) != physical
            || probes.map(|n| n * side) != extent
        {
            return Err(format!(
                "Inconsistent radiosity extents {physical:?} {probes:?} {extent:?}"
            ));
        }
        let counter = self
            .radiosity_buffer("Lumen.RadiosityTileAllocator")
            .map_err(|e| format!("Read tile counter: {e}"))?;
        let count = u32::from_le_bytes(
            *counter
                .first_chunk::<4>()
                .ok_or("Truncated radiosity counter")?,
        ) as usize;
        let [width, height] = extent;
        let mut mask = vec![false; width * height];
        if count == 0 {
            return Ok(mask);
        }
        let tiles = self
            .radiosity_buffer("Lumen.RadiosityTiles")
            .map_err(|e| format!("Read tile queue: {e}"))?;
        let pages = self
            .radiosity_buffer("Lumen.PageBuffer")
            .map_err(|e| format!("Read radiosity page table: {e}"))?;
        let active = tiles
            .as_chunks::<4>()
            .0
            .get(..count)
            .ok_or_else(|| format!("Truncated queue for {count} radiosity tiles"))?;
        let span = if spacing >= 4 {
            side
        } else {
            side * (8 / spacing)
        };
        for word in active {
            let packed = u32::from_le_bytes(*word) as usize;
            let page = packed & 0x3f_ffff;
            let record = pages
                .as_chunks::<64>()
                .0
                .get(page)
                .ok_or_else(|| format!("Missing radiosity page {page}"))?;
            let uv = record[32..40]
                .as_chunks::<4>()
                .0
                .first_chunk::<2>()
                .ok_or("Missing physical card origin")?
                .map(f32::from_le_bytes);
            if uv.iter().any(|v| !(0.0..1.0).contains(v)) {
                return Err(format!("Invalid page {page} atlas origin {uv:?}"));
            }
            let [x, y]: [usize; 2] = std::array::from_fn(|axis| {
                let coordinate = (packed >> (22 + axis * 5)) & 31;
                let origin = (uv[axis] * physical[axis] as f32 + 0.5) as usize;
                origin / spacing * side + coordinate * span
            });
            if x + span > width || y + span > height {
                return Err(format!(
                    "Radiosity tile {packed:#x} outside {width}x{height}"
                ));
            }
            for row in y..y + span {
                let offset = row * width + x;
                mask[offset..offset + span].fill(true);
            }
        }
        Ok(mask)
    }

    /// Discard the padding of native power-of-two upload buffers.
    fn capture_count(&self, desc: &Value, length: usize) -> Outcome<usize> {
        if desc["Format"] == "StructuredUint4" {
            return Ok(length);
        }
        self.passes
            .iter()
            .filter_map(|p| p["ParentEventScopes"].as_array())
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|label| label.strip_prefix("LumenSceneUpdate: "))
            .find_map(|s| s.split_once(" card captures").map(|v| v.0))
            .ok_or("Missing LumenSceneUpdate capture count")?
            .parse::<usize>()
            .map_err(|e| format!("Decode Lumen card count: {e}"))
    }

    /// Restrict transient card targets to the rectangles submitted by the capture pass.
    fn card_mask(&self, width: usize, height: usize, stride: usize) -> Outcome<Option<Vec<bool>>> {
        let Some((desc, file, _)) = self.locate("Lumen.CardCaptureRects") else {
            return Ok(None);
        };
        let bytes = fs::read(self.folder.join("Resources").join(file))
            .map_err(|e| format!("Read Lumen capture rectangles: {e}"))?;
        let (rects, tail) = bytes.as_chunks::<16>();
        if !tail.is_empty() {
            return Err("Truncated Lumen rectangle list".into());
        }
        let count = self
            .capture_count(desc, rects.len())
            .map_err(|e| format!("Read capture count: {e}"))?;
        let active = rects
            .get(..count)
            .ok_or_else(|| format!("Expected {count} Lumen rectangles, got {}", rects.len()))?;
        let mut mask = vec![
            false;
            width
                .checked_mul(height)
                .ok_or("Card capture mask overflow")?
        ];
        for (i, rect) in active.iter().enumerate() {
            let bounds: [usize; 4] = std::array::from_fn(|axis| {
                let at = axis * 4;
                u32::from_le_bytes([rect[at], rect[at + 1], rect[at + 2], rect[at + 3]]) as usize
            });
            if bounds.iter().any(|v| !v.is_multiple_of(stride)) {
                return Err(format!(
                    "Unaligned capture rectangle {i} {bounds:?} at stride {stride}"
                ));
            }
            let [x, y, r, b] = bounds.map(|v| v / stride);
            if x >= r || y >= b || r > width || b > height {
                return Err(format!(
                    "Invalid Lumen capture rectangle {i} [{x},{y},{r},{b}] for {width}x{height}"
                ));
            }
            for row in y..b {
                mask[row * width + x..row * width + r].fill(true);
            }
        }
        Ok(Some(mask))
    }

    /// Require completed metadata before looking up pass versions.
    fn open(dir: &str) -> Outcome<Self> {
        let folder = PathBuf::from(dir);
        let base = folder.join("Base");
        let status = fs::read_to_string(base.join("Status.txt"))
            .map_err(|e| format!("Read capture status {dir}: {e}"))?;
        if status.trim() != "ok" {
            return Err(format!("Incomplete GPU frame {dir}: {status}"));
        }
        let resources = read_stream(&base.join("ResourceDescs.json"))
            .map_err(|e| format!("Read descriptors: {e}"))?;
        let passes =
            read_stream(&base.join("Passes.json")).map_err(|e| format!("Read event graph: {e}"))?;
        let view = passes
            .iter()
            .find_map(|p| view_extent(p["EventName"].as_str()?));
        let pre_exposure = parameters::resolve(&folder, &passes)
            .map_err(|e| format!("Resolve view pre-exposure in {dir}: {e}"))?;
        Ok(Self {
            pre_exposure,
            folder,
            passes,
            resources,
            view,
        })
    }

    /// Select the producer explicitly for multiply-written geometry and exposure resources.
    fn locate(&self, name: &str) -> Option<(&Value, String, String)> {
        // RDG reuses the same debug name for each spatial pass. Select by producer order.
        let screen_source = match name {
            "ScreenProbeScreenHit" => Some("Lumen.ScreenProbeGather.TraceHit"),
            "ScreenProbeScreenRadiance" => Some("Lumen.ScreenProbeGather.TraceRadiance"),
            "ReflectionScreen" => Some("Lumen.Reflections.TraceRadiance"),
            "ReflectionScreenMask" | "ReflectionScreenDistance" => {
                Some("Lumen.Reflections.TraceHit")
            }
            _ => None,
        };
        let version = match name {
            "SpatialFilter0Atlas" => Some(0),
            "SpatialFilter1Atlas" => Some(1),
            _ => None,
        };
        let producer = version.and_then(|n| {
            self.passes
                .iter()
                .enumerate()
                .filter(|(_, p)| p["EventName"] == "FilterRadianceWithGather")
                .nth(n)
                .map(|(i, _)| i)
        });
        let mut best = None;
        let mut rank = None;
        for d in &self.resources {
            let Some(label) = d["Name"].as_str() else {
                continue;
            };
            let spatial = producer.is_some()
                && label == "Lumen.ScreenProbeGather.ScreenProbeFilteredRadiance";
            let gather = matches!(
                label,
                "Lumen.ScreenProbeGather.DiffuseIndirect"
                    | "Lumen.ScreenProbeGather.RoughSpecularIndirect"
            );
            let bent = label == "Lumen.ScreenProbeGather.ShortRangeAO";
            let repaired =
                (gather || bent) && name.strip_suffix("History") == Some(semantic(label));
            let blur = matches!(label, "BloomX" | "BloomY")
                && name.starts_with(label)
                && post_divisor(name).is_some();
            let mip = hierarchy_mip(name)
                .filter(|(plane, index)| {
                    *plane == label
                        && d["NumMips"]
                            .as_u64()
                            .is_some_and(|levels| u64::from(*index) < levels)
                })
                .map(|(_, index)| index);
            let screen = screen_source == Some(label);
            let world_hit = matches!(name, "ReflectionWorldMask" | "ReflectionWorldDistance")
                && label == "Lumen.Reflections.TraceHit";
            if mip.is_none()
                && !world_hit
                && !screen
                && !spatial
                && !repaired
                && !blur
                && semantic(label) != name
            {
                continue;
            }
            let uid = d["UniqueResourceName"].as_str()?;
            if !uid.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let level = mip.unwrap_or_default();
            let array = format!("{uid}.[0].mip{level}");
            let single = if d["Desc"] == "FRDGTextureDesc" {
                format!("{uid}.mip{level}")
            } else {
                uid.to_owned()
            };
            if !screen && !spatial && !gather && !bent && !blur && best.is_none() {
                let initial = format!("{single}.v{}.bin", "0".repeat(uid.len()));
                if self.folder.join("Resources").join(&initial).is_file() {
                    best = Some((d, initial, "External".into()));
                }
            }
            for (index, p) in self.passes.iter().enumerate() {
                if spatial && producer != Some(index) {
                    continue;
                }
                let Some(sub) = p["OutputResources"].as_array().and_then(|outputs| {
                    outputs
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|&s| s == single || s == array)
                }) else {
                    continue;
                };
                let event = p["EventName"].as_str()?;
                if bent
                    && ((repaired && event != "HistoryFix")
                        || (!repaired && !event.starts_with("ShortRangeAO_ScreenSpace")))
                {
                    continue;
                }
                if screen && !event.starts_with("TraceScreen(") {
                    continue;
                }
                if blur {
                    // Native blur targets share a label while standalone levels carry a suffix.
                    if event.starts_with("GaussianBlur.") {
                        let divisor = post_divisor(name)?;
                        let [w, h] = self.view?.map(|x| x.div_ceil(divisor));
                        if !event.starts_with(&format!("GaussianBlur.{label} {w}x{h} ")) {
                            continue;
                        }
                    } else if label != name {
                        continue;
                    }
                }
                if gather
                    && ((repaired && event != "HistoryFix")
                        || (!repaired && !event.starts_with("ScreenProbeIntegrate")))
                {
                    continue;
                }
                let ptr = p["Pointer"].as_str()?;
                if !ptr.bytes().all(|b| b.is_ascii_hexdigit()) {
                    continue;
                }
                let path = format!("{sub}.v{ptr}.bin");
                let preferred = match name {
                    "GBufferA" | "GBufferB" | "GBufferC" | "GBufferD" => {
                        event == "ShadeGBufferCS" || event.starts_with("BasePass")
                    }
                    "SceneDepth" => {
                        event.starts_with("Emit Scene Depth") || event.starts_with("DepthPass")
                    }
                    "EyeAdaptation" => event.contains("EyeAdaptation"),
                    "SceneColor" => event.contains("ComposeTranslucency"),
                    _ => false,
                };
                let order = if name == "ProbeTraceData" {
                    usize::MAX - index
                } else {
                    index
                };
                let score = (preferred, d["ExtentX"].as_u64().unwrap_or(0), order);
                if rank.is_none_or(|r| score > r)
                    && self.folder.join("Resources").join(&path).is_file()
                {
                    best = Some((d, path, event.to_owned()));
                    rank = Some(score);
                }
            }
        }
        best
    }

    /// Locate adjacent writes to one scene-color subresource in RDG execution order.
    fn fog_versions(&self) -> Option<(&Value, String, String, String)> {
        for desc in self.resources.iter().filter(|d| d["Name"] == "SceneColor") {
            let Some(uid) = desc["UniqueResourceName"].as_str() else {
                continue;
            };
            if uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let sub = format!("{uid}.mip0");
            let mut previous = None;
            for pass in &self.passes {
                if !pass["OutputResources"]
                    .as_array()
                    .is_some_and(|outputs| outputs.iter().any(|label| label == &sub))
                {
                    continue;
                }
                let current = pass["Pointer"]
                    .as_str()
                    .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(|p| format!("{sub}.v{p}.bin"));
                if pass["EventName"] == "Fog"
                    && let (Some((file, event)), Some(after)) = (previous.take(), current.as_ref())
                {
                    return Some((desc, file, after.clone(), event));
                }
                previous = current.map(|file| {
                    (
                        file,
                        pass["EventName"].as_str().unwrap_or_default().to_owned(),
                    )
                });
            }
        }
        None
    }

    /// Resolve the native fog boundaries without aliasing later translucency writes.
    fn native_fog(&self, name: &str) -> Outcome<Option<Surface>> {
        let Some((desc, before, after, event)) = self.fog_versions() else {
            return Ok(None);
        };
        let (file, pass) = if name == "SceneColorBeforeFog" {
            (
                before,
                if event.is_empty() {
                    "RDG before Fog".to_string()
                } else {
                    event
                },
            )
        } else {
            (after, "Fog".to_string())
        };
        if !self.folder.join("Resources").join(&file).is_file() {
            return Ok(None);
        }
        self.decode(name, desc, file, pass)
            .map_err(|e| format!("Decode {name} from the fog pass: {e}"))
    }

    /// Isolate the signed scattering and extinction change in the active render rectangle.
    fn fog_contribution(&self) -> Outcome<Option<Surface>> {
        let Some(before) = self
            .surface("SceneColorBeforeFog")
            .map_err(|e| format!("Load fog input: {e}"))?
        else {
            return Ok(None);
        };
        let Some(mut after) = self
            .surface("SceneColorAfterFog")
            .map_err(|e| format!("Load fog output: {e}"))?
        else {
            return Ok(None);
        };
        if before.active != after.active || before.pre_exposure != after.pre_exposure {
            return Err("Fog boundaries disagree on view extent or pre-exposure".into());
        }
        let [width, height] = before.active;
        let size = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(16))
            .ok_or("Fog delta exceeds addressable memory")?;
        let mut bytes = Vec::with_capacity(size);
        for y in 0..height {
            for x in 0..width {
                let sample = |surface: &Surface| -> Outcome<[f32; 4]> {
                    let start = (surface.width * y + x) * surface.stride;
                    surface
                        .bytes
                        .get(start..start + surface.stride)
                        .and_then(|pixel| dump_gpu::pixel(&surface.format, pixel))
                        .ok_or_else(|| format!("Invalid fog pixel at {x},{y} for {}", surface.pass))
                };
                let a = sample(&before).map_err(|e| format!("Decode incident scene color: {e}"))?;
                let b =
                    sample(&after).map_err(|e| format!("Decode attenuated scene color: {e}"))?;
                bytes.extend(
                    [b[0] - a[0], b[1] - a[1], b[2] - a[2], 1.]
                        .into_iter()
                        .flat_map(f32::to_le_bytes),
                );
            }
        }
        after.pass = format!("{} minus {}", after.pass, before.pass);
        after.width = width;
        after.height = height;
        after.bytes = bytes;
        after.format = "PF_A32B32G32R32F".into();
        after.stride = 16;
        Ok(Some(after))
    }

    /// Recover the net direct-light contribution from successive native scene color writes.
    fn direct_light(&self) -> Outcome<Option<Surface>> {
        for desc in &self.resources {
            if desc["Name"] != "SceneColor" {
                continue;
            }
            let Some(uid) = desc["UniqueResourceName"].as_str() else {
                continue;
            };
            if uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let sub = format!("{uid}.mip0");
            let mut previous = None;
            let mut first = None;
            let mut last = None;
            for p in &self.passes {
                if !p["OutputResources"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|r| r == &sub))
                {
                    continue;
                }
                let event = p["EventName"].as_str().unwrap_or_default();
                let current = p["Pointer"]
                    .as_str()
                    .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_hexdigit()));
                if event.starts_with("RenderLight ") {
                    if first.is_none() {
                        let Some(before) = previous else {
                            break;
                        };
                        first = Some(before);
                    }
                    last = current;
                } else if first.is_some() {
                    break;
                }
                previous = current;
            }
            let (Some(start), Some(end)) = (first, last) else {
                continue;
            };
            let file = |ptr: &str| format!("{sub}.v{ptr}.bin");
            if ![start, end]
                .iter()
                .all(|p| self.folder.join("Resources").join(file(p)).is_file())
            {
                continue;
            }
            let read = |ptr: &str| self.decode("SceneColor", desc, file(ptr), ptr.to_owned());
            let Some(before) = read(start).map_err(|e| format!("Before direct light: {e}"))? else {
                continue;
            };
            let Some(mut after) = read(end).map_err(|e| format!("After direct light: {e}"))? else {
                continue;
            };
            let mut data = Vec::with_capacity(after.width * after.height * 16);
            for (x, y) in before
                .bytes
                .chunks_exact(before.stride)
                .zip(after.bytes.chunks_exact(after.stride))
                .take(after.width * after.height)
            {
                let a = dump_gpu::pixel(&before.format, x).ok_or("Invalid pre-light pixel")?;
                let b = dump_gpu::pixel(&after.format, y).ok_or("Invalid post-light pixel")?;
                data.extend(
                    [b[0] - a[0], b[1] - a[1], b[2] - a[2], 1.]
                        .into_iter()
                        .flat_map(f32::to_le_bytes),
                );
            }
            after.bytes = data;
            after.format = "PF_A32B32G32R32F".into();
            after.stride = 16;
            after.pass = format!("RenderLight {end} minus {start}");
            return Ok(Some(after));
        }
        Ok(None)
    }

    /// Match the external scene color bound to Lumen rather than a same-named current target.
    fn previous_scene(&self) -> Outcome<Option<Surface>> {
        for pass in self
            .passes
            .iter()
            .filter(|p| p["EventName"] == "TraceScreen(Scene)")
        {
            let Some(inputs) = pass["InputResources"].as_array() else {
                continue;
            };
            for desc in self.resources.iter().filter(|r| r["Name"] == "SceneColor") {
                let Some(uid) = desc["UniqueResourceName"].as_str() else {
                    continue;
                };
                if uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_hexdigit()) {
                    continue;
                }
                let sub = format!("{uid}.mip0");
                if !inputs.iter().any(|v| v.as_str() == Some(&sub)) {
                    continue;
                }
                let file = format!("{sub}.v{}.bin", "0".repeat(uid.len()));
                if !self.folder.join("Resources").join(&file).is_file() {
                    continue;
                }
                let mut previous = self
                    .decode("PreviousSceneColor", desc, file, "External".into())
                    .map_err(|e| format!("Decode previous screen input: {e}"))?;
                if let Some(image) = previous.as_mut() {
                    image.pre_exposure =
                        parameters::previous_scene_exposure(&self.folder, &self.passes)
                            .map_err(|e| format!("Read previous scene exposure: {e}"))?;
                }
                return Ok(previous);
            }
        }
        Ok(None)
    }

    /// Compare trace flags, receiver depth and ray distance in the producing pass's domain.
    fn reflection_channel(&self, key: &str) -> Outcome<Option<Surface>> {
        let screen = key.starts_with("ReflectionScreen") || key == "ReflectionTraceDepth";
        let label = if screen {
            "ReflectionScreen"
        } else {
            "ReflectionWorld"
        };
        let Some((desc, file, pass)) = self.locate(key).or_else(|| self.locate(label)) else {
            return Ok(None);
        };
        let Some(mut field) = self
            .decode(key, desc, file, pass)
            .map_err(|e| format!("Decode {key} from {label}: {e}"))?
        else {
            return Ok(None);
        };
        match field.format.as_str() {
            "PF_R16F" if key != "ReflectionTraceDepth" => field
                .native_trace_channel(key)
                .map_err(|e| format!("Read signed reflection distance: {e}"))?,
            "PF_R32_FLOAT" if key == "ReflectionTraceDepth" => {}
            "ReflectionTrace" => field
                .packed_trace_channel(key)
                .map_err(|e| format!("Read packed reflection traces: {e}"))?,
            _ => return Ok(None),
        }
        Ok(Some(field))
    }

    /// Load a validated texture version, keeping allocation and view dimensions separate.
    fn surface(&self, name: &str) -> Outcome<Option<Surface>> {
        if name == "FogContribution" {
            return self
                .fog_contribution()
                .map_err(|e| format!("Isolate height fog: {e}"));
        }
        if matches!(
            name,
            "ReflectionScreenMask"
                | "ReflectionWorldMask"
                | "ReflectionScreenDistance"
                | "ReflectionWorldDistance"
                | "ReflectionTraceDepth"
        ) {
            return self
                .reflection_channel(name)
                .map_err(|e| format!("Read {name}: {e}"));
        }
        let Some((desc, file, pass)) = self.locate(name) else {
            return if name == "MarkedRadianceProbes" {
                marks::replay(self).map_err(|e| format!("Reconstruct cache requests: {e}"))
            } else if name == "PreviousSceneColor" {
                self.previous_scene()
                    .map_err(|e| format!("Locate external scene history: {e}"))
            } else if matches!(name, "SceneColorBeforeFog" | "SceneColorAfterFog") {
                self.native_fog(name)
                    .map_err(|e| format!("Locate {name}: {e}"))
            } else if name == "DirectLighting" {
                self.direct_light()
                    .map_err(|e| format!("Extract light accumulation: {e}"))
            } else {
                Ok(None)
            };
        };
        let mut field = self
            .decode(name, desc, file, pass)
            .map_err(|e| format!("Decode {name}: {e}"))?;
        if name == "ReflectionScreen"
            && let Some(view) = field.as_mut()
            && let Some(mask) = self
                .reflection_channel("ReflectionScreenMask")
                .map_err(|e| format!("Trace visibility: {e}"))?
        {
            if mask.active != view.active || mask.width != view.width || mask.height != view.height
            {
                return Err(format!("Incompatible hit flags for {name}"));
            }
            let mut valid = mask
                .valid_trace
                .unwrap_or_else(|| vec![true; mask.bytes.len()]);
            for (keep, bit) in valid.iter_mut().zip(mask.bytes) {
                *keep &= bit != 0;
            }
            view.valid_trace = Some(valid);
        }
        if matches!(
            name,
            "Lumen.Radiosity.TraceHitDistanceAtlas"
                | "Lumen.Radiosity.ProbeSHRedAtlas"
                | "Lumen.Radiosity.ProbeSHGreenAtlas"
                | "Lumen.Radiosity.ProbeSHBlueAtlas"
                | "Lumen.Radiosity.FilteredTraceRadianceAtlas"
                | "Lumen.Radiosity.TraceRadianceAtlas"
        ) && let Some(view) = field.as_mut()
        {
            let mask = self
                .radiosity_mask([view.width, view.height])
                .map_err(|e| format!("Resolve filtered trace coverage: {e}"))?;
            eprintln!(
                "{name} active physical samples={}",
                mask.iter().filter(|&&v| v).count()
            );
            view.valid_trace = Some(mask);
        }
        if let Some(stride) = card_capture_stride(name)
            && let Some(view) = field.as_mut()
        {
            view.valid_trace = self
                .card_mask(view.width, view.height, stride)
                .map_err(|e| format!("Resolve {name} capture domain: {e}"))?;
        }
        Ok(field)
    }

    /// Ignore unwritten RDG tiles using the signed depth emitted by reflection ray generation.
    fn trace_mask(&self, extent: [usize; 2], name: &str) -> Outcome<Option<Vec<bool>>> {
        let Some(depth) = self
            .surface("ReflectionTraceDepth")
            .map_err(|e| format!("Read reflection depth: {e}"))?
        else {
            return Ok(None);
        };
        if extent != [depth.width, depth.height] {
            if !matches!(
                name,
                "ReflectionSpatial" | "ReflectionResolveDepth" | "ReflectionNumFramesAccumulated"
            ) {
                return Err(format!("Mismatched trace depth for {extent:?}"));
            }
            let Some(temporal) = self
                .surface("ReflectionTemporal")
                .map_err(|e| format!("Read temporal coverage: {e}"))?
            else {
                return Ok(None);
            };
            if [temporal.width, temporal.height] != extent {
                return Err("Mismatched temporal reflection extent".into());
            }
            return temporal
                .bytes
                .chunks_exact(temporal.stride)
                .take(extent[0] * extent[1])
                .map(|b| {
                    let v =
                        dump_gpu::pixel(&temporal.format, b).ok_or("Invalid temporal sample")?;
                    Ok(v[..3] != [65024., 65024., 64512.] && v[..3] != [65504.; 3])
                })
                .collect::<Outcome<Vec<_>>>()
                .map(Some);
        }
        if depth.format != "PF_R32_FLOAT" {
            return Err(format!("Unsupported trace depth {}", depth.format));
        }
        Ok(Some(
            depth
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .take(extent[0] * extent[1])
                .map(|v| f32::from_le_bytes(*v) > 0.)
                .collect(),
        ))
    }

    /// Decode one producer version using the allocation format declared by RDG.
    fn decode(
        &self,
        name: &str,
        desc: &Value,
        file: String,
        pass: String,
    ) -> Outcome<Option<Surface>> {
        let path = self.folder.join("Resources").join(file);
        let mut bytes = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let mut format = desc["Format"].as_str().unwrap_or_default().to_owned();
        // Native DumpGPU expands block-compressed resources before copying to staging.
        if desc["Desc"] == "FRDGTextureDesc" && desc["File"].is_null() {
            format = match format.as_str() {
                "PF_BC5" => "PF_G16R16F".into(),
                "PF_BC6H" | "PF_BC7" => "PF_FloatRGBA".into(),
                _ => format,
            };
        }
        let mut width = desc["ExtentX"].as_u64().unwrap_or(0) as usize;
        let mut rows = desc["ExtentY"].as_u64().unwrap_or(0) as usize;
        if let Some((plane, mip)) = hierarchy_mip(name)
            && desc["Name"] == plane
            && width > 0
            && rows > 0
        {
            width = (width >> mip).max(1);
            rows = (rows >> mip).max(1);
        }
        let slices = desc["Depth"].as_u64().unwrap_or(1).max(1) as usize;
        let mut height = rows.checked_mul(slices).ok_or("Volume extent overflow")?;
        if name == "MarkedRadianceProbes" && format == "PF_R32_UINT" {
            if !bytes.len().is_multiple_of(4) {
                return Err(format!("Truncated cache mark buffer {}", path.display()));
            }
            bytes = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| if *v == [0; 4] { 0 } else { 255 })
                .collect();
            // Older D3D12 captures stored the four 48-cubed clipmaps as a flat buffer.
            if rows == 1 && width == 192 * 48 * 48 {
                width = 192;
                height = 48 * 48;
            }
            format = "PF_G8".into();
        }
        if name == "NumAdaptiveScreenProbes" {
            if bytes.len() != 4 {
                return Err(format!(
                    "Invalid adaptive probe counter in {}",
                    path.display()
                ));
            }
            width = 1;
            height = 1;
            format = "PF_R32_UINT".into();
        }
        if name == "AdaptiveScreenProbeData" {
            let Some(view) = self.view.or_else(|| {
                let depth = self
                    .resources
                    .iter()
                    .find(|r| r["Name"] == "SceneDepth" && r["File"].is_string())?;
                Some([
                    depth["ExtentX"].as_u64()? as usize,
                    depth["ExtentY"].as_u64()? as usize,
                ])
            }) else {
                return Ok(None);
            };
            bytes = probes::occupancy(self, &bytes, view).map_err(|e| {
                format!(
                    "Decode adaptive screen coordinates in {}: {e}",
                    path.display()
                )
            })?;
            [width, height] = view;
            format = "PF_R32_UINT".into();
        }
        if name == "BRDFProbabilityDensityFunctionSH" && desc["Desc"] == "FRDGBufferDesc" {
            if desc["BytesPerElement"] != 2 || !bytes.len().is_multiple_of(18) {
                return Err(format!(
                    "Invalid transfer function buffer {}",
                    path.display()
                ));
            }
            width = 9;
            height = bytes.len() / 18;
            format = "PF_R16F".into();
        }
        if name == "ScreenProbeRadianceSHDirectional" && format == "PF_FloatRGBA" {
            if !width.is_multiple_of(6)
                || width == 0
                || height == 0
                || width.checked_mul(height).and_then(|n| n.checked_mul(8)) != Some(bytes.len())
            {
                return Err(format!(
                    "Invalid directional SH layout at {}",
                    path.display()
                ));
            }
            // Convert six per-channel float4 planes to eight RGB coefficient planes, retaining both W terms.
            let columns = width / 6;
            let mut terms = Vec::with_capacity(bytes.len());
            for row in bytes.chunks_exact(width * 8) {
                for term in 0..8 {
                    for probe in 0..columns {
                        for channel in 0..3 {
                            let column = (channel * 2 + term / 4) * columns + probe;
                            let at = column * 8 + (term % 4) * 2;
                            terms.extend_from_slice(&row[at..at + 2]);
                        }
                        terms.extend_from_slice(&0u16.to_le_bytes());
                    }
                }
            }
            bytes = terms;
            width = columns * 8;
        }
        if name == "ScreenProbeSceneDepth" && format == "PF_R32_UINT" {
            format = "PF_R32_FLOAT".into();
        }
        if name == "ScreenProbeScreenHit" && format == "PF_R32_UINT" {
            if !bytes.len().is_multiple_of(4) {
                return Err(format!("Truncated trace hit flags in {}", path.display()));
            }
            bytes = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| if word[0] & 1 == 0 { 0 } else { 255 })
                .collect();
            format = "PF_R8".into();
        }
        if matches!(
            name,
            "ScreenSpaceBentNormal"
                | "ScreenSpaceBentNormalHistory"
                | "TemporalScreenSpaceBentNormal"
        ) && format == "PF_R32_UINT"
        {
            let mut rgb = Vec::with_capacity(bytes.len() * 4);
            for word in bytes.as_chunks::<4>().0 {
                let bits = u32::from_le_bytes(*word);
                let channels = [
                    (bits >> 21) as f32 / 2047.,
                    ((bits >> 10) & 2047) as f32 / 2047.,
                    (bits & 1023) as f32 / 1023.,
                    1.,
                ];
                rgb.extend(channels.into_iter().flat_map(f32::to_le_bytes));
            }
            bytes = rgb;
            format = "PF_A32B32G32R32F".into();
        }
        if name == "Histogram.Scatter32" && format == "PF_R32_UINT" {
            if width != 128 || height != 1 || bytes.len() != 512 {
                return Err(format!("Invalid histogram counters in {}", path.display()));
            }
            bytes = bytes
                .as_chunks::<8>()
                .0
                .iter()
                .flat_map(|word| {
                    let samples = (u64::from_le_bytes(*word) as f64 / 524288.) as f32;
                    samples.to_le_bytes()
                })
                .collect();
            width = 64;
            format = "PF_R32_FLOAT".into();
        }
        if name == "Histogram" && format == "PF_A32B32G32R32F" && width == 16 && height == 2 {
            bytes = bytes
                .get(..64 * 4)
                .ok_or("Incomplete histogram texture")?
                .to_vec();
            width = 64;
            height = 1;
            format = "PF_R32_FLOAT".into();
        }
        let metering = matches!(name, "EyeAdaptation" | "PreviousEyeAdaptation");
        let eye = if metering && desc["Desc"] == "FRDGBufferDesc" {
            Some(
                dump_gpu::FEyeAdaptationBuffer::read(&bytes)
                    .map_err(|e| format!("Read exposure records: {e}"))?,
            )
        } else {
            None
        };
        if metering {
            let offset = if format == "PF_G32R32F" { 4 } else { 0 };
            bytes = bytes
                .get(offset..offset + 4)
                .ok_or("Missing exposure multiplier")?
                .to_vec();
            format = "PF_R32_FLOAT".into();
            width = 1;
            height = 1;
        }
        let Some(stride) = dump_gpu::stride(&format) else {
            return Ok(None);
        };
        let required = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(stride))
            .ok_or("Texture size overflow")?;
        if required == 0 || bytes.len() < required {
            return Err(format!(
                "Invalid {name} extent {width}x{height} for {} bytes",
                bytes.len()
            ));
        }
        let active = self
            .view
            .map(|extent| {
                if let Some(divisor) = post_divisor(name) {
                    extent.map(|n| n.div_ceil(divisor))
                } else {
                    extent
                }
            })
            .filter(|&[x, y]| {
                x > 0 && y > 0 && x <= width && y <= height && width - x < 8 && height - y < 8
            })
            .unwrap_or([width, height]);
        let valid_trace = if matches!(
            name,
            "ReflectionScreenRayData"
                | "ReflectionScreen"
                | "ReflectionScreenMask"
                | "ReflectionWorldMask"
                | "ReflectionScreenDistance"
                | "ReflectionWorldDistance"
                | "ReflectionSpatial"
                | "ReflectionWorld"
                | "ReflectionNumFramesAccumulated"
                | "ReflectionResolveDepth"
        ) && desc["Name"]
            .as_str()
            .is_some_and(|s| s.starts_with("Lumen.Reflections."))
        {
            self.trace_mask([width, height], name)
                .map_err(|e| format!("Validate {name} coverage: {e}"))?
        } else {
            None
        };
        Ok(Some(Surface {
            valid_trace,
            eye,
            bytes,
            format,
            stride,
            width,
            height,
            active,
            pass,
            pre_exposure: if let Some(value) = desc["PreExposure"].as_f64() {
                Some(value as f32)
            } else if slices > 1 || post_divisor(name).is_some() {
                self.resources
                    .iter()
                    .find(|r| r["Name"] == "PreviousEyeAdaptationBuffer")
                    .and_then(|r| r["Metering"]["Exposure"].as_f64())
                    .map(|v| v as f32)
                    .or(self.pre_exposure)
            } else {
                self.pre_exposure
            },
        }))
    }
}

/// Decode material base color into scene-linear space before comparison.
fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

impl Surface {
    /// Decode both hit and miss distances, including the negative zero hit marker.
    fn native_trace_channel(&mut self, key: &str) -> Outcome<()> {
        let pixels = self
            .width
            .checked_mul(self.height)
            .ok_or("Native ray extent overflow")?;
        let samples = self
            .bytes
            .as_chunks::<2>()
            .0
            .get(..pixels)
            .ok_or("Short native trace plane")?;
        if key.ends_with("Mask") {
            self.bytes = samples
                .iter()
                .map(|sample| if sample[1] & 0x80 != 0 { 255 } else { 0 })
                .collect();
            self.format = "PF_R8".into();
            self.stride = 1;
        } else {
            for pair in self.bytes.as_chunks_mut::<2>().0.iter_mut().take(pixels) {
                pair[1] &= 0x7f;
            }
        }
        Ok(())
    }

    /// Split the structured ray planes without including tile queues or residency feedback.
    fn packed_trace_channel(&mut self, key: &str) -> Outcome<()> {
        let pixels = self
            .width
            .checked_mul(self.height)
            .ok_or("Packed ray extent overflow")?;
        let plane = pixels.checked_mul(8).ok_or("Packed ray plane overflow")?;
        let (colors, remaining) = self
            .bytes
            .split_at_checked(plane)
            .ok_or("Short reflection colors")?;
        let (_, remaining) = remaining
            .split_at_checked(plane)
            .ok_or("Short reflection directions")?;
        let distances = remaining
            .get(..plane)
            .ok_or("Short reflection distances")?
            .as_chunks::<8>()
            .0;
        let valid: Vec<bool> = distances
            .iter()
            .map(|p| f32::from_le_bytes([p[4], p[5], p[6], p[7]]) > 0.)
            .collect();
        let mask = key.ends_with("Mask");
        let bytes = if mask {
            let bit = if key == "ReflectionScreenMask" { 1 } else { 2 };
            colors
                .as_chunks::<8>()
                .0
                .iter()
                .map(|p| if p[6] & bit != 0 { 255 } else { 0 })
                .collect()
        } else if key == "ReflectionTraceDepth" {
            distances
                .iter()
                .flat_map(|p| [p[4], p[5], p[6], p[7]])
                .collect()
        } else {
            distances
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], p[3]])
                .collect()
        };
        if key == "ReflectionWorldMask" {
            let sampled = colors
                .as_chunks::<8>()
                .0
                .iter()
                .zip(&valid)
                .filter(|(p, active)| **active && p[6] & 4 != 0)
                .count();
            let hits = colors
                .as_chunks::<8>()
                .0
                .iter()
                .zip(&valid)
                .filter(|(p, active)| **active && p[6] & 2 != 0)
                .count();
            eprintln!("ReflectionWorldMask accepted_scene_history={sampled} total_hits={hits}");
        }
        if key != "ReflectionTraceDepth" {
            self.valid_trace = Some(valid);
        }
        self.bytes = bytes;
        self.format = if mask { "PF_R8" } else { "PF_R32_FLOAT" }.into();
        self.stride = if mask { 1 } else { 4 };
        Ok(())
    }

    /// Map pixel centers to a shared view when the primary and full-resolution targets differ.
    fn sample(&self, x: usize, y: usize, size: [usize; 2]) -> Outcome<[f32; 4]> {
        self.sample_covered(x, y, size)
            .map_err(|e| format!("Read required {} sample: {e}", self.format))?
            .ok_or_else(|| format!("Unwritten {} sample at {x},{y}", self.format))
    }

    /// Keep unwritten texels distinct from valid samples in normalized and HDR formats.
    fn sample_covered(&self, x: usize, y: usize, size: [usize; 2]) -> Outcome<Option<[f32; 4]>> {
        let sx = (2 * x + 1) * self.active[0] / (2 * size[0]);
        let sy = (2 * y + 1) * self.active[1] / (2 * size[1]);
        let index = sy * self.width + sx;
        if let Some(mask) = &self.valid_trace {
            let written = mask
                .get(index)
                .ok_or_else(|| format!("Missing coverage at {sx},{sy}"))?;
            if !written {
                return Ok(None);
            }
        }
        let start = index * self.stride;
        dump_gpu::pixel(&self.format, &self.bytes[start..])
            .map(Some)
            .ok_or_else(|| format!("Invalid {} pixel at {sx},{sy}", self.format))
    }
}

/// Preserve signed normals and scene-referred radiance when reporting lighting errors.
fn physical(name: &str, value: f32, scale: f32) -> f64 {
    f64::from(match name {
        "GBufferC"
        | "SlateOutputTexture"
        | "Tonemap"
        | "FXAA"
        | "Composite.Primitives"
        | "ViewFamilyTexture" => linear(value),
        "GBufferA" => value * 2. - 1.,
        _ => value / scale,
    })
}

/// Identify outputs stored relative to the camera's current pre-exposure.
fn radiance(name: &str) -> bool {
    post_divisor(name).is_some()
        || matches!(
            name,
            "RadianceCache"
                | "RadianceCacheSource"
                | "TempRadianceProbeAtlas"
                | "DiffuseIndirect"
                | "RoughSpecularIndirect"
                | "TemporalDiffuseIndirect"
                | "TemporalRoughSpecularIndirect"
                | "DiffuseIndirectHistory"
                | "RoughSpecularIndirectHistory"
                | "ReflectionWorld"
                | "ReflectionResolve"
                | "ReflectionSpatial"
                | "ReflectionTemporal"
                | "ReflectionScreen"
                | "ScreenProbeRadianceSHAmbient"
                | "ScreenProbeRadianceSHDirectional"
                | "ScreenProbeTraceAtlas"
                | "ScreenProbeScreenRadiance"
                | "ScreenProbeRadianceAtlas"
                | "SpatialFilter0Atlas"
                | "SpatialFilter1Atlas"
                | "ScreenProbeFilteredRadiance"
                | "PostProcessing.SceneColor.HalfRes"
                | "SceneColor"
                | "SceneColorBeforeFog"
                | "SceneColorAfterFog"
                | "FogContribution"
                | "PreviousSceneColor"
                | "Emissive"
                | "VolumetricFog.LightScattering"
                | "VolumetricFog.IntegratedLightScattering"
                | "DeferredLighting"
                | "DirectLighting"
        )
}

/// Report native-channel and linear errors with explicit sampling information.
fn measure(
    name: &str,
    left: &Surface,
    right: &Surface,
    output: Option<&Path>,
    attribution: Option<&mut regions::Attribution>,
) -> Outcome<()> {
    let [w, h] = left.active;
    let card_capture =
        card_capture_stride(name).is_some() || name == "Lumen.Radiosity.FilteredTraceRadianceAtlas";
    if card_capture && left.active != right.active {
        return Err(format!("Incompatible physical atlas extents for {name}"));
    }
    let mut sum = [0f64; 3];
    let mut means = [[0f64; 3]; 2];
    let mut regions = attribution
        .as_deref()
        .map(|source| source.regions(name, [w, h]));
    let mut peak = (0f64, 0usize, 0usize);
    let mut exact_pixels = 0u64;
    let mut errors = output.map(|_| vec![0_u8; w * h * 3]);
    let scales = if radiance(name) {
        match (left.pre_exposure, right.pre_exposure) {
            (Some(a), Some(b)) => [a, b],
            _ => {
                eprintln!("{name} missing pre-exposure metadata, comparing stored units");
                [1., 1.]
            }
        }
    } else {
        [1., 1.]
    };
    let mut squared = 0.;
    let mut bias = [0f64; 3];
    let mut linear_sum = 0.;
    let mut linear_squared = 0.;
    let mut count = 0u64;
    let hit_mask = matches!(
        name,
        "ReflectionScreenMask" | "ReflectionWorldMask" | "ScreenProbeScreenHit"
    );
    let mut outcomes = [0u64; 4];
    let reflection = matches!(
        name,
        "ReflectionTraceDepth"
            | "ReflectionWorld"
            | "ReflectionResolve"
            | "ReflectionScreen"
            | "ReflectionScreenMask"
            | "ReflectionWorldMask"
            | "ReflectionScreenDistance"
            | "ReflectionWorldDistance"
            | "ReflectionSpatial"
            | "ReflectionTemporal"
            | "ReflectionScreenRayData"
            | "ReflectionResolveDepth"
    );
    let valid = |surface: &Surface, rgb: [f32; 4]| {
        if name == "ReflectionScreenRayData" {
            return rgb[3] != 0.;
        }
        if name == "ReflectionTraceDepth" && rgb[0] <= 0. {
            return false;
        }
        if name == "ReflectionResolveDepth" && rgb[0] == 0. {
            return false;
        }
        if name == "ReflectionSpatial" && surface.format == "PF_FloatRGBA" && rgb[3] == 0. {
            return false;
        }
        rgb[..3] != [65504.; 3]
            && rgb[..3] != [65024., 65024., 64512.]
            && (!matches!(
                surface.format.as_str(),
                "ReflectionTrace" | "ReflectionHistory"
            ) || rgb[3] > 0.)
    };
    for y in 0..h {
        for x in 0..w {
            let Some(a) = left
                .sample_covered(x, y, [w, h])
                .map_err(|e| format!("Reference: {e}"))?
            else {
                continue;
            };
            let Some(b) = right
                .sample_covered(x, y, [w, h])
                .map_err(|e| format!("Candidate: {e}"))?
            else {
                continue;
            };
            if reflection && (!valid(left, a) || !valid(right, b)) {
                continue;
            }
            if hit_mask && (name != "ScreenProbeScreenHit" || (a[3] > 0. && b[3] > 0.)) {
                outcomes[2 * usize::from(a[0] > 0.) + usize::from(b[0] > 0.)] += 1;
            }
            if a[..3] == b[..3] {
                exact_pixels += 1;
            }
            let mut pair = [[0.; 3]; 2];
            for channel in 0..3 {
                let (l, r) = (a[channel], b[channel]);
                if !l.is_finite() || !r.is_finite() {
                    return Err(format!("{name} non-finite at {x},{y}"));
                }
                let diff = f64::from(r) - f64::from(l);
                sum[channel] += diff.abs();
                bias[channel] += diff;
                squared += diff * diff;
                let reference = physical(name, l, scales[0]);
                let candidate = physical(name, r, scales[1]);
                pair[0][channel] = reference;
                pair[1][channel] = candidate;
                means[0][channel] += reference;
                means[1][channel] += candidate;
                let delta = candidate - reference;
                if delta.abs() > peak.0 {
                    peak = (delta.abs(), x, y);
                }
                if let Some(rgb) = errors.as_mut() {
                    rgb[(y * w + x) * 3 + channel] =
                        (delta.abs().min(1.).sqrt() * 255.).round() as u8;
                }
                linear_sum += delta.abs();
                linear_squared += delta * delta;
            }
            if let Some(stats) = regions.as_mut() {
                stats
                    .sample([x, y], pair)
                    .map_err(|e| format!("Attribute {name}: {e}"))?;
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err(format!("No shared valid pixels for {name}"));
    }
    if hit_mask {
        let [miss, extra, lost, hit] = outcomes;
        let shared = miss + extra + lost + hit;
        eprintln!(
            "{name} common_samples={shared} both_hit={hit} reference_only={lost} candidate_only={extra} both_miss={miss}"
        );
    }
    let n = count as f64 * 3.;
    let sampled = if left.active == right.active {
        "exact"
    } else {
        "nearest"
    };
    eprintln!(
        "{name} {} {}x{} -> {} {}x{} view {w}x{h} {sampled} valid={count} MAE={:.7} RMSE={:.7} linear_MAE={:.7} linear_RMSE={:.7} bias={:.6?} channel_MAE={:.6?}",
        left.pass,
        left.width,
        left.height,
        right.pass,
        right.width,
        right.height,
        sum.iter().sum::<f64>() / n,
        (squared / n).sqrt(),
        linear_sum / n,
        (linear_squared / n).sqrt(),
        bias.map(|v| v / count as f64),
        sum.map(|v| v / count as f64)
    );
    let [reference, candidate] = means.map(|v| v.map(|a| a / count as f64));
    eprintln!(
        "{name} linear_mean={reference:.7?} -> {candidate:.7?} peak={:.7} at {},{} exact_rgb={exact_pixels}/{count}",
        peak.0, peak.1, peak.2
    );
    if matches!(
        name,
        "SceneColor"
            | "SceneColorBeforeFog"
            | "Tonemap"
            | "ReflectionSpatial"
            | "RadianceCacheSource"
            | "TempRadianceProbeAtlas"
            | "TemporalDiffuseIndirect"
    ) {
        let ratios: [Option<f64>; 3] =
            std::array::from_fn(|i| (reference[i] != 0.).then(|| candidate[i] / reference[i]));
        let formatted =
            ratios.map(|value| value.map_or_else(|| "undefined".to_owned(), |v| format!("{v:.6}")));
        eprintln!("{name} candidate/reference RGB=[{}]", formatted.join(", "));
    }
    if let (Some(root), Some(preview)) = (output, errors) {
        if !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
        {
            return Err(format!("Invalid output label {name}"));
        }
        let path = root.join(format!("{name}.png"));
        dump_gpu::preview(&path, [w as u32, h as u32], &preview)
            .map_err(|e| format!("Write {name} difference image: {e}"))?;
    }
    if let (Some(a), Some(b)) = (left.eye, right.eye) {
        for (label, x, y) in [
            ("Adapted", a.exposure, b.exposure),
            ("Target", a.target, b.target),
            ("AverageSceneLuminance", a.luminance, b.luminance),
            ("Compensation", a.compensation, b.compensation),
            ("LocalExposure", a.local_exposure, b.local_exposure),
        ] {
            let stops = if x > 0. && y > 0. {
                format!("{:+.6}", (y / x).log2())
            } else {
                "undefined".to_string()
            };
            eprintln!(
                "EyeAdaptation.{label} {x:.8} -> {y:.8} delta={:+.8} stops={stops}",
                y - x
            );
        }
    }
    if name == "EyeAdaptation" {
        eprintln!(
            "Exposure multiplier {:?} -> {:?}",
            left.sample(0, 0, [1, 1])
                .map_err(|e| format!("Reference exposure: {e}"))?[0],
            right
                .sample(0, 0, [1, 1])
                .map_err(|e| format!("Candidate exposure: {e}"))?[0]
        );
    }
    let encoded = matches!(
        name,
        "SlateOutputTexture" | "Tonemap" | "FXAA" | "Composite.Primitives" | "ViewFamilyTexture"
    )
    .then(|| {
        (
            255. * sum.iter().sum::<f64>() / n,
            255. * (squared / n).sqrt(),
        )
    });
    if let Some((mae, rmse)) = encoded {
        eprintln!("{name} sRGB8_MAE={mae:.6} sRGB8_RMSE={rmse:.6}");
    }
    if let Some(stats) = regions {
        let source = attribution.as_deref().ok_or("Missing attribution labels")?;
        let mut result = stats.report(name, source);
        if let Some((mae, rmse)) = encoded {
            result["sRGB8"] = serde_json::json!({"MAE":mae,"RMSE":rmse});
        }
        if let Some(report) = attribution {
            report.resources.push(result);
        }
    }
    Ok(())
}

/// Compare the intersection of named outputs and identify unavailable stages explicitly.
pub(super) fn compare(args: &[String]) -> Outcome<()> {
    let left = Frame::open(&args[0]).map_err(|e| format!("Reference frame: {e}"))?;
    let right = Frame::open(&args[1]).map_err(|e| format!("Candidate frame: {e}"))?;
    let (args, output) = match args {
        [inputs @ .., flag, dir] if flag == "--output" => {
            let root = Path::new(dir);
            fs::create_dir_all(root)
                .map_err(|e| format!("Create comparison directory {dir}: {e}"))?;
            (inputs, Some(root))
        }
        _ => (args, None),
    };
    let (args, mut viewport) = match args {
        [inputs @ .., flag, rect] if flag == "--viewport" && inputs.len() >= 2 => {
            let crop = regions::Viewport::parse(rect)
                .map_err(|e| format!("Parse comparison viewport: {e}"))?;
            (inputs, Some(crop))
        }
        _ => (args, None),
    };
    eprintln!(
        "View pre-exposure {:?} -> {:?} (stored radiance)",
        left.pre_exposure, right.pre_exposure
    );
    for (label, frame) in [("reference", &left), ("candidate", &right)] {
        if args.len() == 2
            || args
                .get(2)
                .is_some_and(|name| hierarchy_mip(name).is_some())
        {
            hzb::report(frame, label).map_err(|e| format!("Replay {label} depth pyramid: {e}"))?;
        }
        cache::report(frame, label).map_err(|e| format!("Read {label} radiance schedule: {e}"))?;
        if let Some(meter) = frame
            .resources
            .iter()
            .find(|r| r["Name"] == "PreviousEyeAdaptationBuffer")
            .and_then(|r| r["Metering"]["Exposure"].as_f64())
        {
            eprintln!("{label} lighting pre-exposure {meter:.7}");
        }
    }
    let mut attribution = output
        .map(|_| regions::Attribution::open(&right))
        .transpose()
        .map_err(|e| format!("Load visibility: {e}"))?;
    let mut cache_rays = output.map(|_| cache_rays::CacheRays::default());
    let mut compared = 0;
    let cards = if args.get(2).is_none_or(|name| {
        card_capture_stride(name).is_some()
            || FSurfaceCorrespondence::is_layer(semantic(name))
            || name == "Lumen.DirectLighting.ShadowMaskTiles"
    }) {
        FSurfaceCorrespondence::build(&left, &right)
            .map_err(|e| format!("Match surface cache projections: {e}"))?
    } else {
        None
    };
    let history = if cards.is_some() {
        FCardHistory::open(&left, &right)
            .map_err(|e| format!("Read surface cache histories: {e}"))?
    } else {
        None
    };
    let mut comparison = FCardComparison {
        reference: &left,
        candidate: &right,
        history,
        output,
        layers: Vec::new(),
    };
    let captures = cards
        .as_ref()
        .filter(|_| args.get(2).is_none_or(|n| card_capture_stride(n).is_some()))
        .map(|layout| layout.capture_layout(&left, &right))
        .transpose()
        .map_err(|e| format!("Match transient captures: {e}"))?;
    if (args.len() == 2
        || args
            .get(2)
            .is_some_and(|name| name == "Lumen.DirectLighting.ShadowMaskTiles"))
        && let Some(layout) = &cards
        && FCardVisibility::compare(&left, &right, layout)
            .map_err(|e| format!("Compare direct lighting queues: {e}"))?
    {
        compared += 1;
    }
    let names = if let Some(one) = args.get(2) {
        vec![semantic(one)]
    } else {
        right
            .resources
            .iter()
            .filter_map(|d| d["Name"].as_str().map(semantic))
            .flat_map(|n| {
                std::iter::once(n)
                    .chain((n == "SceneColorAfterFog").then_some("FogContribution"))
                    .chain((n == "ReflectionScreen").then_some("ReflectionScreenMask"))
                    .chain((n == "ReflectionScreen").then_some("ReflectionTraceDepth"))
                    .chain((n == "ReflectionScreen").then_some("ReflectionScreenDistance"))
                    .chain((n == "ReflectionWorld").then_some("ReflectionWorldMask"))
                    .chain((n == "ReflectionWorld").then_some("ReflectionWorldDistance"))
            })
            .collect()
    };
    for name in names {
        if name.starts_with("Lumen.DirectLighting.")
            && name != "Lumen.DirectLighting.TileShadowDownsampleFactorAtlas"
        {
            continue;
        }
        if matches!(
            name,
            "ProbeTraceData"
                | "ResidentProbeData"
                | "RetainedRadianceProbes"
                | "ProbeLastUsedFrame"
                | "ProbeLastTracedFrame"
                | "ProbeTraceCost"
                | "PriorityHistogram"
                | "MaxUpdateBucket"
        ) {
            continue;
        }
        if FSurfaceCorrespondence::is_layer(name) && cards.is_none() {
            eprintln!("{name} missing card mappings, skipping physical atlas comparison");
            continue;
        }
        let Some(mut a) = left
            .surface(name)
            .map_err(|e| format!("Reference {name}: {e}"))?
        else {
            eprintln!("{name} missing compatible reference output");
            continue;
        };
        let Some(mut b) = right
            .surface(name)
            .map_err(|e| format!("Candidate {name}: {e}"))?
        else {
            eprintln!("{name} missing compatible candidate output");
            continue;
        };
        if let Some(layout) = &captures
            && card_capture_stride(name).is_some()
        {
            if layout
                .compare_layer(name, &a, &b, &mut comparison)
                .map_err(|e| format!("Compare captured {name}: {e}"))?
            {
                compared += 1;
            }
            continue;
        }
        if let Some(layout) = &cards
            && FSurfaceCorrespondence::is_layer(name)
        {
            if layout
                .compare_layer(name, &a, &b, &mut comparison)
                .map_err(|e| format!("Compare aligned {name}: {e}"))?
            {
                compared += 1;
            }
            continue;
        }
        if matches!(
            name,
            "RayInfosForTracing"
                | "LightingProbabilityDensityFunction"
                | "ScreenProbeMoving"
                | "ScreenProbeDisocclusion"
                | "ScreenProbeTranslatedWorldPosition"
                | "ScreenProbeSceneDepth"
                | "ScreenProbeWorldNormal"
                | "BRDFProbabilityDensityFunctionSH"
                | "ScreenProbeHitDistance"
                | "ScreenProbeScreenHit"
                | "ScreenProbeRadianceSHAmbient"
                | "ScreenProbeRadianceSHDirectional"
                | "ScreenProbeTraceAtlas"
                | "ScreenProbeScreenRadiance"
                | "ScreenProbeRadianceAtlas"
                | "SpatialFilter0Atlas"
                | "SpatialFilter1Atlas"
                | "ScreenProbeFilteredRadiance"
        ) {
            if a.width != b.width || a.height < b.height {
                eprintln!(
                    "{name} incompatible probe grids {:?} and {:?}",
                    a.active, b.active
                );
                continue;
            }
            // Adaptive indices are allocation-specific and cannot be compared as uniform receivers.
            a.active = b.active;
        }
        if matches!(
            name,
            "RayInfosForTracing"
                | "ScreenProbeTraceAtlas"
                | "ScreenProbeScreenRadiance"
                | "ScreenProbeScreenHit"
        ) {
            let Some((info, _, _)) = right.locate("RayInfosForTracing") else {
                continue;
            };
            let Some(side) = info["ProbeDirectionWidth"].as_u64() else {
                continue;
            };
            probes::align(&left, &mut a, side as usize, name)
                .map_err(|e| format!("Orient reference directions: {e}"))?;
            probes::align(&right, &mut b, side as usize, name)
                .map_err(|e| format!("Orient candidate directions: {e}"))?;
        }
        if matches!(
            name,
            "RadianceCache"
                | "RadianceCacheSource"
                | "DepthProbeAtlasTexture"
                | "TempRadianceProbeAtlas"
        ) && !cache::align(&left, &right, &mut a, &mut b, name, cache_rays.as_mut())
            .map_err(|e| format!("Match {name} by probe center: {e}"))?
        {
            continue;
        }
        if name == "MarkedRadianceProbes" {
            marks::compare(&a, &b).map_err(|e| format!("Compare cache occupancy: {e}"))?;
        }
        if name == "AdaptiveScreenProbeData" && a.active == b.active {
            probes::compare_placement(&a, &b);
        }
        if name == "ScreenProbeTranslatedWorldPosition" {
            for (label, frame, positions) in [("reference", &left, &a), ("candidate", &right, &b)] {
                probes::projection(frame, positions, label)
                    .map_err(|e| format!("Recover {label} projection: {e}"))?;
            }
        }
        if name == "ScreenProbeWorldNormal" {
            probes::receivers(&left, &right, &a, &b)
                .map_err(|e| format!("Compare probe receivers: {e}"))?;
        }
        if let ("SceneDepth", Some(dir), Some(report)) = (name, output, attribution.as_ref()) {
            nanite::compare(&left, &a, &b, report.ids.as_ref(), dir)
                .map_err(|e| format!("Compare Nanite depth: {e}"))?;
        }
        if name == "SlateOutputTexture"
            && let Some(crop) = viewport.take()
        {
            let result = crop
                .compare(&a, &b)
                .map_err(|e| format!("Compare viewport: {e}"))?;
            if let Some(report) = attribution.as_mut() {
                report.viewport = Some(result);
            }
        }
        measure(name, &a, &b, output, attribution.as_mut())
            .map_err(|e| format!("Compare {name}: {e}"))?;
        if let (Some(dir), "ScreenProbeRadianceSHAmbient") = (output, name) {
            for (label, frame, ambient) in [("reference", &left, &a), ("candidate", &right, &b)] {
                probes::replay(frame, ambient, dir, label)
                    .map_err(|e| format!("Replay {label} probe projection: {e}"))?;
            }
        }
        if name == "Histogram" {
            histogram::compare(&left, &right, &a, &b, output)
                .map_err(|e| format!("Compare histogram distributions: {e}"))?;
        }
        compared += 1;
    }
    if let (Some(dir), Some(rays)) = (output, cache_rays) {
        rays.save(dir)
            .map_err(|e| format!("Report radiance cache visibility: {e}"))?;
    }
    if viewport.is_some() {
        return Err("Viewport requires SlateOutputTexture in both frames".into());
    }
    if compared == 0 {
        return Err("No comparable GPU resource versions".into());
    }
    if let (Some(path), Some(mut report)) = (output, attribution) {
        report.card_layers = comparison.layers;
        report
            .save(path)
            .map_err(|e| format!("Publish comparison: {e}"))?;
    }
    eprintln!("Compared {compared} GPU resources");
    Ok(())
}
