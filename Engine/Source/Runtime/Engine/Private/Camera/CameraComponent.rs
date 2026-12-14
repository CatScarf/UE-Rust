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
            if let Some(camera) = Self::read(socket, &settings)
                .map_err(|e| format!("Camera {}: {e}", component.name))?
            {
                return Ok(Some(camera));
            }
        }
        Ok(None)
    }

    /// Apply native camera defaults and optional first-person projection settings.
    fn read(socket: Option<String>, settings: &[FPropertyTag<'_>]) -> Result<Option<Self>, String> {
        let mut relative = FTransform::identity();
        let mut use_pawn_control_rotation = false;
        let mut field_of_view = 90.;
        let mut first_fov = None;
        let mut scale = None;
        let mut enable_fov = false;
        let mut enable_scale = false;
        for field in settings {
            let flag = field.flags & 16 != 0;
            match field.name.as_str() {
                "bAutoActivate" if !flag => return Ok(None),
                "bUsePawnControlRotation" => use_pawn_control_rotation = flag,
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
        Ok(Some(Self {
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
    fn attached_view(&self, anchor: FTransform, control: [f64; 3]) -> FLevelViewportInfo {
        let world = anchor.child(self.relative, [false; 3]);
        let rotation = if self.use_pawn_control_rotation {
            control
        } else {
            world.rotation.rotator()
        };
        FLevelViewportInfo {
            cam_position: world.translation.map(|x| x as f32),
            cam_rotation: rotation.map(|x| x as f32),
        }
    }
}
