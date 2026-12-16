use super::{Frame, Outcome, Surface, Value, read_stream};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default)]
struct Region {
    count: u64,
    sum: [[f64; 3]; 2],
    absolute: [f64; 3],
    squared: [f64; 3],
    min: [usize; 2],
    max: [usize; 2],
    peak: f64,
    peak_xy: [usize; 2],
}

impl Region {
    /// Accumulate both linear signals over the same valid footprint.
    fn add(&mut self, xy: [usize; 2], samples: [[f64; 3]; 2]) {
        if self.count == 0 {
            self.min = xy;
        }
        self.count += 1;
        for (axis, v) in xy.into_iter().enumerate() {
            self.min[axis] = self.min[axis].min(v);
            self.max[axis] = self.max[axis].max(v);
        }
        for c in 0..3 {
            let error = (samples[0][c] - samples[1][c]).abs();
            self.absolute[c] += error;
            self.squared[c] += error * error;
            self.sum[0][c] += samples[0][c];
            self.sum[1][c] += samples[1][c];
            if error > self.peak {
                self.peak = error;
                self.peak_xy = xy;
            }
        }
    }

    /// Rank regions by their contribution to whole-frame error.
    fn error(&self) -> f64 {
        self.absolute.iter().sum()
    }

    /// Describe the selected samples in reference view coordinates.
    fn summary(&self) -> Value {
        let count = self.count as f64;
        let [a, b] = self.sum.map(|row| row.map(|v| v / count));
        let bias: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
        json!({
            "Pixels":self.count,"Min":self.min,"MaxInclusive":self.max,
            "Reference":a,"Candidate":b,"Bias":bias,
            "ChannelMAE":self.absolute.map(|v|v/count),
            "MAE":self.error()/(3.*count),
            "RMSE":(self.squared.iter().sum::<f64>()/(3.*count)).sqrt(),
            "Peak":self.peak,"PeakAt":self.peak_xy
        })
    }
}

pub(super) struct Attribution {
    pub(super) ids: Option<Surface>,
    labels: BTreeMap<u32, Value>,
    pub resources: Vec<Value>,
}

impl Attribution {
    /// Associate a candidate primitive ID with the exact draw order of the captured view.
    pub fn open(frame: &Frame) -> Outcome<Self> {
        let ids = frame
            .surface("PrimitiveId")
            .map_err(|e| format!("Read primitive visibility: {e}"))?;
        let path = frame.folder.join("Base/Primitives.json");
        let mut labels = BTreeMap::new();
        if path.is_file() {
            for record in read_stream(&path).map_err(|e| format!("Read draw labels: {e}"))? {
                let id = record["PrimitiveId"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or("Invalid PrimitiveId in visibility manifest")?;
                if labels.insert(id, record).is_some() {
                    return Err(format!("Duplicate primitive label {id}"));
                }
            }
        }
        Ok(Self {
            ids,
            labels,
            resources: Vec::new(),
        })
    }

    /// Exclude shadow atlases, full-window overlays and unrelated LUT coordinates.
    pub fn regions(&self, name: &str, extent: [usize; 2]) -> Regions<'_> {
        let ids = self.ids.as_ref().filter(|s| {
            s.active == extent
                && matches!(
                    name,
                    "GBufferA"
                        | "GBufferB"
                        | "GBufferC"
                        | "GBufferD"
                        | "SceneDepth"
                        | "SceneColor"
                        | "DiffuseIndirect"
                        | "RoughSpecularIndirect"
                        | "TemporalDiffuseIndirect"
                        | "TemporalRoughSpecularIndirect"
                        | "DiffuseIndirectHistory"
                        | "RoughSpecularIndirectHistory"
                        | "LightIsMoving"
                        | "FastUpdateMode_NumFramesAccumulated"
                        | "ScreenSpaceBentNormal"
                        | "ReflectionWorld"
                        | "ReflectionResolve"
                        | "Tonemap"
                        | "FXAA"
                        | "Composite.Primitives"
                        | "Composite.AuthoringOverlay"
                        | "Emissive"
                        | "DeferredLighting"
                )
        });
        Regions {
            ids,
            tiles: BTreeMap::new(),
            draws: BTreeMap::new(),
            total: Region::default(),
        }
    }

    /// Save the ordered comparison report with relative image paths.
    pub fn save(&self, path: &Path) -> Outcome<()> {
        let report = json!({"Units":"linear","RegionMask":"candidate","TileSize":64,"Resources":self.resources});
        let bytes = serde_json::to_vec(&report)
            .map_err(|e| format!("Encode comparison statistics: {e}"))?;
        fs::write(path.join("Comparison.json"), bytes)
            .map_err(|e| format!("Save {}: {e}", path.display()))
    }
}

pub(super) struct Regions<'a> {
    ids: Option<&'a Surface>,
    total: Region,
    tiles: BTreeMap<[usize; 2], Region>,
    draws: BTreeMap<u32, Region>,
}

/// Validate a floating-point draw identifier before grouping samples.
pub(super) fn primitive(ids: &Surface, x: usize, y: usize) -> Outcome<u32> {
    let value = ids
        .sample(x, y, ids.active)
        .map_err(|e| format!("Sample primitive id: {e}"))?[0];
    if !value.is_finite() || value.fract() != 0. || !(0.0..=16777216.).contains(&value) {
        return Err(format!("Invalid primitive id {value} at {x},{y}"));
    }
    Ok(value as u32)
}

impl Regions<'_> {
    /// Track spatial error without counting padding or invalid ray samples.
    pub fn sample(&mut self, xy: [usize; 2], pair: [[f64; 3]; 2]) -> Outcome<()> {
        self.total.add(xy, pair);
        self.tiles
            .entry(xy.map(|v| v / 64))
            .or_default()
            .add(xy, pair);
        if let Some(ids) = self.ids {
            let [x, y] = xy;
            let id = primitive(ids, x, y).map_err(|e| format!("Attribute sample: {e}"))?;
            self.draws.entry(id).or_default().add(xy, pair);
        }
        Ok(())
    }

    /// Sort errors independently for geometry and spatial tiles.
    pub fn report(self, name: &str, source: &Attribution) -> Value {
        let mut draws: Vec<_> = self.draws.into_iter().collect();
        let mut tiles: Vec<_> = self.tiles.into_iter().collect();
        draws.sort_by(|a, b| b.1.error().total_cmp(&a.1.error()));
        tiles.sort_by(|a, b| b.1.error().total_cmp(&a.1.error()));
        let contribution = |r: &Region| r.error() / self.total.error().max(f64::MIN_POSITIVE);
        let mut result = self.total.summary();
        result["Name"] = json!(name);
        result["Preview"] = json!(format!("{name}.png"));
        result["Primitives"] = Value::Array(
            draws
                .into_iter()
                .map(|(id, r)| {
                    let mut item = r.summary();
                    item["PrimitiveId"] = json!(id);
                    item["Share"] = json!(contribution(&r));
                    if let Some(record) = source.labels.get(&id) {
                        item["Actor"] = record["Actor"].clone();
                        item["Mesh"] = record["Mesh"].clone();
                    }
                    item
                })
                .collect(),
        );
        result["Tiles"] = Value::Array(
            tiles
                .into_iter()
                .map(|(tile, r)| {
                    let mut item = r.summary();
                    item["Tile"] = json!(tile);
                    item["Share"] = json!(contribution(&r));
                    item
                })
                .collect(),
        );
        result
    }
}
