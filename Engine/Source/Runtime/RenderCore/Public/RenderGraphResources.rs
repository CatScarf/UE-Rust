use crate::render_graph_definitions::{
    ERHIAccess, ERHIPipeline, FRDGPassHandle, FRDGResourceHandle,
};
use std::marker::PhantomData;

pub(crate) type FGraphBrand<'graph> = PhantomData<fn(&'graph ()) -> &'graph ()>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRDGTextureDesc {
    pub extent: [u32; 3],
    pub mip_count: u8,
    pub array_size: u16,
    pub format: &'static str,
}

impl FRDGTextureDesc {
    /// Describe one renderable 2D surface.
    pub const fn texture_2d(size: [u32; 2], format: &'static str) -> Self {
        Self {
            extent: [size[0], size[1], 1],
            mip_count: 1,
            array_size: 1,
            format,
        }
    }
    /// Address a mip within a single array layer.
    pub fn subresource(self, mip: u8, slice: u16) -> Result<u32, String> {
        if mip >= self.mip_count || slice >= self.array_size {
            return Err(format!(
                "Invalid subresource mip {mip}, slice {slice} for {self:?}"
            ));
        }
        Ok(u32::from(slice) * u32::from(self.mip_count) + u32::from(mip))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRDGBufferDesc {
    pub bytes_per_element: u32,
    pub elements: u32,
}

impl FRDGBufferDesc {
    /// Compute storage size without a narrow intermediate product.
    pub const fn size(self) -> u64 {
        self.bytes_per_element as u64 * self.elements as u64
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ERDGResourceDesc {
    Texture(FRDGTextureDesc),
    Buffer(FRDGBufferDesc),
}

impl ERDGResourceDesc {
    /// Count independently tracked mip and layer combinations.
    pub fn subresources(self) -> u32 {
        match self {
            Self::Buffer(_) => 1,
            Self::Texture(t) => u32::from(t.array_size) * u32::from(t.mip_count),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRDGTextureRef<'graph> {
    pub(crate) id: FRDGResourceHandle,
    pub(crate) desc: FRDGTextureDesc,
    pub(crate) brand: FGraphBrand<'graph>,
}

impl FRDGTextureRef<'_> {
    /// Resolve a graph-local texture binding for native descriptor lookup.
    pub const fn handle(self) -> FRDGResourceHandle {
        self.id
    }

    /// Inspect the allocation contract without accessing the physical texture.
    pub const fn desc(self) -> FRDGTextureDesc {
        self.desc
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRDGBufferRef<'graph> {
    pub(crate) id: FRDGResourceHandle,
    pub(crate) desc: FRDGBufferDesc,
    pub(crate) brand: FGraphBrand<'graph>,
}

impl FRDGBufferRef<'_> {
    /// Identify a physical buffer binding without exposing a graph constructor.
    pub const fn handle(self) -> FRDGResourceHandle {
        self.id
    }
    /// Return the structured stride and element count.
    pub const fn desc(self) -> FRDGBufferDesc {
        self.desc
    }
}

macro_rules! view {
    ($view:ident) => {
        #[derive(Debug)]
        pub struct $view<'pass> {
            pub(crate) id: FRDGResourceHandle,
            pub(crate) brand: FGraphBrand<'pass>,
        }
        impl $view<'_> {
            /// Identify the resource for binding diagnostics inside this pass.
            pub const fn resource(&self) -> FRDGResourceHandle {
                self.id
            }
        }
    };
}

view!(FRDGTextureSrv);
view!(FRDGTextureUav);
view!(FRDGTextureRtv);
view!(FRDGTextureDsv);
view!(FRDGBufferSrv);
view!(FRDGBufferUav);

#[derive(Clone, Copy, Debug)]
pub(crate) struct FRDGViewableResource<'graph> {
    pub name: &'graph str,
    pub desc: ERDGResourceDesc,
    pub initial: Option<ERHIAccess>,
    pub extracted: bool,
    pub first_state: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRDGSubresourceState {
    pub access: ERHIAccess,
    pub pipeline: ERHIPipeline,
}

impl FRDGSubresourceState {
    /// Preserve incompatible transitions and order consecutive unordered writes.
    pub fn is_merge_allowed(self, next: Self) -> bool {
        use ERHIAccess as A;
        let union = self.access | next.access;
        if self.pipeline != next.pipeline || union.intersects(A::UAV_MASK) {
            return false;
        }
        if self.access == next.access {
            return true;
        }
        if self.access.intersects(A::READ_ONLY_EXCLUSIVE_MASK) && next.access.writable() {
            return false;
        }
        if self.access.intersects(A::WRITE_ONLY_EXCLUSIVE_MASK) && next.access.readable() {
            return false;
        }
        let depth = A::DSV_READ | A::DSV_WRITE;
        if union.contains(depth) {
            return union == depth;
        }
        A::READ_ONLY_MASK.contains(union)
    }

    /// Preserve a UAV barrier even when the resource state does not change.
    pub fn requires_transition(self, next: Self) -> bool {
        self != next || next.access.intersects(ERHIAccess::UAV_MASK)
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FRDGProducerState {
    pub writer: Option<FRDGPassHandle>,
    pub reader: Option<FRDGPassHandle>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FRDGProducerStatesByPipeline {
    pub queues: [FRDGProducerState; 2],
}
