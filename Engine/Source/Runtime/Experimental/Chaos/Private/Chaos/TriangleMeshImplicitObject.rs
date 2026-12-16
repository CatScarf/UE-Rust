#[path = "ConvexBuilder.rs"]
pub mod convex_builder;
#[path = "Collision/ConvexTriangleSweep.rs"]
mod convex_sweep;
#[path = "../../Public/Chaos/GJK.rs"]
mod gjk;
pub use convex_sweep::FConvexSweep;
#[path = "Collision/MTD.rs"]
mod mtd;
pub use mtd::FMTDResult;
#[path = "../../Public/Chaos/AABBTree.rs"]
pub mod aabb_tree;
#[path = "../../Public/Chaos/BoundingVolume.rs"]
pub mod bounding_volume;
#[path = "../../Public/Chaos/BoundingVolumeHierarchy.rs"]
pub mod bounding_volume_hierarchy;
#[path = "../../Public/Chaos/Box.rs"]
pub mod box3;
#[path = "../../Public/Chaos/BVHParticles.rs"]
pub mod bvh_particles;
#[path = "../../Public/Chaos/Capsule.rs"]
pub mod capsule;
#[path = "CollisionOneShotManifolds.rs"]
pub mod collision_one_shot_manifolds;
#[path = "../../Public/Chaos/Convex.rs"]
pub mod convex;
#[path = "../../Public/Chaos/Island/IslandManager.rs"]
pub mod island_manager;
#[path = "../../Public/Chaos/ParticleHandle.rs"]
pub mod particle_handle;
#[path = "../../Public/Chaos/PBDRigidsEvolution.rs"]
pub mod pbd_rigids_evolution;
#[path = "TriangleMeshRaycast.rs"]
mod raycast;
pub use aabb_tree::{FAABBTree, FAABBTreeConfig, FAABBTreeStats, TAABBTree};
pub use bounding_volume::{FAABB3, FAABBRaycast, FImplicitSphere3};
pub use bounding_volume_hierarchy::{FBVHNode, TBoundingVolumeHierarchy};
pub use box3::FImplicitBox3;
pub use bvh_particles::FBVHParticles;
pub use collision_one_shot_manifolds::{FCollisionShape, FContactPoint, FContactPointManifold};
pub use convex::FConvex;
pub use island_manager::{FPBDIsland, FPBDIslandManager};
pub use particle_handle::{FPBDRigidParticle, FPBDRigidParticles};
pub use pbd_rigids_evolution::FPBDRigidsEvolution;
#[path = "PBDJointConstraintUtilities.rs"]
mod pbd_joint_constraint_utilities;
#[path = "../../Public/Chaos/PBDJointConstraints.rs"]
pub mod pbd_joint_constraints;
#[path = "Joint/PBDJointSolverGaussSeidel.rs"]
pub mod pbd_joint_solver_gauss_seidel;
pub use pbd_joint_constraints::{
    EJointMotionType, FPBDJointConstraint, FPBDJointConstraints, FPBDJointSettings,
};
pub use pbd_joint_constraints::{FPBDJointSolverSettings, FPBDJointState};
pub use pbd_joint_solver_gauss_seidel::{FPBDJointSolver, solve_joint_constraints};
#[path = "ClusterUnionStressSolver.rs"]
pub mod cluster_union_stress_solver;
#[path = "../../Public/Chaos/Defines.rs"]
pub mod defines;
#[path = "../../Public/Chaos/PBDBendingConstraints.rs"]
pub mod pbd_bending_constraints;
#[path = "PBDEvolution.rs"]
pub mod pbd_evolution;
#[path = "../../Public/Chaos/PBDLongRangeConstraints.rs"]
pub mod pbd_long_range_constraints;
pub use cluster_union_stress_solver::{
    FClusterUnionStressSolver, FConnectionEvalResult, FNodeEvalResult,
};
pub use defines::FChaosPhysicsMaterialStrength;
pub use pbd_bending_constraints::FPBDBendingConstraints;
pub use pbd_evolution::FPBDEvolution;
pub use pbd_long_range_constraints::{FPBDLongRangeConstraints, FTether};
#[path = "../../Public/Chaos/CCDUtilities.rs"]
pub mod ccd_utilities;
#[path = "../../Public/Chaos/Character/CharacterGroundConstraint.rs"]
pub mod character_ground_constraint;
#[path = "../../Public/Chaos/Character/CharacterGroundConstraintSettings.rs"]
pub mod character_ground_constraint_settings;
#[path = "Character/CharacterGroundConstraintSolver.rs"]
pub mod character_ground_constraint_solver;
#[path = "../../Public/Chaos/CollisionFilterData.rs"]
pub mod collision_filter_data;
pub use ccd_utilities::{FCCDConstraint, FCCDHelpers, FCCDManager, FCCDParticle};
pub use character_ground_constraint::FCharacterGroundConstraint;
pub use character_ground_constraint_settings::{
    FCharacterGroundConstraintDynamicData, FCharacterGroundConstraintSettings,
};
pub use character_ground_constraint_solver::FCharacterGroundConstraintSolver;
#[path = "../../Public/Chaos/ClusterCreationParameters.rs"]
pub mod cluster_creation_parameters;
#[path = "ClusterUnionManager.rs"]
pub mod cluster_union_manager;
#[path = "../../Public/Chaos/PBDRigidClusteredParticles.rs"]
pub mod pbd_clustered_particles;
#[path = "PBDRigidClustering.rs"]
pub mod pbd_rigid_clustering;
#[path = "PBDRigidClusteringAlgo.rs"]
pub mod pbd_rigid_clustering_algo;
#[path = "../../Public/Chaos/PBDRigidClusteringTypes.rs"]
pub mod pbd_rigid_clustering_types;
pub use cluster_creation_parameters::{EConnectionMethod, FClusterCreationParameters};
pub use cluster_union_manager::{FClusterUnion, FClusterUnionManager};
pub use pbd_clustered_particles::FConnectivityEdge;
pub use pbd_rigid_clustering::{FClusterDestoryParameters, FRigidClustering};
pub use pbd_rigid_clustering_types::EDamageEvaluationModel;
#[path = "../../Public/Chaos/Collision/BasicBroadPhase.rs"]
pub mod basic_broad_phase;
#[path = "BlendedXPBDCorotatedConstraints.rs"]
pub mod blended_xpbd_corotated_constraints;
#[path = "../../Public/Chaos/Collision/CapsuleConvexContactPoint.rs"]
pub mod capsule_convex_contact_point;
#[path = "Collision/CapsuleTriangleContactPoint.rs"]
pub mod capsule_triangle_contact_point;
#[path = "ChaosMarshallingManager.rs"]
pub mod chaos_marshalling_manager;
#[path = "Collision/CollisionConstraintAllocator.rs"]
pub mod collision_constraint_allocator;
#[path = "../../Public/Chaos/Collision/CollisionConstraintFlags.rs"]
pub mod collision_constraint_flags;
#[path = "../../Public/Chaos/Collision/CollisionContext.rs"]
pub mod collision_context;
#[path = "../../Public/Chaos/Collision/CollisionFilter.rs"]
pub mod collision_filter;
#[path = "../../Public/Chaos/Collision/CollisionKeys.rs"]
pub mod collision_keys;
#[path = "../../Public/Chaos/Collision/CollisionPruning.rs"]
pub mod collision_pruning;
#[path = "../../Public/Chaos/Collision/CollisionVisitor.rs"]
pub mod collision_visitor;

