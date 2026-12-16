use ue_core::transform::FTransform;

/// Scene component descriptor inspected by `FNiagaraActorSceneComponentUtils`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraSceneStaticMeshNode {
    pub component_id: u64,
    pub static_mesh_id: Option<u64>,
    pub primitive_scene_id: u32,
    pub component_to_world: FTransform,
    pub instance_transforms: Vec<FTransform>,
    pub physics_linear_velocity: [f64; 3],
    pub lod_override_color_counts: Vec<usize>,
}

impl Default for FNiagaraSceneStaticMeshNode {
    /// Construct a default static mesh component node with identity world transform.
    fn default() -> Self {
        Self {
            component_id: 0,
            static_mesh_id: None,
            primitive_scene_id: 0,
            component_to_world: FTransform::identity(),
            instance_transforms: Vec::new(),
            physics_linear_velocity: [0.0; 3],
            lod_override_color_counts: Vec::new(),
        }
    }
}

/// Actor container holding scene components and optional parent actor chain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSceneActorDesc {
    pub actor_id: u64,
    pub is_static_mesh_actor: bool,
    pub root_static_mesh_component: Option<FNiagaraSceneStaticMeshNode>,
    pub components: Vec<FNiagaraSceneStaticMeshNode>,
    pub parent_actor_id: Option<u64>,
}

/// Object candidate passed into `ResolveStaticMesh(UObject* ObjectFrom, ...)`.
#[derive(Clone, Debug)]
pub enum FStaticMeshResolveSource<'a> {
    Actor(&'a FNiagaraSceneActorDesc, &'a [FNiagaraSceneActorDesc]),
    StaticMeshComponent(&'a FNiagaraSceneStaticMeshNode),
    StaticMeshAsset(u64),
}

/// Resolved `(component_id, static_mesh_id)` pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FResolvedStaticMeshRef {
    pub component_id: Option<u64>,
    pub static_mesh_id: Option<u64>,
}

/// Scene component lookup helper matching UE `FNiagaraActorSceneComponentUtils`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraActorSceneComponentUtils {
    pub owner_component_id: Option<u64>,
}

impl FNiagaraActorSceneComponentUtils {
    /// Find a valid static mesh component on an actor or optionally its parent chain (`FindStaticMeshComponent`).
    pub fn find_static_mesh_component<'a>(
        actor: &'a FNiagaraSceneActorDesc,
        all_actors: &'a [FNiagaraSceneActorDesc],
        recurse_parents: bool,
    ) -> Option<&'a FNiagaraSceneStaticMeshNode> {
        if actor.is_static_mesh_actor
            && let Some(ref root_comp) = actor.root_static_mesh_component
        {
            return Some(root_comp);
        }
        let mut current = Some(actor);
        while let Some(a) = current {
            if let Some(comp) = a.components.iter().find(|c| c.static_mesh_id.is_some()) {
                return Some(comp);
            }
            if recurse_parents {
                current = a
                    .parent_actor_id
                    .and_then(|pid| all_actors.iter().find(|cand| cand.actor_id == pid));
            } else {
                break;
            }
        }
        None
    }

    /// Resolve static mesh from attach chain, outer component, or root actor (`ResolveStaticMesh`).
    pub fn resolve_static_mesh_from_hierarchy(
        attach_chain: &[FNiagaraSceneStaticMeshNode],
        outer_component: Option<&FNiagaraSceneStaticMeshNode>,
        root_actor: Option<&FNiagaraSceneActorDesc>,
        all_actors: &[FNiagaraSceneActorDesc],
        recurse_parents: bool,
    ) -> FResolvedStaticMeshRef {
        if let Some(parent) = attach_chain.first() {
            return FResolvedStaticMeshRef {
                component_id: Some(parent.component_id),
                static_mesh_id: parent.static_mesh_id,
            };
        }
        if let Some(outer) = outer_component {
            return FResolvedStaticMeshRef {
                component_id: Some(outer.component_id),
                static_mesh_id: outer.static_mesh_id,
            };
        }
        if let Some(actor) = root_actor
            && let Some(comp) = Self::find_static_mesh_component(actor, all_actors, recurse_parents)
        {
            return FResolvedStaticMeshRef {
                component_id: Some(comp.component_id),
                static_mesh_id: comp.static_mesh_id,
            };
        }
        FResolvedStaticMeshRef::default()
    }

    /// Resolve static mesh from an explicit object source (`ResolveStaticMesh(ObjectFrom, ...)`).
    pub fn resolve_static_mesh_from_object(
        source: FStaticMeshResolveSource<'_>,
        recurse_parents: bool,
    ) -> FResolvedStaticMeshRef {
        match source {
            FStaticMeshResolveSource::Actor(actor, all_actors) => {
                if let Some(comp) =
                    Self::find_static_mesh_component(actor, all_actors, recurse_parents)
                {
                    FResolvedStaticMeshRef {
                        component_id: Some(comp.component_id),
                        static_mesh_id: comp.static_mesh_id,
                    }
                } else {
                    FResolvedStaticMeshRef::default()
                }
            }
            FStaticMeshResolveSource::StaticMeshComponent(comp) => FResolvedStaticMeshRef {
                component_id: Some(comp.component_id),
                static_mesh_id: comp.static_mesh_id,
            },
            FStaticMeshResolveSource::StaticMeshAsset(mesh_id) => FResolvedStaticMeshRef {
                component_id: None,
                static_mesh_id: Some(mesh_id),
            },
        }
    }

    /// Extract component transform and ISM instance transforms (`GetStaticMeshTransforms`).
    pub fn get_static_mesh_transforms(
        comp: &FNiagaraSceneStaticMeshNode,
    ) -> (FTransform, Vec<FTransform>) {
        (comp.component_to_world, comp.instance_transforms.clone())
    }

    /// Return override vertex color count for `lod_index` (`GetStaticMeshOverrideColors`).
    pub fn get_static_mesh_override_color_count(
        comp: &FNiagaraSceneStaticMeshNode,
        lod_index: usize,
    ) -> Option<usize> {
        comp.lod_override_color_counts.get(lod_index).copied()
    }

    /// Return primitive scene ID (`GetPrimitiveSceneId`).
    pub fn get_primitive_scene_id(comp: Option<&FNiagaraSceneStaticMeshNode>) -> u32 {
        comp.map_or(0, |c| c.primitive_scene_id)
    }

    /// Return physics linear velocity (`GetPhysicsLinearVelocity`).
    pub fn get_physics_linear_velocity(comp: Option<&FNiagaraSceneStaticMeshNode>) -> [f64; 3] {
        comp.map_or([0.0, 0.0, 0.0], |c| c.physics_linear_velocity)
    }
}
