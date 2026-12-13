#[path = "../../Public/SceneView.rs"]
mod scene_view;
pub use scene_view::FSceneView;
#[path = "../GameFramework/Actor.rs"]
mod actor;
pub use actor::AActor;

#[derive(Default)]
pub struct UWorld {
    pub actors: Vec<AActor>,
    serial: usize,
}

impl UWorld {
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
