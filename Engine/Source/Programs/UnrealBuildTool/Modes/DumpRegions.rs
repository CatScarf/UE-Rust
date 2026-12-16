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
            "CandidateOverReference":std::array::from_fn::<_,3,_>(|i| (a[i]!=0.).then(||b[i]/a[i])),
            "ChannelMAE":self.absolute.map(|v|v/count),
            "MAE":self.error()/(3.*count),
            "RMSE":(self.squared.iter().sum::<f64>()/(3.*count)).sqrt(),
            "Peak":self.peak,"PeakAt":self.peak_xy
        })
    }
}

/// Keep window coordinates independent of the internal screen percentage.
#[derive(Clone, Copy)]
pub(super) struct Viewport {
    origin: [usize; 2],
    extent: [usize; 2],
}

impl Viewport {
    /// Parse a half-open crop without accepting truncated dimensions or signed coordinates.
    pub fn parse(specification: &str) -> Outcome<Self> {
        let mut values = specification.split(',');
        let mut next = |field: &str| {
            values
                .next()
                .ok_or_else(|| format!("Missing viewport {field}"))?
                .parse::<usize>()
                .map_err(|e| format!("Invalid viewport {field}: {e}"))
        };
        let origin = [next("left")?, next("top")?];
        let extent = [next("width")?, next("height")?];
        if extent.contains(&0) || values.next().is_some() {
            return Err(format!(
                "Expected X,Y,WIDTH,HEIGHT with positive dimensions, got {specification}"
            ));
        }
        Ok(Self { origin, extent })
    }

    /// Require unscaled pixel correspondence and complete coverage on both sides.
    pub fn compare(self, left: &Surface, right: &Surface) -> Outcome<Value> {
        let [x, y] = self.origin;
        let [w, h] = self.extent;
        let [width, height] = left.active;
        if left.active != right.active || x > width || y > height || w > width - x || h > height - y
        {
            return Err(format!(
                "Viewport {x},{y},{w},{h} incompatible with {:?} and {:?}",
                left.active, right.active
            ));
        }
        let mut total = Region::default();
        let mut exact = 0u64;
        let mut histogram = [0u64; 256];
        let mut tiles = BTreeMap::<[usize; 2], Region>::new();
        for row in y..y + h {
            for column in x..x + w {
                let xy = [column, row];
                let a =
                    Self::pixel(left, xy).map_err(|e| format!("Reference display pixel: {e}"))?;
                let b =
                    Self::pixel(right, xy).map_err(|e| format!("Candidate display pixel: {e}"))?;
                exact += u64::from(a == b);
                for (l, r) in a.into_iter().zip(b) {
                    histogram[l.abs_diff(r) as usize] += 1;
                }
                let pair = [a.map(f64::from), b.map(f64::from)];
                total.add(xy, pair);
                let tile = [(column - x) / 64, (row - y) / 64];
                tiles.entry(tile).or_default().add(xy, pair);
            }
        }
        let mut result = total.summary();
        result["Units"] = json!("sRGB8");
        result["ExactPixels"] = json!(exact);
        result["AbsoluteChannelErrorHistogram"] = json!(histogram.as_slice());
        result["Tiles"] = Self::rank_tiles(&total, tiles);
        let n = 3. * total.count as f64;
        let mae = total.error() / n;
        let rmse = (total.squared.iter().sum::<f64>() / n).sqrt();
        eprintln!(
            "SlateOutputTexture viewport={x},{y},{w},{h} sRGB8_MAE={mae:.6} sRGB8_RMSE={rmse:.6} exact_rgb={exact}/{}",
            total.count
        );
        Ok(result)
    }

    /// Convert display-encoded channels to their integer codes before subtraction.
    fn pixel(surface: &Surface, [x, y]: [usize; 2]) -> Outcome<[u8; 3]> {
        let sample = surface
            .sample_covered(x, y, surface.active)
            .map_err(|e| format!("Read {x},{y}: {e}"))?
            .ok_or_else(|| format!("Uncovered viewport pixel {x},{y}"))?;
        if !sample[..3].iter().all(|value| (0.0..=1.0).contains(value)) {
            return Err(format!("Invalid display RGB at {x},{y}"));
        }
        Ok(std::array::from_fn(|i| (sample[i] * 255.).round() as u8))
    }

    /// Rank display tiles by squared error to isolate outliers from uniform shifts.
    fn rank_tiles(total: &Region, tiles: BTreeMap<[usize; 2], Region>) -> Value {
        let absolute = total.error().max(f64::MIN_POSITIVE);
        let squared = total.squared.iter().sum::<f64>().max(f64::MIN_POSITIVE);
        let mut ordered: Vec<_> = tiles.into_iter().collect();
        ordered.sort_by(|a, b| {
            b.1.squared
                .iter()
                .sum::<f64>()
                .total_cmp(&a.1.squared.iter().sum::<f64>())
        });
        Value::Array(
            ordered
                .into_iter()
                .map(|(tile, region)| {
                    let mut item = region.summary();
                    item["Tile"] = json!(tile);
                    item["AbsoluteErrorShare"] = json!(region.error() / absolute);
                    item["SquaredErrorShare"] = json!(region.squared.iter().sum::<f64>() / squared);
                    item
                })
                .collect(),
        )
    }
}

pub(super) struct Attribution {
    pub viewport: Option<Value>,
    pub card_layers: Vec<Value>,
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
            viewport: None,
            card_layers: Vec::new(),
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
                        | "ReflectionTemporal"
                        | "ReflectionSpatial"
                        | "SceneColorBeforeFog"
                        | "SceneColorAfterFog"
                        | "DirectLighting"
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
        let report = json!({"Units":"linear","RegionMask":"candidate","TileSize":64,"Resources":self.resources,"Viewport":self.viewport,"CardLayers":self.card_layers});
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
