use super::{Frame, Outcome, Surface, Value, parameters, read_stream};
use std::{collections::BTreeMap, fs};

struct Uniforms {
    offsets: BTreeMap<String, usize>,
    data: Vec<u8>,
}

impl Uniforms {
    /// Read only scalar and vector fields from the two nested RDG parameter blocks.
    fn read(frame: &Frame, pass: &Value) -> Outcome<Self> {
        let id = parameters::token(pass, "Parameters")
            .map_err(|e| format!("Locate cache uniforms: {e}"))?;
        let path = frame.folder.join("Structures").join(format!("{id}.bin"));
        let data = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let mut offsets = BTreeMap::new();
        let layout = parameters::token(pass, "ParametersMetadata")
            .map_err(|e| format!("Locate cache layout: {e}"))?;
        let fields =
            Self::members(frame, layout).map_err(|e| format!("Load mark parameters: {e}"))?;
        for block in fields.iter().filter(|v| {
            matches!(
                v["Name"].as_str(),
                Some("ScreenProbeParameters" | "RadianceCacheMarkParameters")
            )
        }) {
            let id = parameters::token(block, "StructMetadata")
                .map_err(|e| format!("Locate mark block: {e}"))?;
            let base = block["Offset"]
                .as_u64()
                .ok_or("Missing mark block offset")?;
            for field in
                Self::members(frame, id).map_err(|e| format!("Read mark block {id}: {e}"))?
            {
                let name = field["Name"].as_str().ok_or("Unnamed placement uniform")?;
                let offset = field["Offset"]
                    .as_u64()
                    .and_then(|offset| base.checked_add(offset))
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or_else(|| format!("Invalid offset of {name}"))?;
                offsets.insert(name.to_owned(), offset);
            }
        }
        Ok(Self { offsets, data })
    }

    /// Decode a capture-local layout using the validated shader metadata token.
    fn members(frame: &Frame, id: &str) -> Outcome<Vec<Value>> {
        let path = frame
            .folder
            .join("StructuresMetadata")
            .join(format!("{id}.json"));
        let metadata = read_stream(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        metadata
            .into_iter()
            .find_map(|mut m| match m["Members"].take() {
                Value::Array(v) => Some(v),
                _ => None,
            })
            .ok_or_else(|| format!("Missing members in {}", path.display()))
    }

    /// Fetch one word without assuming the host alignment of a nested field.
    fn word(&self, name: &str, index: usize) -> Outcome<u32> {
        let value = self
            .offsets
            .get(name)
            .and_then(|base| base.checked_add(index * 4))
            .and_then(|at| self.data.get(at..))
            .and_then(|v| v.first_chunk::<4>())
            .ok_or_else(|| format!("Missing {name}[{index}] in cache uniforms"))?;
        Ok(u32::from_le_bytes(*value))
    }
}

struct Grid {
    side: usize,
    layers: Vec<[f32; 4]>,
}

impl Grid {
    /// Recover translated clipmap corners and cell widths from the producer dispatch.
    fn read(uniforms: &Uniforms) -> Outcome<Self> {
        let side = uniforms
            .word("RadianceProbeClipmapResolutionForMark", 0)
            .map_err(|e| format!("Read lattice resolution: {e}"))? as usize;
        let count = uniforms
            .word("NumRadianceProbeClipmapsForMark", 0)
            .map_err(|e| format!("Read clipmap count: {e}"))? as usize;
        let mut layers = Vec::new();
        if !(2..=256).contains(&side) || !(1..=8).contains(&count) {
            return Err(format!("Invalid clipmap dimensions {side} x {count}"));
        }
        for i in 0..count {
            let mut layer = [0.; 4];
            for (k, v) in layer.iter_mut().enumerate() {
                *v = f32::from_bits(
                    uniforms
                        .word("ClipmapCornerTWSAndCellSizeForMark", 4 * i + k)
                        .map_err(|e| format!("Read clipmap {i}: {e}"))?,
                );
            }
            if !layer.iter().all(|v| v.is_finite()) || layer[3] <= 0. {
                return Err(format!("Invalid clipmap {i}: {layer:?}"));
            }
            layers.push(layer);
        }
        Ok(Self { side, layers })
    }

