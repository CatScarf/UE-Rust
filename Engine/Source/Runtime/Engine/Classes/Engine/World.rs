#[path = "../../Private/Materials/MaterialExpressionIO.rs"]
pub mod material_input;
#[path = "StaticMesh.rs"]
pub mod static_material;
pub use render_assets as materials;
#[path = "EngineBaseTypes.rs"]
mod types;
pub use types::EViewModeIndex;
#[path = "../../Private/PhysicsEngine/BodySetup.rs"]
pub mod body;
#[path = "../PhysicsEngine/BoxElem.rs"]
pub mod box_elem;
#[path = "../../Private/Components/StaticMeshComponent.rs"]
pub mod component;
#[path = "../PhysicsEngine/ConvexElem.rs"]
pub mod convex;
#[path = "../../Private/StaticMesh.rs"]
pub mod mesh;
#[path = "../../Private/WorldPartition/WorldPartition.rs"]
pub mod partition;
#[path = "../../Public/SceneView.rs"]
mod scene_view;
pub use scene_view::{FMaterialPreview, FSceneView};
#[path = "../GameFramework/Actor.rs"]
mod actor;
pub use actor::AActor;

#[derive(Default)]
pub struct UWorld {
    pub actors: Vec<AActor>,
    serial: usize,
    pub partition: Option<partition::UWorldPartition>,
    pub geometry: Option<mesh::FStaticMeshScene>,
    pub map_name: Option<String>,
}

impl UWorld {
    /// Materialize editor bounds from external actor descriptors without deserializing mesh payloads.
    pub fn bounds(
        assets: &[asset_registry::FAssetData],
        map: &asset_registry::FAssetData,
    ) -> Result<Option<Self>, String> {
        if map.class != "World" {
            return Err(format!("{} is not a World", map.name));
        }
        let partition = partition::UWorldPartition::load(assets, &map.package_name)
            .map_err(|e| format!("Failed to read {} actors: {e}", map.name))?;
        if partition.actors.is_empty() {
            return Ok(None);
        }
        let mut scene = Self {
            partition: Some(partition),
            map_name: Some(map.name.clone()),
            ..Default::default()
        };
        scene
            .set_runtime_bounds(false)
            .map_err(|e| format!("Editor bounds failed: {e}"))?;
        Ok(Some(scene))
    }

    /// Rebuild the current partition view from either the editor or runtime descriptor boxes.
    pub fn set_runtime_bounds(&mut self, runtime: bool) -> Result<(), String> {
        let partition = self.partition.as_mut().ok_or("No active partition")?;
        let mut actors = Vec::new();
        for (a, &transform) in partition.actors.iter().zip(&partition.transforms) {
            let bounds = if runtime { &a.runtime } else { &a.editor };
            let (center, size) = bounds
                .as_ref()
                .map_or((transform.translation, [0.; 3]), |b| b.world_box(transform));
            let location = center.map(|x| x as f32);
            let size = size.map(|x| x as f32);
            if !location.iter().chain(&size).all(|x| x.is_finite()) {
                return Err(format!("Actor {} exceeds viewport coordinates", a.label));
            }
            let visible = a.class == "StaticMeshActor" && size.iter().all(|&x| x > 0.);
            actors.push(AActor {
                label: a.label.clone(),
                location,
                size,
                visible,
            });
        }
        if !actors.iter().any(|a| a.visible) {
            for a in &mut actors {
                a.visible = a.size.iter().all(|&x| x > 0.);
            }
        }
        partition.runtime_bounds = runtime;
        self.geometry = None;
        self.actors = actors;
        self.hide_enclosure();
        Ok(())
    }

    /// Display only decoded triangles with their own broad-phase extents.
    pub fn show_geometry(&mut self, scene: mesh::FStaticMeshScene) -> Result<(), String> {
        if self.partition.is_none() || scene.components.len() != self.actors.len() {
            return Err("Geometry rows do not match the current map".into());
        }
        if scene.triangles() == 0 {
            return Err(format!(
                "No supported {:?} geometry. {}",
                scene.mode,
                scene
                    .unresolved
                    .first()
                    .map_or("No mesh references", String::as_str)
            ));
        }
        for (a, component) in self.actors.iter_mut().zip(&scene.components) {
            if let Some(shape) = component {
                a.location = shape.center;
                a.size = shape.size;
                a.visible = true;
            } else {
                a.size = [0.; 3];
                a.visible = false;
            }
        }
        self.geometry = Some(scene);
        Ok(())
    }

    /// Hide an opaque enclosing box when it would obscure every other visible actor.
    fn hide_enclosure(&mut self) {
        let Some((center, size)) = self.frame(None) else {
            return;
        };
        if self.actors.iter().filter(|a| a.visible).count() < 2 {
            return;
        }
        for a in self.actors.iter_mut().filter(|a| a.visible) {
            if (0..3).all(|i| {
                let error = (a.location[i] - center[i]).abs() * 2. + (a.size[i] - size[i]).abs();
                error <= size[i] * 4. * f32::EPSILON
            }) {
                a.visible = false;
                break;
            }
        }
    }

    /// Test whether a row has geometry that can be displayed and picked.
    pub fn has_bounds(&self, index: usize) -> bool {
        if let Some(scene) = &self.geometry {
            return scene.components.get(index).is_some_and(Option::is_some);
        }
        self.actors
            .get(index)
            .is_some_and(|a| a.size.iter().all(|&d| d > 0.))
    }

    /// Return a viewport center and extent for all visible geometry or one row.
    pub fn frame(&self, selection: Option<usize>) -> Option<([f32; 3], [f32; 3])> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for (i, a) in self.actors.iter().enumerate() {
            if !a.visible || selection.is_some_and(|s| s != i) {
                continue;
            }
            for axis in 0..3 {
                low[axis] = low[axis].min(a.location[axis] - a.size[axis] * 0.5);
                high[axis] = high[axis].max(a.location[axis] + a.size[axis] * 0.5);
            }
        }
        if low[0] > high[0] {
            return None;
        }
        Some((
            std::array::from_fn(|i| (low[i] + high[i]) * 0.5),
            std::array::from_fn(|i| high[i] - low[i]),
        ))
    }

    /// Add a box primitive and return its current outliner row.
    pub fn spawn_box(&mut self, name: &str, location: [f32; 3], size: [f32; 3]) -> usize {
        self.serial += 1;
        let mut label = name.to_owned();
        if self.actors.iter().any(|a| a.label == label) {
            label = format!("{name}_{}", self.serial);
        }
        self.actors.push(AActor {
            label,
            location,
            size,
            visible: true,
        });
        self.actors.len() - 1
    }

    /// Create the initial editable floor and test object.
    pub fn basic() -> Self {
        let mut world = Self::default();
        world.spawn_box("Floor", [0., 0., -10.], [1000., 1000., 20.]);
        world.spawn_box("Cube", [0., 0., 50.], [100., 100., 100.]);
        world
    }
}
