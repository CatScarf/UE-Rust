use crate::{
    FLevelViewportInfo,
    skeletal_mesh_component::{USkeletalMeshComponent, index, name, vector},
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

#[derive(Clone)]
pub struct UCameraComponent {
    socket: Option<String>,
    relative: FTransform,
    use_pawn_control_rotation: bool,
    pub field_of_view: f32,
    pub aspect_ratio: f32,
    pub constrain_aspect_ratio: bool,
    pub axis_constraint: Option<crate::camera_stack_types::EAspectRatioAxisConstraint>,
    pub post_process_blend_weight: f32,
    pub post_process: crate::post_process_volume::FPostProcessOverrides,
    pub overscan: f32,
    pub first_person_field_of_view: Option<f32>,
    pub first_person_scale: Option<f32>,
}

/// Return a native package export index after checking it is local and non-null.
fn local(id: i32) -> Result<usize, String> {
    usize::try_from(id)
        .ok()
        .and_then(|n| n.checked_sub(1))
        .ok_or_else(|| format!("Invalid local camera reference {id}"))
}

/// Read a finite camera lens or scale property.
pub(crate) fn scalar(field: &FPropertyTag<'_>) -> Result<f32, String> {
    let value = f32::from_le_bytes(
        field
            .data
            .try_into()
            .map_err(|e| format!("Camera {}: {e}", field.name))?,
    );
    if !value.is_finite() {
        return Err(format!("Invalid camera {}", field.name));
    }
    Ok(value)
}

impl UCameraComponent {
    /// Inspect direct construction script children in their serialized attachment order.
    pub(crate) fn attached(
        bytes: &[u8],
        pkg: &FPackage,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Option<Self>, String> {
        let Some(children) = fields.iter().find(|t| t.name == "ChildNodes") else {
            return Ok(None);
        };
        let mut ar = FArchive::new(children.data);
        let count = ar
            .count("camera children")
            .map_err(|e| format!("Camera children: {e}"))?;
        for _ in 0..count {
            let child = ar
                .i32("construction node")
                .map_err(|e| format!("Child index: {e}"))?;
            if child == 0 {
                continue;
            }
            let id = local(child).map_err(|e| format!("Child reference: {e}"))?;
            let node = pkg
                .exports
                .get(id)
                .ok_or("Missing camera construction node")?;
            let fields = FPropertyTag::read(bytes, pkg, node)
                .map_err(|e| format!("Child {}: {e}", node.name))?;
            let Some(template) = fields.iter().find(|t| t.name == "ComponentTemplate") else {
                continue;
            };
            let reference = index(template).map_err(|e| format!("Child template: {e}"))?;
            if reference <= 0 {
                continue;
            }
            let id = local(reference).map_err(|e| format!("Template reference: {e}"))?;
            let component = pkg.exports.get(id).ok_or("Missing camera component")?;
            if pkg
                .object(component.class)
                .map_err(|e| format!("Child class: {e}"))?
                != "CameraComponent"
            {
                continue;
            }
            let socket = fields
                .iter()
                .find(|t| t.name == "AttachToName")
                .map(|f| name(f, pkg))
                .transpose()
                .map_err(|e| format!("Camera socket: {e}"))?
                .filter(|s| s != "None");
            let settings = FPropertyTag::read(bytes, pkg, component)
                .map_err(|e| format!("Camera defaults: {e}"))?;
            if let Some(camera) = Self::read(pkg, socket, &settings)
                .map_err(|e| format!("Camera {}: {e}", component.name))?
            {
                return Ok(Some(camera));
            }
        }
        Ok(None)
    }

    /// Apply native camera defaults and optional first-person projection settings.
    pub fn read(
        package: &FPackage,
        socket: Option<String>,
        settings: &[FPropertyTag<'_>],
    ) -> Result<Option<Self>, String> {
        let mut relative = FTransform::identity();
        let mut use_pawn_control_rotation = false;
        let mut field_of_view = 90.;
        let mut aspect_ratio = 1.777778;
        let mut constrain_aspect_ratio = false;
        let mut axis_constraint = None;
        let mut override_axis = false;
        let mut overscan = 0.;
        let mut post_process_blend_weight = 1.;
        let mut post_process = crate::post_process_volume::FPostProcessOverrides::default();
        let mut first_fov = None;
        let mut scale = None;
        let mut enable_fov = false;
        let mut enable_scale = false;
        for field in settings {
            let flag = field.flags & 16 != 0;
            match field.name.as_str() {
                "bAutoActivate" if !flag => return Ok(None),
                "bUsePawnControlRotation" => use_pawn_control_rotation = flag,
                "AspectRatio" => {
                    aspect_ratio = scalar(field).map_err(|e| format!("Camera aspect: {e}"))?
                }
                "bConstrainAspectRatio" => constrain_aspect_ratio = flag,
                "bOverrideAspectRatioAxisConstraint" => override_axis = flag,
                "AspectRatioAxisConstraint" => {
                    let axis = package
                        .names
                        .resolve(&mut FArchive::new(field.data))
                        .map_err(|e| format!("Read camera axis: {e}"))?;
                    axis_constraint = Some(
                        crate::camera_stack_types::EAspectRatioAxisConstraint::parse(&axis)
                            .map_err(|e| format!("Camera axis: {e}"))?,
                    );
                }
                "Overscan" => {
                    overscan = scalar(field).map_err(|e| format!("Camera overscan: {e}"))?
                }
                "PostProcessBlendWeight" => {
                    post_process_blend_weight =
                        scalar(field).map_err(|e| format!("Camera blend: {e}"))?
                }
                "PostProcessSettings" => {
                    let tags = FPropertyTag::fields(
                        &mut FArchive::new(field.data),
                        &package.names,
                        package.summary.property_version(),
                    )
                    .map_err(|e| format!("Camera post process: {e}"))?;
                    post_process =
                        crate::post_process_volume::FPostProcessOverrides::read(package, &tags)
                            .map_err(|e| format!("Lens settings: {e}"))?;
                }
                "bEnableFirstPersonFieldOfView" => enable_fov = flag,
                "bEnableFirstPersonScale" => enable_scale = flag,
                "FieldOfView" => field_of_view = scalar(field).map_err(|e| format!("Lens: {e}"))?,
                "FirstPersonFieldOfView" => {
                    first_fov = Some(scalar(field).map_err(|e| format!("Owner lens: {e}"))?)
                }
                "FirstPersonScale" => {
                    scale = Some(scalar(field).map_err(|e| format!("Owner scale: {e}"))?)
                }
                "RelativeLocation" => {
                    relative.translation =
                        vector(field).map_err(|e| format!("Camera offset: {e}"))?
                }
                "RelativeRotation" => {
                    relative.rotation = FQuat::from_rotator(
                        vector(field).map_err(|e| format!("Camera rotation: {e}"))?,
                    )
                }
                "RelativeScale3D" => {
                    relative.scale = vector(field).map_err(|e| format!("Camera scale: {e}"))?
                }
                _ => {}
            }
        }
        if !(field_of_view > 0. && field_of_view < 180. && aspect_ratio > 0. && overscan >= 0.) {
            return Err(format!(
                "Invalid lens {field_of_view}/{aspect_ratio}/{overscan}"
            ));
        }
        Ok(Some(Self {
            aspect_ratio,
            constrain_aspect_ratio,
            axis_constraint: if override_axis { axis_constraint } else { None },
            post_process_blend_weight,
            post_process,
            overscan,
            socket,
            relative,
            use_pawn_control_rotation,
            field_of_view,
            first_person_field_of_view: enable_fov.then_some(first_fov.unwrap_or(90.)),
            first_person_scale: enable_scale.then_some(scale.unwrap_or(1.)),
        }))
    }

    /// Resolve the camera origin in animated socket space and apply the local controller rotation.
    pub fn view(
        &self,
        mesh: &USkeletalMeshComponent<'_>,
        control: [f64; 3],
    ) -> Result<FLevelViewportInfo, String> {
        let anchor = match &self.socket {
            Some(bone) => mesh
                .bone_world(bone)
                .ok_or_else(|| format!("Missing camera attachment {bone} on {}", mesh.mesh.name))?,
            None => mesh.component_to_world(),
        };
        Ok(self.attached_view(anchor, control))
    }

    /// Evaluate the camera relative to the spring endpoint after collision and lag.
    pub(crate) fn socket_view(
        &self,
        endpoint: FTransform,
        control: [f64; 3],
    ) -> Result<FLevelViewportInfo, String> {
        if let Some(socket) = &self.socket
            && socket != "SpringEndpoint"
        {
            return Err(format!("Unknown spring socket {socket}"));
        }
        Ok(self.attached_view(endpoint, control))
    }

    /// Compose inherited camera location and optional pawn control rotation.
    pub fn attached_view(&self, anchor: FTransform, control: [f64; 3]) -> FLevelViewportInfo {
        let mut view = self.actor_view(anchor);
        if self.use_pawn_control_rotation {
            view.cam_rotation = control.map(|x| x as f32)
        }
        view
    }

    /// A camera owned by a non-pawn actor has no pawn control rotation.
    pub fn actor_view(&self, anchor: FTransform) -> FLevelViewportInfo {
        let world = anchor.child(self.relative, [false; 3]);
        let rotation = world.rotation.rotator();
        FLevelViewportInfo {
            cam_position: world.translation.map(|x| x as f32),
            cam_rotation: rotation.map(|x| x as f32),
        }
    }
}

pub struct UCameraProxyMeshComponent {
    pub owner: usize,
    pub relative: FTransform,
    pub mesh: crate::mesh::FStaticMeshInstance,
}

impl UCameraProxyMeshComponent {
    const CAMERA_MESH: &str = "/Engine/EditorMeshes/MatineeCam_SM";

    /// Instantiate editor visualization meshes outside the level's collision and runtime scene.
    pub fn register(
        world: &mut crate::partition::UWorldPartition,
        resolve: impl Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        let Some(level) = world.persistent_level.as_mut() else {
            return Ok(());
        };
        if level.camera_attachments.is_empty() {
            return Ok(());
        }
        let Some(path) =
            resolve(Self::CAMERA_MESH).map_err(|e| format!("Camera mesh lookup: {e}"))?
        else {
            return Ok(());
        };
        let bytes =
            std::fs::read(&path).map_err(|e| format!("Camera mesh {}: {e}", path.display()))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Camera header: {e}"))?;
        let (model, slots, nanite) = crate::mesh::load_render_model(&bytes, &package)
            .map_err(|e| format!("Camera source: {e}"))?;
        let mut materials = std::collections::BTreeMap::new();
        let mut proxies = Vec::with_capacity(level.camera_attachments.len());
        for &(owner, relative) in &level.camera_attachments {
            let actor = world.transforms.get(owner).ok_or("Missing camera owner")?;
            let transform = actor.child(relative, [false; 3]);
            let mut mesh = crate::mesh::FStaticMeshInstance::source(
                Self::CAMERA_MESH.into(),
                &model,
                transform,
            )
            .map_err(|e| format!("Camera mesh {owner}: {e}"))?;
            if nanite {
                mesh.nanite_ranges.push(0..model.triangles.len());
            }
            mesh.bind_sections(&slots, &[], None, |name| {
                materials
                    .entry(name.to_owned())
                    .or_insert_with(|| {
                        let path = resolve(name)
                            .map_err(|e| format!("Camera material {name}: {e}"))?
                            .ok_or_else(|| format!("Missing camera material {name}"))?;
                        crate::material_input::FMaterialGraph::load_instance(
                            &path,
                            &[],
                            Some(name),
                            &resolve,
                        )
                        .map_err(|e| format!("Camera graph {name}: {e}"))?
                        .surface
                    })
                    .clone()
            })
            .map_err(|e| format!("Bind camera {owner}: {e}"))?;
            for section in mesh.sections() {
                section
                    .surface
                    .as_ref()
                    .ok_or("Missing camera material slot")?
                    .as_ref()
                    .map_err(|e| format!("Camera material: {e}"))?;
            }
            proxies.push(Self {
                owner,
                relative,
                mesh,
            });
        }
        level.camera_proxies = proxies;
        Ok(())
    }
}