    /// Mark eight trilinear corners in the first layer containing the whole footprint.
    fn mark(&self, position: [f32; 4], mask: &mut [u8]) {
        let width = self.side * self.layers.len();
        for (layer, origin) in self.layers.iter().enumerate() {
            let local: [f32; 3] =
                std::array::from_fn(|i| (position[i] - origin[i]) / origin[3] - 0.5);
            if !local.iter().all(|&v| v > 0. && v < (self.side - 1) as f32) {
                continue;
            }
            let [x, y, z] = local.map(|v| v as usize);
            let start = layer * self.side + x + width * (y + self.side * z);
            for dy in [0, width] {
                for dz in [0, width * self.side] {
                    mask[start + dy + dz..start + dy + dz + 2].fill(255);
                }
            }
            break;
        }
    }

    /// Unfold z slices vertically while retaining UE's horizontal clipmap order.
    fn surface(&self, pass: String, bytes: Vec<u8>) -> Surface {
        let width = self.side * self.layers.len();
        let height = self.side * self.side;
        Surface {
            width,
            height,
            active: [width, height],
            bytes,
            format: "PF_G8".into(),
            stride: 1,
            pre_exposure: None,
            eye: None,
            valid_trace: None,
            pass,
        }
    }
}

/// Replay the native screen-probe mark pass when RDG omitted the 3D UAV readback.
pub(super) fn replay(frame: &Frame) -> Outcome<Option<Surface>> {
    let Some(pass) = frame.passes.iter().find(|v| {
        v["EventName"]
            .as_str()
            .is_some_and(|s| s.starts_with("MarkRadianceProbes(ScreenProbes)"))
    }) else {
        return Ok(None);
    };
    let Some(positions) = frame
        .surface("ScreenProbeTranslatedWorldPosition")
        .map_err(|e| format!("Load mark positions: {e}"))?
    else {
        return Ok(None);
    };
    let Some(depth) = frame
        .surface("ScreenProbeSceneDepth")
        .map_err(|e| format!("Load mark depth: {e}"))?
    else {
        return Ok(None);
    };
    let params =
        Uniforms::read(frame, pass).map_err(|e| format!("Read placement uniforms: {e}"))?;
    let grid = Grid::read(&params).map_err(|e| format!("Resolve radiance clipmaps: {e}"))?;
    let uniform = params
        .word("NumUniformScreenProbes", 0)
        .map_err(|e| format!("Read uniform count: {e}"))? as usize;
    let limit = params
        .word("MaxNumAdaptiveProbes", 0)
        .map_err(|e| format!("Read adaptive limit: {e}"))? as usize;
    let adaptive = if limit == 0 {
        0
    } else {
        let Some(count) = frame
            .surface("NumAdaptiveScreenProbes")
            .map_err(|e| format!("Read active probe count: {e}"))?
        else {
            return Ok(None);
        };
        count
            .sample(0, 0, [1, 1])
            .map_err(|e| format!("Decode probe allocator: {e}"))?[0] as usize
    };
    let width = params
        .word("ScreenProbeAtlasViewSize", 0)
        .map_err(|e| format!("Read atlas width: {e}"))? as usize;
    let n = uniform
        .checked_add(limit.min(adaptive))
        .ok_or("Screen probe count overflow")?;
    if width == 0
        || [&positions, &depth]
            .iter()
            .any(|f| width > f.active[0] || n.div_ceil(width) > f.active[1])
    {
        return Err(format!(
            "Invalid screen probe atlas for {n} receivers at width {width}"
        ));
    }
    let mut mask = vec![0; grid.side.pow(3) * grid.layers.len()];
    for i in 0..n {
        let (x, y) = (i % width, i / width);
        if depth
            .sample(x, y, depth.active)
            .map_err(|e| format!("Sample depth {i}: {e}"))?[0]
            .abs()
            > 0.
        {
            let p = positions
                .sample(x, y, positions.active)
                .map_err(|e| format!("Sample position {i}: {e}"))?;
            grid.mark(p, &mut mask);
        }
    }
    Ok(Some(grid.surface("ReplayMarkRadianceProbes".into(), mask)))
}

/// Report overlap without including unrequested cells in the match count.
pub(super) fn compare(a: &Surface, b: &Surface) -> Outcome<()> {
    if a.active != b.active || a.stride != 1 || b.stride != 1 {
        return Err(format!(
            "Mismatched mark volumes {:?} -> {:?}",
            a.active, b.active
        ));
    }
    let (mut common, mut missing, mut extra) = (0, 0, 0);
    for (&x, &y) in a.bytes.iter().zip(&b.bytes) {
        match (x != 0, y != 0) {
            (true, true) => common += 1,
            (true, false) => missing += 1,
            (false, true) => extra += 1,
            _ => {}
        }
    }
    eprintln!(
        "Radiance marks reference={} candidate={} common={common} missing={missing} extra={extra}",
        common + missing,
        common + extra
    );
    Ok(())
}
