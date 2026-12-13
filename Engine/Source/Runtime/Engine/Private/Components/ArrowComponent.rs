use crate::{FSceneView, UWorld};
use ue_core::{FIntPoint, color::FLinearColor, transform::FTransform};

pub struct UArrowComponent {
    pub transform: FTransform,
    pub color: u32,
    pub size: f64,
    pub length: f64,
}

impl UArrowComponent {
    const SCALE: f64 = 80.0;

    /// Resolve the editor-only arrow attached to a loaded actor root.
    pub fn for_actor(world: &UWorld, owner: usize) -> Option<Self> {
        let partition = world.partition.as_ref()?;
        let mut transform = *partition.transforms.get(owner)?;
        let color = match partition.actors.get(owner)?.class.as_str() {
            "PlayerStart" => 0x96c8ff,
            "SkyAtmosphere" => {
                transform.scale = [1.; 3];
                0x96c8ff
            }
            "DirectionalLight" => {
                transform.scale = [1.; 3];
                let light = partition.lights.iter().find(|light| light.owner == owner)?;
                if !light.visible {
                    return None;
                }
                let [r, g, b] = light.color;
                u32::from_le_bytes(FLinearColor([r, g, b, 1.]).to_bgra()) & 0xffffff
            }
            _ => return None,
        };
        Some(Self {
            transform,
            color,
            size: 1.,
            length: Self::SCALE,
        })
    }

    /// Limit perspective growth while preserving authored scale in parallel views.
    pub fn view_scale(&self, view: &FSceneView) -> f64 {
        if view.parallel {
            return 1.;
        }
        let depth = (0..3)
            .map(|i| {
                (self.transform.translation[i] - f64::from(view.origin[i]))
                    * f64::from(view.forward[i])
            })
            .sum::<f64>();
        let extent = view.rect.width().max(view.rect.height()).max(1);
        let zoom = 2. * f64::from(view.focal) / f64::from(extent);
        if zoom == 0. {
            1.
        } else {
            (depth * 0.0025 / zoom).abs().min(1.)
        }
    }

    /// Project the local positive-X shaft and cone into the editor primitive overlay.
    pub fn project(&self, view: &FSceneView, mut emit: impl FnMut([FIntPoint; 3])) {
        let scale = self.size * self.view_scale(view);
        let project = |x: f64, y: f64, z: f64| {
            let p = self.transform.position([x * scale, y * scale, z * scale]);
            view.project(p.map(|v| v as f32))
        };
        let ring = |i: usize, count: usize, x, radius: f64| {
            let (s, c) = (std::f64::consts::TAU * (i % count) as f64 / count as f64).sin_cos();
            project(x, radius * c, radius * s)
        };
        let mut face = |a, b, c| {
            if let (Some(a), Some(b), Some(c)) = (a, b, c) {
                emit([a, b, c]);
            }
        };
        let head = Self::SCALE * 0.2;
        let radius = Self::SCALE * 0.03;
        let end = self.length - head * 0.5;
        let base = project(0., 0., 0.);
        let cap = project(end, 0., 0.);
        for i in 0..16 {
            let a = ring(i, 16, 0., radius);
            let b = ring(i + 1, 16, 0., radius);
            let c = ring(i, 16, end, radius);
            let d = ring(i + 1, 16, end, radius);
            face(a, b, c);
            face(c, b, d);
            face(base, b, a);
            face(cap, c, d);
        }
        let (s, c) = 20_f64.to_radians().sin_cos();
        let rim = |i| ring(i, 32, self.length - head * c, head * s);
        let tip = project(self.length, 0., 0.);
        for i in 0..32 {
            face(tip, rim(i), rim(i + 1));
        }
    }
}
