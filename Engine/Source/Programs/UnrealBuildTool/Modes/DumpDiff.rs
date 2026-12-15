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
    fn compare(left: &Frame, right: &Frame) -> Outcome<bool> {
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
            let Some(y) = b.tiles.get(key) else {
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
    let dims = name.strip_prefix("Tonemap ")?.split_whitespace().next()?;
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
        let count = if desc["Format"] == "StructuredUint4" {
            rects.len()
        } else {
            self.passes
                .iter()
                .filter_map(|p| p["ParentEventScopes"].as_array())
                .flatten()
                .filter_map(Value::as_str)
                .filter_map(|label| label.strip_prefix("LumenSceneUpdate: "))
                .find_map(|s| s.split_once(" card captures").map(|v| v.0))
                .ok_or("Missing LumenSceneUpdate capture count")?
                .parse::<usize>()
                .map_err(|e| format!("Decode Lumen card count: {e}"))?
        };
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
            "ReflectionScreenMask" => Some("Lumen.Reflections.TraceHit"),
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
            if mip.is_none() && !screen && !spatial && !repaired && !blur && semantic(label) != name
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
            if !screen && !spatial && !gather && !bent && best.is_none() {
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
                if blur
                    && event.starts_with("GaussianBlur.")
                    && let Some(view) = self.view
                {
                    let divisor = post_divisor(name)?;
                    let [w, h] = view.map(|x| x.div_ceil(divisor));
                    if !event.starts_with(&format!("GaussianBlur.{label} {w}x{h} ")) {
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

    /// Extract the signed half hit flag or the explicit Rust trace acceptance bit.
    fn reflection_mask(&self) -> Outcome<Option<Surface>> {
        let key = "ReflectionScreenMask";
        let Some((desc, file, pass)) = self.locate(key).or_else(|| self.locate("ReflectionScreen"))
        else {
            return Ok(None);
        };
        let Some(mut field) = self
            .decode(key, desc, file, pass)
            .map_err(|e| format!("Decode reflection hit flags: {e}"))?
        else {
            return Ok(None);
        };
        let pixels = field
            .width
            .checked_mul(field.height)
            .ok_or("Reflection extent overflow")?;
        let mask = match field.format.as_str() {
            "PF_R16F" => field
                .bytes
                .as_chunks::<2>()
                .0
                .iter()
                .take(pixels)
                .map(|sample| if sample[1] & 128 != 0 { 255 } else { 0 })
                .collect(),
            "ReflectionTrace" => {
                let offset = pixels
                    .checked_mul(16)
                    .ok_or("Reflection trace offset overflow")?;
                let traces = field
                    .bytes
                    .get(offset..)
                    .ok_or("Missing reflection trace depth")?;
                if traces.len() < pixels * 8 {
                    return Err("Short reflection trace depth".into());
                }
                field.valid_trace = Some(
                    traces
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .take(pixels)
                        .map(|p| f32::from_le_bytes([p[4], p[5], p[6], p[7]]) > 0.)
                        .collect(),
                );
                field
                    .bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .take(pixels)
                    .map(|sample| if sample[6] & 1 != 0 { 255 } else { 0 })
                    .collect()
            }
            _ => return Ok(None),
        };
        field.bytes = mask;
        field.format = "PF_R8".into();
        field.stride = 1;
        Ok(Some(field))
    }

    /// Load a validated texture version, keeping allocation and view dimensions separate.
    fn surface(&self, name: &str) -> Outcome<Option<Surface>> {
        if name == "ReflectionScreenMask" {
            return self
                .reflection_mask()
                .map_err(|e| format!("Read {name}: {e}"));
        }
        let Some((desc, file, pass)) = self.locate(name) else {
            return if name == "MarkedRadianceProbes" {
                marks::replay(self).map_err(|e| format!("Reconstruct cache requests: {e}"))
            } else if name == "PreviousSceneColor" {
                self.previous_scene()
                    .map_err(|e| format!("Locate external scene history: {e}"))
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
                .reflection_mask()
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
        if name == "Lumen.Radiosity.FilteredTraceRadianceAtlas"
            && let Some(view) = field.as_mut()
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
            pre_exposure: if slices > 1 || post_divisor(name).is_some() {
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
    /// Map pixel centers to a shared view when the primary and full-resolution targets differ.
    fn sample(&self, x: usize, y: usize, size: [usize; 2]) -> Outcome<[f32; 4]> {
        let sx = (2 * x + 1) * self.active[0] / (2 * size[0]);
        let sy = (2 * y + 1) * self.active[1] / (2 * size[1]);
        let index = sy * self.width + sx;
        if self.valid_trace.as_ref().is_some_and(|mask| !mask[index]) {
            return Ok([65024., 65024., 64512., 0.]);
        }
        let start = index * self.stride;
        dump_gpu::pixel(&self.format, &self.bytes[start..])
            .ok_or_else(|| format!("Invalid {} pixel at {sx},{sy}", self.format))
    }
}

/// Preserve signed normals and scene-referred radiance when reporting lighting errors.
fn physical(name: &str, value: f32, scale: f32) -> f64 {
    f64::from(match name {
        "GBufferC" | "SlateOutputTexture" | "Tonemap" => linear(value),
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
    let hit_mask = matches!(name, "ReflectionScreenMask" | "ScreenProbeScreenHit");
    let mut outcomes = [0u64; 4];
    let reflection = matches!(
        name,
        "ReflectionWorld"
            | "ReflectionResolve"
            | "ReflectionScreen"
            | "ReflectionScreenMask"
            | "ReflectionSpatial"
            | "ReflectionTemporal"
            | "ReflectionScreenRayData"
            | "ReflectionResolveDepth"
    );
    let valid = |surface: &Surface, rgb: [f32; 4]| {
        if name == "ReflectionScreenRayData" {
            return rgb[3] != 0.;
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
            if card_capture
                && [left, right].iter().any(|s| {
                    s.valid_trace
                        .as_ref()
                        .is_some_and(|mask| !mask[y * s.width + x])
                })
            {
                continue;
            }
            let a = left
                .sample(x, y, [w, h])
                .map_err(|e| format!("Reference: {e}"))?;
            let b = right
                .sample(x, y, [w, h])
                .map_err(|e| format!("Candidate: {e}"))?;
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
    let encoded = matches!(name, "SlateOutputTexture" | "Tonemap").then(|| {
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
    if (args.len() == 2
        || args
            .get(2)
            .is_some_and(|name| name == "Lumen.DirectLighting.ShadowMaskTiles"))
        && FCardVisibility::compare(&left, &right)
            .map_err(|e| format!("Compare direct lighting queues: {e}"))?
    {
        compared += 1;
    }
    let names = if let Some(one) = args.get(2) {
        vec![one.as_str()]
    } else {
        right
            .resources
            .iter()
            .filter_map(|d| d["Name"].as_str().map(semantic))
            .flat_map(|n| {
                std::iter::once(n)
                    .chain((n == "ReflectionScreen").then_some("ReflectionScreenMask"))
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
        if matches!(
            name,
            "RayInfosForTracing"
                | "LightingProbabilityDensityFunction"
                | "ScreenProbeMoving"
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
            "RadianceCache" | "RadianceCacheSource" | "DepthProbeAtlasTexture"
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
    if compared == 0 {
        return Err("No comparable GPU resource versions".into());
    }
    if let (Some(path), Some(report)) = (output, attribution) {
        report
            .save(path)
            .map_err(|e| format!("Publish comparison: {e}"))?;
    }
    eprintln!("Compared {compared} GPU resources");
    Ok(())
}
