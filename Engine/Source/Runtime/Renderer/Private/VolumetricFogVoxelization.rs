use render_core::FShaderParameters;
use ue_engine::{FSceneView, UWorld, material_compiler::FMaterialProgram};

type Vector = [f32; 3];

/// Represent the constant and object-space sphere permutations of a volume material.
enum FExtinction {
    Constant(f32),
    Sphere { radius: f32, hardness: f32 },
}

/// A volume mesh contributes optical coefficients inside its oriented local bounds.
pub(super) struct FVolumeMeshBatch {
    center: Vector,
    axes: [Vector; 3],
    half_extent: Vector,
    albedo: Vector,
    emissive: Vector,
    extinction: FExtinction,
}

impl FVolumeMeshBatch {
    const ROWS: usize = 6;

    /// Read the reachable instruction after register compaction.
    fn instruction(program: &FMaterialProgram, index: usize) -> Result<[f32; 4], String> {
        program
            .instructions
            .get(index)
            .copied()
            .ok_or_else(|| format!("Invalid volume register {index}"))
    }

    /// Restrict uniform coefficients to literal RGB values.
    fn constant(program: &FMaterialProgram, index: usize) -> Result<Vector, String> {
        let [op, r, g, b] =
            Self::instruction(program, index).map_err(|e| format!("Coefficient input: {e}"))?;
        if op != 0. {
            return Err(format!("Nonuniform volume coefficient opcode {op}"));
        }
        Ok([r, g, b])
    }

    /// Lower an object-centered sphere only when both position inputs use absolute space.
    fn extinction(program: &FMaterialProgram) -> Result<FExtinction, String> {
        let index = program
            .subsurface_output
            .ok_or("Missing extinction output")?;
        let [op, a, b, c] =
            Self::instruction(program, index).map_err(|e| format!("Extinction root: {e}"))?;
        if op == 0. {
            return Ok(FExtinction::Constant(a.clamp(0., 65000.)));
        }
        if op != 34. {
            return Err(format!("Unsupported volume extinction opcode {op}"));
        }
        let [sub, x, y, _] =
            Self::instruction(program, a as usize).map_err(|e| format!("Sphere offset: {e}"))?;
        let lhs =
            Self::instruction(program, x as usize).map_err(|e| format!("Sphere origin: {e}"))?[0];
        let rhs =
            Self::instruction(program, y as usize).map_err(|e| format!("Sphere sample: {e}"))?[0];
        if sub != 5. || !matches!((lhs, rhs), (52., 1.) | (1., 52.)) {
            return Err("Volume sphere requires world and object positions".into());
        }
        let radius =
            Self::constant(program, b as usize).map_err(|e| format!("Sphere radius: {e}"))?[0];
        let hardness =
            Self::constant(program, c as usize).map_err(|e| format!("Sphere hardness: {e}"))?[0];
        Ok(FExtinction::Sphere { radius, hardness })
    }

    /// Project transformed vertices onto the component axes to recover scaled local bounds.
    fn bounds(faces: &[[Vector; 3]], axes: [Vector; 3]) -> (Vector, Vector) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in faces.iter().flatten() {
            for (i, axis) in axes.iter().enumerate() {
                let t = p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2];
                lo[i] = lo[i].min(t);
                hi[i] = hi[i].max(t);
            }
        }
        let mid: Vector = std::array::from_fn(|i| (hi[i] + lo[i]) * 0.5);
        let center = std::array::from_fn(|j| {
            axes[0][j] * mid[0] + axes[1][j] * mid[1] + axes[2][j] * mid[2]
        });
        (center, std::array::from_fn(|i| (hi[i] - lo[i]) * 0.5))
    }

    /// Gather nonempty volume sections independently of the surface raster queue.
    pub(super) fn collect(view: &FSceneView, world: &UWorld) -> Result<Vec<Self>, String> {
        let mut volumes = Vec::new();
        if view.surface_override.is_some() {
            return Ok(volumes);
        }
        for entry in view.primitives(world) {
            let Some(mesh) = entry.mesh else { continue };
            for batch in mesh
                .batches(false)
                .filter(|b| !b.is_empty() && b.is_volume())
            {
                let p = batch
                    .resource()
                    .and_then(|r| r.program.as_deref())
                    .ok_or("Missing volume program")?;
                let pose = world
                    .partition
                    .as_ref()
                    .and_then(|part| part.transforms.get(entry.owner));
                let axes = std::array::from_fn(|i| {
                    let mut axis = [0.; 3];
                    axis[i] = 1.;
                    pose.map_or(axis, |t| t.rotation.rotate(axis))
                        .map(|x| x as f32)
                });
                let (center, half_extent) = Self::bounds(mesh.render_faces(), axes);
                let albedo = Self::constant(p, p.color)
                    .map_err(|e| format!("Volume albedo: {e}"))?
                    .map(|v| v.clamp(0., 1.));
                let emissive = p
                    .emissive_output
                    .map(|id| Self::constant(p, id))
                    .transpose()
                    .map_err(|e| format!("Volume emissive: {e}"))?
                    .unwrap_or_default()
                    .map(|v| v.clamp(0., 65000.));
                let extinction = Self::extinction(p)
                    .map_err(|e| format!("Volume {} extinction: {e}", mesh.package))?;
                volumes.push(Self {
                    center,
                    axes,
                    half_extent,
                    albedo,
                    emissive,
                    extinction,
                });
            }
        }
        Ok(volumes)
    }

    /// Include the list header even when only the global fog layer is visible.
    pub(super) fn rows(volumes: &[Self]) -> usize {
        1 + Self::ROWS * volumes.len()
    }

    /// Store volume ranges before the per-light scattering factors.
    pub(super) fn upload(volumes: &[Self], data: &mut FShaderParameters) {
        data.push(
            [
                volumes.len() as f32,
                Self::ROWS as f32,
                Self::rows(volumes) as f32,
            ],
            0.,
        );
        for v in volumes {
            let (sphere, amount, falloff) = match v.extinction {
                FExtinction::Constant(value) => (0., value, 0.),
                FExtinction::Sphere { radius, hardness } => (1., radius, hardness),
            };
            data.push(v.center, sphere);
            for (axis, extent) in v.axes.into_iter().zip(v.half_extent) {
                data.push(axis, extent);
            }
            data.push(v.albedo, amount);
            data.push(v.emissive, falloff);
        }
    }
}
