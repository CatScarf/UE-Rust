use crate::render_graph_allocator::{FFrameArena, FRDGAllocator, RenderThreadToken};
use crate::render_graph_definitions as defs;
use crate::render_graph_parameter::FRDGPassSetup;
use crate::render_graph_pass as pass;
use crate::render_graph_resources as res;
use crate::render_graph_validation::FRDGUserValidation;
use defs::{ERDGPassFlags, ERHIAccess, FRDGPassHandle, FRDGResourceHandle};
use res::{ERDGResourceDesc, FRDGSubresourceState};
use std::marker::PhantomData;

pub struct FRDGBuilder<'graph, C> {
    arena: FFrameArena<'graph>,
    resources: Vec<res::FRDGViewableResource<'graph>>,
    passes: Vec<pass::FRDGPass<'graph, C>>,
    state_count: usize,
}

#[derive(Default, Clone, Copy)]
struct FResourceLifetime {
    first: Option<FRDGPassHandle>,
    last: Option<FRDGPassHandle>,
}

#[derive(Clone, Copy)]
struct FAllocation {
    occupant: FRDGResourceHandle,
    last: FRDGPassHandle,
    id: defs::FRDGAllocationHandle,
}

#[derive(Default, Clone, Copy)]
struct FBarrierState {
    state: FRDGSubresourceState,
    producer: Option<FRDGPassHandle>,
}

impl<C> FRDGBuilder<'_, C> {
    /// Create one generative registry and finish compilation before recording any work.
    pub fn execute(
        allocator: &mut FRDGAllocator,
        _owner: &RenderThreadToken<'_>,
        setup: impl for<'g> FnOnce(&mut FRDGBuilder<'g, C>) -> Result<(), String>,
        emit: impl for<'p> FnMut(pass::FRDGPassContext<'p>, C) -> Result<(), String>,
    ) -> Result<pass::FRDGExecutionStats, String> {
        allocator.frame(|arena| {
            let mut graph = FRDGBuilder {
                arena,
                resources: Vec::new(),
                passes: Vec::new(),
                state_count: 0,
            };
            setup(&mut graph).map_err(|e| format!("Set up render graph: {e}"))?;
            graph
                .compile()
                .map_err(|e| format!("Compile render graph: {e}"))?;
            graph
                .record(emit)
                .map_err(|e| format!("Execute render graph: {e}"))
        })
    }
}