#[path = "../../Public/Chaos/Collision/ContactPoint.rs"]
pub mod contact_point;
#[path = "Collision/ContactPointsMiscShapes.rs"]
pub mod contact_points_misc_shapes;
#[path = "../../Public/Chaos/Collision/ConvexContactPoint.rs"]
pub mod convex_contact_point;
#[path = "../../Public/Chaos/Collision/ConvexContactPointUtilities.rs"]
pub mod convex_contact_point_utilities;
#[path = "../../Public/Chaos/Collision/ConvexFeature.rs"]
pub mod convex_feature;
#[path = "Collision/ConvexTriangleContactPoint.rs"]
pub mod convex_triangle_contact_point;
#[path = "../../Public/Chaos/Cylinder.rs"]
pub mod cylinder;
#[path = "../../Public/Chaos/EPA.rs"]
pub mod epa;
#[path = "../../Public/Chaos/ExternalCollisionData.rs"]
pub mod external_collision_data;
#[path = "GeometryParticles.rs"]
pub mod geometry_particles;
#[path = "GeometryQueries.rs"]
pub mod geometry_queries;
#[path = "Collision/GJKContactPointSwept.rs"]
pub mod gjk_contact_point_swept;
#[path = "../../Public/Chaos/GJKRaycast.rs"]
pub mod gjk_raycast;
#[path = "../../Public/Chaos/GJKShape.rs"]
pub mod gjk_shape;
#[path = "../../Public/Chaos/GJKSimplexData.rs"]
pub mod gjk_simplex_data;
#[path = "../../Public/Chaos/HeightField.rs"]
pub mod height_field;
#[path = "../../Public/Chaos/ImplicitObjectScaled.rs"]
pub mod implicit_object_scaled;
#[path = "../../Public/Chaos/ImplicitObjectTransformed.rs"]
pub mod implicit_object_transformed;
#[path = "../../Public/Chaos/ImplicitObjectUnion.rs"]
pub mod implicit_object_union;
#[path = "../../Public/Chaos/KinematicTargets.rs"]
pub mod kinematic_targets;
#[path = "MassProperties.rs"]
pub mod mass_properties;
#[path = "Collision/ParticlePairMidPhase.rs"]
pub mod particle_pair_mid_phase;
#[path = "PBDAnimDriveConstraint.rs"]
pub mod pbd_anim_drive_constraint;
#[path = "PBDAxialSpringConstraints.rs"]
pub mod pbd_axial_spring_constraints;
#[path = "PBDCollisionConstraints.rs"]
pub mod pbd_collision_constraints;
#[path = "../../Public/Chaos/PBDCollisionConstraintsUtil.rs"]
pub mod pbd_collision_constraints_util;
#[path = "../../Public/Chaos/PBDCollisionSpringConstraints.rs"]
pub mod pbd_collision_spring_constraints;
#[path = "PBDPositionConstraints.rs"]
pub mod pbd_position_constraints;
#[path = "PBDRigidDynamicSpringConstraints.rs"]
pub mod pbd_rigid_dynamic_spring_constraints;
#[path = "../../Public/Chaos/PBDShapeConstraints.rs"]
pub mod pbd_shape_constraints;
#[path = "PBDSphericalConstraint.rs"]
pub mod pbd_spherical_constraint;
#[path = "PBDSpringConstraints.rs"]
pub mod pbd_spring_constraints;
#[path = "../../Public/Chaos/PBDSuspensionConstraintTypes.rs"]
pub mod pbd_suspension_constraint_types;
#[path = "PBDSuspensionConstraints.rs"]
pub mod pbd_suspension_constraints;
#[path = "../../Public/Chaos/PBDVolumeConstraint.rs"]
pub mod pbd_volume_constraint;
#[path = "../../Public/Chaos/PerCellGravity.rs"]
pub mod per_cell_gravity;
#[path = "../../Public/Chaos/PerParticleDampVelocity.rs"]
pub mod per_particle_damp_velocity;
#[path = "../../Public/Chaos/PerParticleExternalForces.rs"]
pub mod per_particle_external_forces;
#[path = "../../Public/Chaos/PerParticlePBDGroundConstraint.rs"]
pub mod per_particle_pbd_ground_constraint;
#[path = "../../Public/Chaos/SoftsSimulationSpace.rs"]
pub mod softs_simulation_space;

