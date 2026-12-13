use crate::{body::UBodySetup, component::UStaticMeshComponent, partition::UWorldPartition};
use asset_registry::FAssetData;
use std::{array, collections::BTreeMap, fs, path::PathBuf};
use ue_core::transform::FTransform;

pub type Triangle = [[f32; 3]; 3];

pub struct FStaticMeshCollision {
    pub package: String,
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub faces: Vec<Triangle>,
}

impl FStaticMeshCollision {
    /// Expand native indexed triangles into a world-space collision view.
    pub fn build(
        package: String,
        body: &UBodySetup,
        t: FTransform,
    ) -> Result<Option<Self>, String> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut faces = Vec::new();
        for hull in &body.hulls {
            let mut vertices = Vec::with_capacity(hull.vertices.len());
            for &point in &hull.vertices {
                let p = t.position(point).map(|v| v as f32);
                if !p.iter().all(|x| x.is_finite()) {
                    return Err(format!("Invalid collision point in {package}"));
                }
                for i in 0..3 {
                    low[i] = low[i].min(p[i]);
                    high[i] = high[i].max(p[i]);
                }
                vertices.push(p);
            }
            for &face in &hull.indices {
                if face.iter().any(|&i| i >= vertices.len()) {
                    return Err(format!("Invalid triangle in {package}"));
                }
                faces.push(face.map(|i| vertices[i]));
            }
        }
        if faces.is_empty() {
            return Ok(None);
        }
        let center = array::from_fn(|i| low[i] * 0.5 + high[i] * 0.5);
        let size = array::from_fn(|i| high[i] - low[i]);
        Ok(Some(Self {
            package,
            center,
            size,
            faces,
        }))
    }
}

pub struct FCollisionScene {
    pub components: Vec<Option<FStaticMeshCollision>>,
    pub unresolved: Vec<String>,
}

impl FCollisionScene {
    /// Resolve static mesh components once per actor and body setups once per package.
    pub fn load(
        world: &UWorldPartition,
        assets: &[FAssetData],
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        let mut cache = BTreeMap::new();
        let mut components = Vec::new();
        let mut unresolved = Vec::new();
        for (i, a) in world.actors.iter().enumerate() {
            components.push(None);
            if a.class != "StaticMeshActor" {
                continue;
            }
            let source = world
                .source
                .get(i)
                .and_then(|&j| assets.get(j))
                .ok_or("Missing actor package")?;
            let Some(name) = UStaticMeshComponent::mesh_package(&source.path, a.guid)
                .map_err(|e| format!("Actor {} failed: {e}", a.label))?
            else {
                unresolved.push(a.label.clone());
                continue;
            };
            if !cache.contains_key(&name) {
                let path = resolve(&name).map_err(|e| format!("Failed to locate {name}: {e}"))?;
                let body = if let Some(path) = path {
                    let bytes = fs::read(&path)
                        .map_err(|e| format!("Mesh {} read failed: {e}", path.display()))?;
                    let package = core_uobject::package::FPackage::read(&bytes)
                        .map_err(|e| format!("{name} header failed: {e}"))?;
                    let legacy = package.summary.ue5 < 1010
                        && package.summary.name == "None"
                        && package
                            .exports
                            .iter()
                            .any(|e| e.asset && Some(e.name.as_str()) == name.rsplit('/').next());
                    if !legacy && package.summary.name != name {
                        return Err(format!(
                            "Package {} does not match {name}",
                            package.summary.name
                        ));
                    }
                    UBodySetup::read(&bytes, &package)
                        .map_err(|e| format!("{name} collision failed: {e}"))?
                } else {
                    UBodySetup::default()
                };
                if body.hulls.is_empty() {
                    unresolved.push(name.clone());
                }
                cache.insert(name.clone(), body);
            }
            let body = cache.get(&name).ok_or("Missing body setup cache entry")?;
            let transform = world.transforms.get(i).ok_or("Missing actor transform")?;
            components[i] = FStaticMeshCollision::build(name, body, *transform)
                .map_err(|e| format!("{} geometry failed: {e}", a.label))?;
        }
        Ok(Self {
            components,
            unresolved,
        })
    }

    /// Count the indexed faces across all loaded instances.
    pub fn triangles(&self) -> usize {
        self.components
            .iter()
            .flatten()
            .map(|c| c.faces.len())
            .sum()
    }
}