impl<'graph, C> FRDGBuilder<'graph, C> {
    /// Borrow scratch storage that expires with this graph.
    pub fn allocator(&self) -> FFrameArena<'graph> {
        self.arena
    }

    /// Allocate one contiguous range of states for each registered resource.
    fn register(
        &mut self,
        name: &str,
        desc: ERDGResourceDesc,
        initial: Option<ERHIAccess>,
    ) -> Result<FRDGResourceHandle, String> {
        FRDGUserValidation::resource(name, desc).map_err(|e| format!("Register resource: {e}"))?;
        let id = FRDGResourceHandle::new(self.resources.len())
            .map_err(|e| format!("Register {name}: {e}"))?;
        let first_state = self.state_count;
        self.state_count = first_state
            .checked_add(desc.subresources() as usize)
            .ok_or_else(|| format!("Too many subresources registering {name}"))?;
        self.resources.push(res::FRDGViewableResource {
            name: self.arena.name(name),
            desc,
            initial,
            extracted: false,
            first_state,
        });
        Ok(id)
    }

    /// Create an uninitialized graph-owned texture.
    pub fn create_texture(
        &mut self,
        name: &str,
        desc: res::FRDGTextureDesc,
    ) -> Result<res::FRDGTextureRef<'graph>, String> {
        let id = self
            .register(name, ERDGResourceDesc::Texture(desc), None)
            .map_err(|e| format!("Create texture: {e}"))?;
        Ok(res::FRDGTextureRef {
            id,
            desc,
            brand: PhantomData,
        })
    }

    /// Register a persistent texture with its last known access.
    pub fn register_external_texture(
        &mut self,
        name: &str,
        desc: res::FRDGTextureDesc,
        initial: ERHIAccess,
    ) -> Result<res::FRDGTextureRef<'graph>, String> {
        let id = self
            .register(name, ERDGResourceDesc::Texture(desc), Some(initial))
            .map_err(|e| format!("Import texture: {e}"))?;
        Ok(res::FRDGTextureRef {
            id,
            desc,
            brand: PhantomData,
        })
    }

    /// Create a transient structured buffer.
    pub fn create_buffer(
        &mut self,
        name: &str,
        desc: res::FRDGBufferDesc,
    ) -> Result<res::FRDGBufferRef<'graph>, String> {
        let id = self
            .register(name, ERDGResourceDesc::Buffer(desc), None)
            .map_err(|e| format!("Create buffer: {e}"))?;
        Ok(res::FRDGBufferRef {
            id,
            desc,
            brand: PhantomData,
        })
    }

    /// Import uploaded data or prior-frame history.
    pub fn register_external_buffer(
        &mut self,
        name: &str,
        desc: res::FRDGBufferDesc,
        initial: ERHIAccess,
    ) -> Result<res::FRDGBufferRef<'graph>, String> {
        let id = self
            .register(name, ERDGResourceDesc::Buffer(desc), Some(initial))
            .map_err(|e| format!("Import buffer: {e}"))?;
        Ok(res::FRDGBufferRef {
            id,
            desc,
            brand: PhantomData,
        })
    }

    /// Keep the final producers of the requested texture alive past execution.
    pub fn queue_texture_extraction(&mut self, texture: res::FRDGTextureRef<'graph>) {
        self.resources[texture.id.index()].extracted = true;
    }

    /// Keep a buffer alive past its final scheduled access.
    pub fn queue_buffer_extraction(&mut self, buffer: res::FRDGBufferRef<'graph>) {
        self.resources[buffer.id.index()].extracted = true;
    }

    /// Collect access declarations in a scope that cannot return a pass view.
    pub fn add_pass(
        &mut self,
        name: &str,
        flags: ERDGPassFlags,
        setup: impl for<'p> FnOnce(&mut FRDGPassSetup<'p, 'graph>) -> Result<C, String>,
    ) -> Result<pass::FRDGPassRef<'graph>, String> {
        FRDGUserValidation::flags(name, flags).map_err(|e| format!("Declare pass: {e}"))?;
        let id =
            FRDGPassHandle::new(self.passes.len()).map_err(|e| format!("Register {name}: {e}"))?;
        let mut bindings = Default::default();
        let command = setup(&mut FRDGPassSetup {
            flags,
            bindings: &mut bindings,
            pass: PhantomData,
            graph: PhantomData,
        })
        .map_err(|e| format!("Bind {name}: {e}"))?;
        self.passes.push(pass::FRDGPass {
            name: self.arena.name(name),
            flags,
            bindings,
            command,
            producers: Default::default(),
            transitions: Default::default(),
            allocations: Default::default(),
            live: flags.contains(ERDGPassFlags::NEVER_CULL),
        });
        Ok(pass::FRDGPassRef {
            id,
            brand: PhantomData,
        })
    }

    /// Declare ordering for side effects that are invisible to the resource tracker.
    pub fn add_pass_dependency(
        &mut self,
        producer: pass::FRDGPassRef<'graph>,
        consumer: pass::FRDGPassRef<'graph>,
    ) -> Result<(), String> {
        if producer.id >= consumer.id {
            return Err(format!(
                "Invalid RDG edge {:?} -> {:?}",
                producer.id, consumer.id
            ));
        }
        self.passes[consumer.id.index()].dependency(producer.id);
        Ok(())
    }

    /// Find preceding producers for each plane and retain externally visible writes.
    fn collect_dependencies(&mut self) -> Result<(), String> {
        let states = self.arena.fill(
            self.state_count,
            res::FRDGProducerStatesByPipeline::default(),
        );
        for (index, node) in self.passes.iter_mut().enumerate() {
            let id = FRDGPassHandle::new(index).map_err(|e| format!("Track {}: {e}", node.name))?;
            let pipe = node.flags.pipeline() as usize;
            for n in 0..node.bindings.len() {
                let binding = node.bindings[n];
                let resource = self.resources[binding.resource.index()];
                let queues =
                    &mut states[resource.first_state + binding.subresource as usize].queues;
                if binding.requires_input
                    && resource.initial.is_none()
                    && queues.iter().all(|q| q.writer.is_none())
                {
                    return Err(format!(
                        "{} reads uninitialized {} plane {}",
                        node.name, resource.name, binding.subresource
                    ));
                }
                for producer in queues.iter().filter_map(|q| q.writer) {
                    node.dependency(producer);
                }
                if binding.access.writable() {
                    if let Some(reader) = queues[1 - pipe].reader {
                        node.dependency(reader);
                    }
                    queues[pipe] = res::FRDGProducerState {
                        writer: Some(id),
                        reader: None,
                    };
                    node.live |= resource.initial.is_some();
                } else {
                    queues[pipe].reader = Some(id);
                }
            }
        }
        for resource in self.resources.iter().filter(|r| r.extracted) {
            let end = resource.first_state + resource.desc.subresources() as usize;
            let mut initialized = resource.initial.is_some();
            for state in &states[resource.first_state..end] {
                for writer in state.queues.iter().filter_map(|q| q.writer) {
                    initialized = true;
                    self.passes[writer.index()].live = true;
                }
            }
            if !initialized {
                return Err(format!("Extraction of {} has no producer", resource.name));
            }
        }
        Ok(())
    }

    /// Mark the transitive producer closure in reverse topological order.
    fn cull_passes(&mut self) {
        for index in (0..self.passes.len()).rev() {
            let (earlier, current) = self.passes.split_at_mut(index);
            if current[0].live {
                for producer in &current[0].producers {
                    earlier[producer.index()].live = true;
                }
            }
        }
    }

    /// Determine the first and last real uses after culling.
    fn lifetimes(&self) -> Result<&'graph [FResourceLifetime], String> {
        let lifetime = self
            .arena
            .fill(self.resources.len(), FResourceLifetime::default());
        for (index, node) in self.passes.iter().enumerate().filter(|(_, p)| p.live) {
            let id = FRDGPassHandle::new(index)
                .map_err(|e| format!("Lifetime of {}: {e}", node.name))?;
            for binding in &node.bindings {
                let range = &mut lifetime[binding.resource.index()];
                range.first.get_or_insert(id);
                range.last = Some(id);
            }
        }
        Ok(lifetime)
    }

    /// Recycle compatible storage only when the prior use has retired on the same queue.
    fn allocate_transients(&mut self) -> Result<(), String> {
        let ranges = self
            .lifetimes()
            .map_err(|e| format!("Plan transient ranges: {e}"))?;
        let single_queue = !self
            .passes
            .iter()
            .any(|p| p.live && p.flags.contains(ERDGPassFlags::ASYNC_COMPUTE));
        let mut pools =
            hashbrown::HashMap::<ERDGResourceDesc, smallvec::SmallVec<[FAllocation; 2]>>::new();
        let mut next_id = 0;
        let allocated = self.arena.fill(self.resources.len(), false);
        for (index, node) in self.passes.iter_mut().enumerate().filter(|(_, p)| p.live) {
            for binding in &node.bindings {
                let resource = binding.resource;
                let slot = resource.index();
                let info = self.resources[slot];
                if info.initial.is_some() || info.extracted || allocated[slot] {
                    continue;
                }
                let (Some(first), Some(last)) = (ranges[slot].first, ranges[slot].last) else {
                    return Err(format!(
                        "Missing lifetime for {} at pass {index}",
                        info.name
                    ));
                };
                let slots = pools.entry(info.desc).or_default();
                let (id, previous) = if let Some(old) = slots
                    .iter_mut()
                    .find(|old| single_queue && old.last < first)
                {
                    let previous = std::mem::replace(&mut old.occupant, resource);
                    old.last = last;
                    (old.id, Some(previous))
                } else {
                    let id = defs::FRDGAllocationHandle::new(next_id)
                        .map_err(|e| format!("Allocate {}: {e}", info.name))?;
                    next_id += 1;
                    slots.push(FAllocation {
                        occupant: resource,
                        last,
                        id,
                    });
                    (id, None)
                };
                node.allocations.push(pass::FRDGTransientAllocation {
                    id,
                    resource,
                    previous,
                    first,
                    last,
                });
                allocated[slot] = true;
            }
        }
        Ok(())
    }

    /// Accumulate compatible read masks back to the first pass of each barrier interval.
    fn merge_accesses(&self) -> &'graph [FRDGSubresourceState] {
        let count = self
            .passes
            .iter()
            .filter(|p| p.live)
            .map(|p| p.bindings.len())
            .sum();
        let merged = self.arena.fill(count, FRDGSubresourceState::default());
        let next = self
            .arena
            .fill(self.state_count, None::<FRDGSubresourceState>);
        let mut cursor = count;
        for node in self.passes.iter().rev().filter(|p| p.live) {
            for binding in node.bindings.iter().rev() {
                let info = self.resources[binding.resource.index()];
                let following = &mut next[info.first_state + binding.subresource as usize];
                let mut state = FRDGSubresourceState {
                    access: binding.access,
                    pipeline: node.flags.pipeline(),
                };
                if let Some(after) = *following
                    && state.is_merge_allowed(after)
                {
                    state.access |= after.access;
                }
                *following = Some(state);
                cursor -= 1;
                merged[cursor] = state;
            }
        }
        merged
    }

    /// Generate producer-to-consumer transitions and retain same-state UAV ordering.
    fn collect_barriers(&mut self) -> Result<(), String> {
        let merged = self.merge_accesses();
        let previous = self.arena.fill(self.state_count, FBarrierState::default());
        for resource in &self.resources {
            if let Some(initial) = resource.initial {
                let end = resource.first_state + resource.desc.subresources() as usize;
                for plane in &mut previous[resource.first_state..end] {
                    plane.state.access = initial;
                }
            }
        }
        let mut cursor = 0;
        for (index, node) in self.passes.iter_mut().enumerate().filter(|(_, p)| p.live) {
            let id =
                FRDGPassHandle::new(index).map_err(|e| format!("Transition {}: {e}", node.name))?;
            for n in 0..node.bindings.len() {
                let binding = node.bindings[n];
                let info = self.resources[binding.resource.index()];
                let prior = &mut previous[info.first_state + binding.subresource as usize];
                let mut after = merged[cursor];
                cursor += 1;
                if prior.producer.is_some()
                    && prior.state.is_merge_allowed(after)
                    && prior.state.access.contains(after.access)
                {
                    after = prior.state;
                }
                if prior.state.requires_transition(after) {
                    node.transition(pass::FRDGTransition {
                        resource: binding.resource,
                        first_subresource: binding.subresource,
                        count: 1,
                        before: prior.state,
                        after,
                        producer: prior.producer,
                    });
                }
                *prior = FBarrierState {
                    state: after,
                    producer: Some(id),
                };
            }
        }
        Ok(())
    }

    /// Validate and construct a complete plan before invoking backend callbacks.
    fn compile(&mut self) -> Result<(), String> {
        self.collect_dependencies()
            .map_err(|e| format!("Resolve producers: {e}"))?;
        self.cull_passes();
        self.allocate_transients()
            .map_err(|e| format!("Allocate resources: {e}"))?;
        self.collect_barriers()
            .map_err(|e| format!("Compile transitions: {e}"))
    }

    /// Consume each live command once, exposing only this pass's execution metadata.
    fn record(
        self,
        mut emit: impl for<'p> FnMut(pass::FRDGPassContext<'p>, C) -> Result<(), String>,
    ) -> Result<pass::FRDGExecutionStats, String> {
        let mut stats = pass::FRDGExecutionStats {
            registered: self.passes.len(),
            ..Default::default()
        };
        let pipelines = self
            .arena
            .fill(self.passes.len(), defs::ERHIPipeline::Graphics);
        for (index, node) in self.passes.into_iter().enumerate() {
            if !node.live {
                stats.culled += 1;
                continue;
            }
            let handle =
                FRDGPassHandle::new(index).map_err(|e| format!("Record {}: {e}", node.name))?;
            let pipe = node.flags.pipeline();
            pipelines[index] = pipe;
            stats.executed += 1;
            stats.cross_pipeline_dependencies += node
                .producers
                .iter()
                .filter(|id| pipelines[id.index()] != pipe)
                .count();
            stats.transitions += node.transitions.len();
            for slot in &node.allocations {
                if slot.previous.is_some() {
                    stats.aliases += 1;
                } else {
                    stats.transient_allocations += 1;
                }
            }
            let context = pass::FRDGPassContext {
                resources: &self.resources,
                name: node.name,
                handle,
                flags: node.flags,
                bindings: &node.bindings,
                producers: &node.producers,
                transitions: &node.transitions,
                allocations: &node.allocations,
                brand: PhantomData,
            };
            emit(context, node.command).map_err(|e| format!("Record {}: {e}", node.name))?;
        }
        Ok(stats)
    }
}