#[path = "../../Public/Chaos/PerParticleEulerStepVelocity.rs"]
pub mod per_particle_euler_step_velocity;
#[path = "../../Public/Chaos/PerParticleGravity.rs"]
pub mod per_particle_gravity;
#[path = "../../Public/Chaos/PerParticleInitForce.rs"]
pub mod per_particle_init_force;
#[path = "../../Public/Chaos/PerParticlePBDEulerStep.rs"]
pub mod per_particle_pbdeuler_step;
#[path = "Framework/PhysicsSolverBase.rs"]
pub mod physics_solver_base;
#[path = "../../Public/Chaos/Plane.rs"]
pub mod plane;
#[path = "../../Public/Chaos/Collision/SimRaycast.rs"]
pub mod sim_raycast;

#[path = "../../Public/Chaos/Collision/SimSweep.rs"]
pub mod sim_sweep;
#[path = "../../Public/Chaos/Simplex.rs"]
pub mod simplex;
#[path = "../../Public/Chaos/Evolution/SimulationSpace.rs"]
pub mod simulation_space;
#[path = "../../Public/Chaos/SpatialAccelerationCollection.rs"]
pub mod spatial_acceleration_collection;
#[path = "../../Public/Chaos/Sphere.rs"]
pub mod sphere;
#[path = "../../Public/Chaos/Collision/SphereConvexContactPoint.rs"]
pub mod sphere_convex_contact_point;
#[path = "Collision/SphereTriangleContactPoint.rs"]
pub mod sphere_triangle_contact_point;
#[path = "../../Public/Chaos/Collision/StatsData.rs"]
pub mod stats_data;
#[path = "../../Public/Chaos/Triangle.rs"]
pub mod triangle;
#[path = "VelocityField.rs"]
pub mod velocity_field;
#[path = "XPBDAnisotropicBendingConstraints.rs"]
pub mod xpbd_anisotropic_bending_constraints;
#[path = "XPBDBendingConstraints.rs"]
pub mod xpbd_bending_constraints;
#[path = "XPBDCorotatedConstraints.rs"]
pub mod xpbd_corotated_constraints;
#[path = "XPBDSpringConstraints.rs"]
pub mod xpbd_spring_constraints;
#[path = "XPBDStretchBiasElementConstraints.rs"]
pub mod xpbd_stretch_bias_element_constraints;

