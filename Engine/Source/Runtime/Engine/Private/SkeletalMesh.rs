use crate::{
    reference_skeleton::FReferenceSkeleton,
    skeleton::{FSkinnedAssetArchive, USkeleton},
};
use core_uobject::package::FPackage;
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FSkeletalMaterial {
    pub material: i32,
    pub slot_name: String,
    pub imported_slot: Option<String>,
    pub initialized: bool,
    pub override_densities: bool,
    pub uv_densities: [f32; 4],
    pub overlay: i32,
}

impl FSkeletalMaterial {
    /// Decode editor slot names, texture-streaming metrics and versioned material overlays.
    fn read(ar: &mut FArchive<'_>, pkg: &FPackage) -> Result<Self, String> {
        let material = ar
            .i32("slot material")
            .map_err(|e| format!("Material index: {e}"))?;
        pkg.object(material)
            .map_err(|e| format!("Resolve material: {e}"))?;
        let slot_name = pkg
            .names
            .resolve(ar)
            .map_err(|e| format!("Material slot: {e}"))?;
        let imported_slot = if ar
            .boolean()
            .map_err(|e| format!("Imported name flag: {e}"))?
        {
            Some(
                pkg.names
                    .resolve(ar)
                    .map_err(|e| format!("Imported slot: {e}"))?,
            )
        } else {
            None
        };
        let initialized = ar.boolean().map_err(|e| format!("UV data marker: {e}"))?;
        let override_densities = ar
            .boolean()
            .map_err(|e| format!("UV override marker: {e}"))?;
        let mut uv_densities = [0.; 4];
        for density in &mut uv_densities {
            *density = f32::from_bits(
                ar.i32("UV density")
                    .map_err(|e| format!("Read density: {e}"))? as u32,
            );
        }
        let overlay = if pkg.summary.fortnite_main.is_some_and(|v| v >= 196) {
            ar.i32("overlay material")
                .map_err(|e| format!("Overlay slot: {e}"))?
        } else {
            0
        };
        pkg.object(overlay)
            .map_err(|e| format!("Resolve overlay: {e}"))?;
        Ok(Self {
            material,
            slot_name,
            imported_slot,
            initialized,
            override_densities,
            uv_densities,
            overlay,
        })
    }
}

pub struct USkeletalMesh {
    pub name: String,
    pub skeleton: Option<String>,
    pub origin: [f64; 3],
    pub extent: [f64; 3],
    pub radius: f64,
    pub materials: Vec<FSkeletalMaterial>,
    pub reference_skeleton: FReferenceSkeleton,
}

impl USkeletalMesh {
    /// Read the native skeletal mesh header through the mesh-local bind pose.
    pub fn read(bytes: &[u8], pkg: &FPackage) -> Result<Self, String> {
        Self::read_header(bytes, pkg)
            .map(|(mesh, _)| mesh)
            .map_err(|e| format!("Mesh properties: {e}"))
    }

    /// Keep the native archive at the imported model boundary for optional geometry loading.
    pub(crate) fn read_header<'a>(
        bytes: &'a [u8],
        pkg: &FPackage,
    ) -> Result<(Self, FArchive<'a>), String> {
        let FSkinnedAssetArchive {
            name,
            properties,
            mut data,
        } = FSkinnedAssetArchive::open(bytes, pkg, "SkeletalMesh")
            .map_err(|e| format!("Skeletal mesh export: {e}"))?;
        let skeleton = if let Some(tag) = properties.iter().find(|p| p.name == "Skeleton") {
            let index = tag
                .object_index()
                .map_err(|e| format!("Skeleton property: {e}"))?;
            pkg.imported_package(index)
                .map_err(|e| format!("Skeleton import: {e}"))?
                .map(str::to_owned)
        } else {
            None
        };
        data.take(2).map_err(|e| format!("Mesh strip flags: {e}"))?;
        let origin = data.doubles().map_err(|e| format!("Bounds center: {e}"))?;
        let extent = data.doubles().map_err(|e| format!("Bounds extent: {e}"))?;
        let [radius] = data.doubles().map_err(|e| format!("Bounds radius: {e}"))?;
        let count = data
            .count("skeletal materials")
            .map_err(|e| format!("Material count: {e}"))?;
        let mut materials = Vec::new();
        for i in 0..count {
            materials.push(
                FSkeletalMaterial::read(&mut data, pkg)
                    .map_err(|e| format!("Mesh {name} slot {i}: {e}"))?,
            );
        }
        let reference_skeleton = FReferenceSkeleton::read(&mut data, pkg)
            .map_err(|e| format!("Mesh {name} reference bones: {e}"))?;
        Ok((
            Self {
                name,
                skeleton,
                origin,
                extent,
                radius,
                materials,
                reference_skeleton,
            },
            data,
        ))
    }

    /// Expand only virtual bones supported by the mesh's actual reference hierarchy.
    pub fn bind(&mut self, skeleton: &USkeleton) -> Result<(), String> {
        if let Some(path) = &self.skeleton
            && !path
                .rsplit('/')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(&skeleton.name))
        {
            return Err(format!(
                "{} expects {path}, received {}",
                self.name, skeleton.name
            ));
        }
        self.reference_skeleton
            .rebuild_ref_skeleton(&skeleton.virtual_bones)
            .map_err(|e| format!("Bind {}: {e}", self.name))
    }
}
