use crate::render_graph_definitions as defs;
use crate::render_graph_parameter::{FParameters, FRDGParameter};
use crate::render_graph_resources::{FGraphBrand, FRDGSubresourceState};
use smallvec::SmallVec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRDGPassRef<'graph> {
    pub(crate) id: defs::FRDGPassHandle,
    pub(crate) brand: FGraphBrand<'graph>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRDGTransition {
    pub resource: defs::FRDGResourceHandle,
    pub first_subresource: u32,
    pub count: u32,
    pub before: FRDGSubresourceState,
    pub after: FRDGSubresourceState,
    pub producer: Option<defs::FRDGPassHandle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRDGTransientAllocation {
    pub id: defs::FRDGAllocationHandle,
    pub resource: defs::FRDGResourceHandle,
    pub previous: Option<defs::FRDGResourceHandle>,
    pub first: defs::FRDGPassHandle,
    pub last: defs::FRDGPassHandle,
}

pub(crate) struct FRDGPass<'graph, C> {
    pub name: &'graph str,
    pub flags: defs::ERDGPassFlags,
    pub bindings: FParameters,
    pub producers: SmallVec<[defs::FRDGPassHandle; 4]>,
    pub transitions: SmallVec<[FRDGTransition; 4]>,
    pub allocations: SmallVec<[FRDGTransientAllocation; 2]>,
    pub live: bool,
    pub command: C,
}

impl<C> FRDGPass<'_, C> {
    /// Preserve insertion order while deduplicating multi-resource dependencies.
    pub fn dependency(&mut self, producer: defs::FRDGPassHandle) {
        if !self.producers.contains(&producer) {
            self.producers.push(producer);
        }
    }

    /// Batch adjacent planes with identical queue handoffs and access masks.
    pub fn transition(&mut self, transition: FRDGTransition) {
        if let Some(last) = self.transitions.last_mut()
            && last.first_subresource + last.count == transition.first_subresource
            && last.resource == transition.resource
            && last.before == transition.before
            && last.after == transition.after
            && last.producer == transition.producer
        {
            last.count += transition.count;
        } else {
            self.transitions.push(transition);
        }
    }
}

pub struct FRDGPassContext<'pass> {
    pub(crate) resources: &'pass [crate::render_graph_resources::FRDGViewableResource<'pass>],
    pub name: &'pass str,
    pub handle: defs::FRDGPassHandle,
    pub flags: defs::ERDGPassFlags,
    pub bindings: &'pass [FRDGParameter],
    pub producers: &'pass [defs::FRDGPassHandle],
    pub transitions: &'pass [FRDGTransition],
    pub allocations: &'pass [FRDGTransientAllocation],
    pub(crate) brand: FGraphBrand<'pass>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRDGExecutionStats {
    pub registered: usize,
    pub executed: usize,
    pub culled: usize,
    pub transitions: usize,
    pub transient_allocations: usize,
    pub aliases: usize,
    pub cross_pipeline_dependencies: usize,
}
