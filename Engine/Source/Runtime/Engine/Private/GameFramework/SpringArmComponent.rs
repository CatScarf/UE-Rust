use crate::skeletal_mesh_component::{index, name, vector};
use crate::{
    FLevelViewportInfo, UWorld,
    camera_component::{UCameraComponent, scalar},
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::transform::{FQuat, FTransform, FVector};

#[path = "SpringArmLag.rs"]
mod lag;

#[derive(Clone)]
pub struct USpringArmComponent {
    pub target_arm_length: f64,
    pub probe_size: f64,
    pub camera: UCameraComponent,
    pub unfixed_camera_position: FVector,
    pub collision_fix_applied: bool,
    pub arm_origin: FVector,
    relative: FTransform,
    absolute: [bool; 3],
    inherit: [bool; 3],
    control: bool,
    collision: bool,
    target_offset: FVector,
    socket_offset: FVector,
    lag: lag::FLag,
}

impl USpringArmComponent {
    /// Find the camera attached to a spring arm owned by the pawn's native root.
    pub fn from_character(
        bytes: &[u8],
        pkg: &FPackage,
        owner: i32,
    ) -> Result<Option<Self>, String> {
        let cdo = pkg
            .exports
            .iter()
            .find(|e| e.class == owner && e.outer == 0 && e.name.starts_with("Default__"))
            .ok_or("Missing spring arm owner")?;
        let defaults =
            FPropertyTag::read(bytes, pkg, cdo).map_err(|e| format!("Pawn root: {e}"))?;
        let Some(field) = defaults.iter().find(|t| t.name == "RootComponent") else {
            return Ok(None);
        };
        let root = pkg
            .object(index(field).map_err(|e| format!("Root reference: {e}"))?)
            .map_err(|e| format!("Root component: {e}"))?;
        for node in &pkg.exports {
            if pkg
                .object(node.class)
                .map_err(|e| format!("Component class: {e}"))?
                != "SCS_Node"
            {
                continue;
            }
            let tags =
                FPropertyTag::read(bytes, pkg, node).map_err(|e| format!("Arm node: {e}"))?;
            let get = |key: &str| tags.iter().find(|t| t.name == key);
            let Some(parent) = get("ParentComponentOrVariableName") else {
                continue;
            };
            if name(parent, pkg).map_err(|e| format!("Arm attachment: {e}"))? != root {
                continue;
            }
            let Some(template) = get("ComponentTemplate") else {
                continue;
            };
            let id = index(template).map_err(|e| format!("Arm template: {e}"))?;
            if id <= 0 {
                continue;
            }
            let component = pkg
                .exports
                .get(id as usize - 1)
                .ok_or("Missing arm template")?;
            if pkg
                .object(component.class)
                .map_err(|e| format!("Arm class: {e}"))?
                != "SpringArmComponent"
            {
                continue;
            }
            let Some(camera) = UCameraComponent::attached(bytes, pkg, &tags)
                .map_err(|e| format!("Camera socket: {e}"))?
            else {
                continue;
            };
            let settings = FPropertyTag::read(bytes, pkg, component)
                .map_err(|e| format!("Arm defaults: {e}"))?;
            return Self::from_settings(camera, &settings)
                .map(Some)
                .map_err(|e| format!("Arm {}: {e}", component.name));
        }
        Ok(None)
    }

    /// Apply the native arm, inheritance, damping and collision defaults before Blueprint overrides.
    fn from_settings(
        camera: UCameraComponent,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut arm = Self {
            target_arm_length: 300.,
            probe_size: 12.,
            camera,
            relative: FTransform::identity(),
            absolute: [false; 3],
            inherit: [true; 3],
            collision: true,
            control: false,
            target_offset: [0.; 3],
            socket_offset: [0.; 3],
            lag: Default::default(),
            arm_origin: [0.; 3],
            unfixed_camera_position: [0.; 3],
            collision_fix_applied: false,
        };
        for field in fields {
            let flag = field.flags & 16 != 0;
            let value = || {
                scalar(field)
                    .map(f64::from)
                    .map_err(|e| format!("Arm {}: {e}", field.name))
            };
            let xyz = || vector(field).map_err(|e| format!("Arm vector {}: {e}", field.name));
            match field.name.as_str() {
                "TargetArmLength" => arm.target_arm_length = value()?,
                "ProbeSize" => arm.probe_size = value()?,
                "RelativeLocation" => arm.relative.translation = xyz()?,
                "RelativeRotation" => arm.relative.rotation = FQuat::from_rotator(xyz()?),
                "RelativeScale3D" => arm.relative.scale = xyz()?,
                "TargetOffset" => arm.target_offset = xyz()?,
                "SocketOffset" => arm.socket_offset = xyz()?,
                "bAbsoluteLocation" => arm.absolute[0] = flag,
                "bAbsoluteRotation" => arm.absolute[1] = flag,
                "bAbsoluteScale" => arm.absolute[2] = flag,
                "bUsePawnControlRotation" => arm.control = flag,
                "bDoCollisionTest" => arm.collision = flag,
                "bInheritPitch" => arm.inherit[0] = flag,
                "bInheritYaw" => arm.inherit[1] = flag,
                "bInheritRoll" => arm.inherit[2] = flag,
                "bEnableCameraLag" => arm.lag.location = flag,
                "bEnableCameraRotationLag" => arm.lag.rotation = flag,
                "bUseCameraLagSubstepping" => arm.lag.substep = flag,
                "CameraLagMaxTimeStep" => arm.lag.max_step = value()?,
                "CameraLagMaxDistance" => arm.lag.limit = value()?,
                "CameraLagSpeed" => arm.lag.speed = value()?,
                "CameraRotationLagSpeed" => arm.lag.rotation_speed = value()?,
                _ => {}
            }
        }
        if arm.collision && arm.probe_size <= 0. {
            return Err("Invalid camera probe radius".into());
        }
        Ok(arm)
    }

    /// Inherit selected view axes independently of the movement-facing actor.
    fn target_rotation(&self, component: FTransform, control: FVector) -> FVector {
        let view = if self.control {
            control
        } else {
            component.rotation.rotator()
        };
        let relative = self.relative.rotation.rotator();
        std::array::from_fn(|i| {
            if self.absolute[1] || self.inherit[i] {
                view[i]
            } else {
                relative[i]
            }
        })
    }

    /// Retract the endpoint to the swept sphere center, leaving the desired position untouched.
    fn resolve(&self, world: &UWorld) -> FVector {
        let end = self.unfixed_camera_position;
        if !self.collision || self.target_arm_length == 0. {
            return end;
        }
        let delta: FVector = std::array::from_fn(|i| end[i] - self.arm_origin[i]);
        let length = delta[0].hypot(delta[1]).hypot(delta[2]);
        if length <= f64::EPSILON {
            return end;
        }
        let direction = delta.map(|v| v / length);
        let sphere = chaos::FCapsule {
            radius: self.probe_size,
            half_height: self.probe_size,
        };
        match world.sweep_channel(sphere, self.arm_origin, direction, length, "Camera") {
            Some(hit) => std::array::from_fn(|i| self.arm_origin[i] + direction[i] * hit.distance),
            None => end,
        }
    }

    /// Update the socket after movement, using a world-space pivot offset and a rotated camera offset.
    pub fn view(
        &mut self,
        world: &UWorld,
        pawn: FTransform,
        control: FVector,
        dt: f64,
    ) -> Result<FLevelViewportInfo, String> {
        if !dt.is_finite() || dt < 0. {
            return Err(format!("Invalid camera delta {dt}"));
        }
        let component = pawn.child(self.relative, self.absolute);
        self.arm_origin = std::array::from_fn(|i| component.translation[i] + self.target_offset[i]);
        let angles = self.target_rotation(component, control);
        let (pivot, rotation) = self.lag.update(self.arm_origin, angles, dt);
        let rotation = FQuat::from_rotator(rotation);
        let mut offset = self.socket_offset;
        offset[0] -= self.target_arm_length;
        let arm = rotation.rotate(offset);
        self.unfixed_camera_position = std::array::from_fn(|i| pivot[i] + arm[i]);
        let translation = self.resolve(world);
        self.collision_fix_applied = translation != self.unfixed_camera_position;
        let endpoint = FTransform {
            rotation,
            translation,
            scale: [1.; 3],
        };
        self.camera
            .socket_view(endpoint, control)
            .map_err(|e| format!("Spring endpoint: {e}"))
    }
}
