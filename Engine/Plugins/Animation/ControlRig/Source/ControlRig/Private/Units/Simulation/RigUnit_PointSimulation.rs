use crate::cr_sim_linear_spring::FCRSimLinearSpring;
use crate::cr_sim_point_constraint::FCRSimPointConstraint;
use crate::cr_sim_point_container::FCRSimPointContainer;
use crate::cr_sim_point_force::FCRSimPointForce;
use crate::cr_sim_soft_collision::FCRSimSoftCollision;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library::{
    ERigVMSimPointIntegrateType, FRigVMFourPointBezier, FRigVMSimPoint,
};
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Debug visualization settings for FRigUnit_PointSimulation matching UE 6.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitPointSimulationDebugSettings {
    pub enabled: bool,
    pub scale: f32,
    pub collision_scale: f32,
    pub draw_points_as_spheres: bool,
    pub color: FRigVMLinearColor,
    pub world_offset: FTransform,
}

impl Default for FRigUnitPointSimulationDebugSettings {
    /// Initialize with UE 6 default blue debug color and collision scale `50.0`.
    fn default() -> Self {
        Self {
            enabled: false,
            scale: 1.0,
            collision_scale: 50.0,
            draw_points_as_spheres: false,
            color: FRigVMLinearColor::new(0.0, 0.0, 1.0, 1.0),
            world_offset: FTransform::identity(),
        }
    }
}

/// Bone target mapping driven by simulated point indices matching UE 6 FRigUnit_PointSimulation_BoneTarget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigUnitPointSimulationBoneTarget {
    pub bone: String,
    pub translation_point: i32,
    pub primary_aim_point: i32,
    pub secondary_aim_point: i32,
}

impl Default for FRigUnitPointSimulationBoneTarget {
    /// Initialize with unassigned point indices (`-1`).
    fn default() -> Self {
        Self {
            bone: String::new(),
            translation_point: -1,
            primary_aim_point: -1,
            secondary_aim_point: -1,
        }
    }
}

/// Persistent simulation state matching UE 6 FRigUnit_PointSimulation_WorkData.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitPointSimulationWorkData {
    pub simulation: FCRSimPointContainer,
    pub bone_indices: Vec<FCachedRigElement>,
}

/// Point-mass spring/collision solver rig unit matching UE 6 FRigUnit_PointSimulation.
#[derive(Debug, Clone)]
pub struct FRigUnitPointSimulation {
    pub points: Vec<FRigVMSimPoint>,
    pub links: Vec<FCRSimLinearSpring>,
    pub forces: Vec<FCRSimPointForce>,
    pub collision_volumes: Vec<FCRSimSoftCollision>,
    pub simulated_steps_per_second: f32,
    pub integrator_type: ERigVMSimPointIntegrateType,
    pub verlet_blend: f32,
    pub bone_targets: Vec<FRigUnitPointSimulationBoneTarget>,
    pub limit_local_position: bool,
    pub propagate_to_children: bool,
    pub primary_aim_axis: [f64; 3],
    pub secondary_aim_axis: [f64; 3],
    pub debug_settings: FRigUnitPointSimulationDebugSettings,
    pub bezier: FRigVMFourPointBezier,
    pub work_data: FRigUnitPointSimulationWorkData,
}

impl Default for FRigUnitPointSimulation {
    /// Initialize at 60 Hz Verlet integration with UE 6 default axes `(1,0,0)` / `(0,1,0)`.
    fn default() -> Self {
        Self {
            points: Vec::new(),
            links: Vec::new(),
            forces: Vec::new(),
            collision_volumes: Vec::new(),
            simulated_steps_per_second: 60.0,
            integrator_type: ERigVMSimPointIntegrateType::Verlet,
            verlet_blend: 4.0,
            bone_targets: Vec::new(),
            limit_local_position: true,
            propagate_to_children: true,
            primary_aim_axis: [1.0, 0.0, 0.0],
            secondary_aim_axis: [0.0, 1.0, 0.0],
            debug_settings: FRigUnitPointSimulationDebugSettings::default(),
            bezier: FRigVMFourPointBezier::default(),
            work_data: FRigUnitPointSimulationWorkData::default(),
        }
    }
}

impl FRigUnit for FRigUnitPointSimulation {
    /// Advance the point container simulation and write translated positions back to bone targets.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.points.is_empty() {
            return;
        }
        let sim = &mut self.work_data.simulation;
        sim.container.time_step = 1.0 / self.simulated_steps_per_second.clamp(1.0, 300.0);
        if sim.points.len() != self.points.len() {
            sim.reset();
            sim.points = self.points.clone();
            sim.springs = self.links.clone();
            sim.forces = self.forces.clone();
            sim.collision_volumes = self.collision_volumes.clone();
            sim.constraints = Vec::<FCRSimPointConstraint>::new();
        } else {
            for (dst, src) in sim.points.iter_mut().zip(self.points.iter()) {
                if src.mass <= 0.0 {
                    dst.position = src.position;
                    dst.mass = 0.0;
                }
            }
            sim.springs = self.links.clone();
            sim.forces = self.forces.clone();
            sim.collision_volumes = self.collision_volumes.clone();
        }
        match self.integrator_type {
            ERigVMSimPointIntegrateType::Verlet => {
                sim.step_verlet(context.delta_time, self.verlet_blend);
            }
            ERigVMSimPointIntegrateType::SemiExplicitEuler => {
                sim.step_semi_explicit_euler(context.delta_time);
            }
        }
        for (i, dst) in self.points.iter_mut().enumerate() {
            if let Some(interp) = sim.get_point_interpolated(i) {
                *dst = interp;
            }
        }
        for target in &self.bone_targets {
            if target.translation_point < 0 {
                continue;
            }
            let Some(pt) = self.points.get(target.translation_point as usize) else {
                continue;
            };
            let key = FRigElementKey::new(target.bone.clone(), ERigElementType::Bone);
            if let Some(idx) = context.hierarchy.index_of(&key) {
                let mut xf = context
                    .hierarchy
                    .get_transform(idx, ERigTransformType::CurrentGlobal);
                xf.translation = pt.position;
                context.hierarchy.set_transform(
                    idx,
                    xf,
                    ERigTransformType::CurrentGlobal,
                    self.propagate_to_children,
                );
            }
        }
    }
}
