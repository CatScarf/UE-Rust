use super::{Frame, Outcome, Surface, cache};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

struct Visibility {
    words: Vec<[u32; 2]>,
    pitch: usize,
    source: String,
}

impl Visibility {
    /// Follow the exact depth resolve back to its last visibility writer.
    fn open(frame: &Frame, depth: &Surface) -> Outcome<Option<Self>> {
        let Some((_, version, event)) = frame.locate("SceneDepth") else {
            return Ok(None);
        };
        if !event.starts_with("Emit Scene Depth") {
            return Ok(None);
        }
        let Some((index, pass)) = frame.passes.iter().enumerate().find(|(_, p)| {
            p["Pointer"]
                .as_str()
                .is_some_and(|ptr| version.ends_with(&format!(".v{ptr}.bin")))
        }) else {
            return Ok(None);
        };
        let Some(inputs) = pass["InputResources"].as_array() else {
            return Ok(None);
        };
        for desc in &frame.resources {
            if desc["Name"] != "Nanite.VisBuffer64" || desc["Format"] != "PF_R32G32_UINT" {
                continue;
            }
            let Some(id) = desc["UniqueResourceName"].as_str() else {
                continue;
            };
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let sub = format!("{id}.mip0");
            if !inputs.iter().any(|r| r.as_str() == Some(sub.as_str())) {
                continue;
            }
            let Some((_, source)) = cache::producer(frame, index, &sub) else {
                continue;
            };
            let path = frame.folder.join("Resources").join(&source);
            if !path.is_file() {
                continue;
            }
            let pitch = desc["ExtentX"].as_u64().ok_or("Missing visibility width")? as usize;
            let rows = desc["ExtentY"]
                .as_u64()
                .ok_or("Missing visibility height")? as usize;
            let data = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
            if pitch < depth.active[0]
                || rows < depth.active[1]
                || pitch.checked_mul(rows).and_then(|n| n.checked_mul(8)) != Some(data.len())
            {
                return Err(format!(
                    "Invalid visibility extent {pitch}x{rows} with {} bytes",
                    data.len()
                ));
            }
            let words = data
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| {
                    [
                        u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                    ]
                })
                .collect();
            return Ok(Some(Self {
                words,
                pitch,
                source,
            }));
        }
        Ok(None)
    }

    /// Exclude silhouettes and internal triangle edges using the native four-neighbor footprint.
    fn interior(&self, index: usize, key: u32, [x, y]: [usize; 2], [w, h]: [usize; 2]) -> bool {
        x > 0
            && y > 0
            && x + 1 < w
            && y + 1 < h
            && [index - 1, index + 1, index - self.pitch, index + self.pitch]
                .iter()
                .all(|&i| self.words[i][0] == key)
    }
}

#[derive(Default)]
struct Residual {
    count: u64,
    exact: u64,
    sum: f64,
    absolute: f64,
    squared: f64,
    peak: f64,
    at: [usize; 2],
    ulps: i64,
}

impl Residual {
    /// Accumulate signed device-space deltas and float spacing without quantizing to color.
    fn add(&mut self, xy: [usize; 2], a: f32, b: f32) {
        let d = f64::from(b) - f64::from(a);
        self.count += 1;
        self.exact += u64::from(a.to_bits() == b.to_bits());
        self.sum += d;
        self.absolute += d.abs();
        self.squared += d * d;
        self.ulps += i64::from(b.to_bits()) - i64::from(a.to_bits());
        if d.abs() > self.peak || self.count == 1 {
            self.peak = d.abs();
            self.at = xy;
        }
    }

    /// Keep absent interiors distinguishable from bit-exact matches.
    fn report(&self) -> Value {
        if self.count == 0 {
            return Value::Null;
        }
        let n = self.count as f64;
        json!({"Pixels":self.count,"Exact":self.exact,"Bias":self.sum/n,"MAE":self.absolute/n,"RMSE":(self.squared/n).sqrt(),
            "MeanSignedULP":self.ulps as f64/n,"Peak":self.peak,"PeakXY":self.at})
    }
}

#[derive(Default)]
struct Triangle {
    interior: Residual,
    edge: Residual,
}

/// Partition scene depth by visible cluster, triangle and candidate primitive.
pub(super) fn compare(
    frame: &Frame,
    a: &Surface,
    b: &Surface,
    ids: Option<&Surface>,
    dir: &Path,
) -> Outcome<()> {
    if a.active != b.active {
        return Ok(());
    }
    let Some(vis) = Visibility::open(frame, a).map_err(|e| format!("Load visibility: {e}"))? else {
        return Ok(());
    };
    let ids = ids.filter(|s| s.active == a.active);
    let [w, h] = a.active;
    let mut groups = BTreeMap::<(u32, Option<u32>), Triangle>::new();
    let mut interior = Residual::default();
    let mut edge = Residual::default();
    for y in 0..h {
        for x in 0..w {
            let i = y * vis.pitch + x;
            let [key, bits] = vis.words[i];
            if key >> 8 == 0 || bits == 0 {
                continue;
            }
            let reference = a
                .sample(x, y, a.active)
                .map_err(|e| format!("Read resolved depth at {x},{y}: {e}"))?[0];
            if reference.to_bits() != bits {
                continue;
            }
            let candidate = b
                .sample(x, y, b.active)
                .map_err(|e| format!("Read candidate depth at {x},{y}: {e}"))?[0];
            if ![reference, candidate]
                .iter()
                .all(|z| (0.0..=1.0).contains(z))
            {
                return Err(format!("Invalid device depth at {x},{y}"));
            }
            let draw = ids
                .map(|s| super::regions::primitive(s, x, y))
                .transpose()
                .map_err(|e| format!("Associate visible triangle: {e}"))?;
            let triangle = groups.entry((key, draw)).or_default();
            let (total, part) = if vis.interior(i, key, [x, y], [w, h]) {
                (&mut interior, &mut triangle.interior)
            } else {
                (&mut edge, &mut triangle.edge)
            };
            total.add([x, y], reference, candidate);
            part.add([x, y], reference, candidate);
        }
    }
    let mut ordered: Vec<_> = groups.into_iter().collect();
    ordered.sort_unstable_by(|(ka, a), (kb, b)| {
        b.interior
            .absolute
            .total_cmp(&a.interior.absolute)
            .then_with(|| b.edge.absolute.total_cmp(&a.edge.absolute))
            .then_with(|| ka.cmp(kb))
    });
    let triangles: Vec<_> = ordered
        .into_iter()
        .map(|((key, draw), t)| {
            json!({
                "VisibleClusterIndex":(key>>8)-1,"TriangleIndex":key&255,"PrimitiveId":draw,
                "Interior":t.interior.report(),"Edge":t.edge.report()
            })
        })
        .collect();
    eprintln!(
        "Nanite depth groups={} interior={} exact={} edge={} exact={}",
        triangles.len(),
        interior.count,
        interior.exact,
        edge.count,
        edge.exact
    );
    let report = json!({"Source":vis.source,"View":a.active,"Interior":interior.report(),"Edge":edge.report(),"Triangles":triangles});
    let path = dir.join("NaniteDepth.json");
    let bytes =
        serde_json::to_vec(&report).map_err(|e| format!("Encode Nanite depth residuals: {e}"))?;
    fs::write(&path, bytes).map_err(|e| format!("Write {}: {e}", path.display()))
}