#[path = "../../Public/Chaos/PBDStiffness.rs"]
pub mod pbd_stiffness;
#[path = "SoftsEvolution.rs"]
pub mod softs_evolution;
#[path = "SoftsEvolutionLinearSystem.rs"]
pub mod softs_evolution_linear_system;

use geometry_core::TMeshAABBTree3;

#[derive(Clone, Copy, Debug)]
pub struct FCapsule {
    pub radius: f64,
    pub half_height: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct FHit {
    pub distance: f64,
    pub normal: [f64; 3],
    pub impact_normal: [f64; 3],
}

impl FHit {
    /// Prefer the face opposing motion when a sweep touches two sides of a shared edge.
    pub fn precedes(&self, other: Self, direction: [f64; 3]) -> bool {
        if (self.distance - other.distance).abs() > 1e-6 {
            return self.distance < other.distance;
        }
        let approach = |hit: Self| {
            hit.impact_normal
                .into_iter()
                .zip(direction)
                .map(|(n, d)| n * d)
                .sum::<f64>()
        };
        approach(*self) < approach(other)
    }
}

pub struct FTriangleMeshImplicitObject<'a> {
    pub tree: &'a TMeshAABBTree3,
    pub faces: &'a [[[f32; 3]; 3]],
}

impl FTriangleMeshImplicitObject<'_> {
    /// Traverse the expanded hierarchy and retain the first blocking capsule contact.
    pub fn sweep_geom(
        &self,
        capsule: FCapsule,
        origin: [f64; 3],
        direction: [f64; 3],
        length: f64,
    ) -> Option<FHit> {
        self.sweep_filtered(capsule, origin, direction, length, |_| true)
    }

    /// Reject faces belonging to non-blocking components before the narrow phase.
    pub fn sweep_filtered(
        &self,
        capsule: FCapsule,
        origin: [f64; 3],
        direction: [f64; 3],
        length: f64,
        accept: impl Fn(usize) -> bool,
    ) -> Option<FHit> {
        if !(capsule.radius > 0.
            && capsule.half_height >= capsule.radius
            && length >= 0.
            && length.is_finite())
        {
            return None;
        }
        let norm = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !norm.is_finite() || norm == 0. {
            return None;
        }
        let dir = direction.map(|v| v / norm);
        let mut nearest = None;
        let mut limit = length;
        self.tree.sweep(
            origin.map(|x| x as f32),
            dir.map(|x| x as f32),
            [
                capsule.radius as f32,
                capsule.radius as f32,
                capsule.half_height as f32,
            ],
            length as f32,
            |id| {
                if accept(id)
                    && let Some(face) = self.faces.get(id)
                    && let Some(hit) =
                        gjk::raycast(capsule, origin, dir, limit, face.map(|v| v.map(f64::from)))
                    && nearest.is_none_or(|old: FHit| hit.precedes(old, dir))
                {
                    nearest = Some(hit);
                    limit = hit.distance;
                }
                limit as f32
            },
        );
        nearest
    }
}
