use std::ops::{BitOr, BitOrAssign};

macro_rules! flags {
    ($name:ident,$word:ty,$($key:ident=$value:expr),+ $(,)?)=>{
        #[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Hash)]
        #[repr(transparent)]
        pub struct $name($word);
        impl $name {
            $(pub const $key:Self=Self($value);)+
            /// Return the native mask for an RHI binding.
            pub const fn bits(self)->$word{self.0}
            /// Test whether every requested bit is present.
            pub const fn contains(self,other:Self)->bool{self.0&other.0==other.0}
            /// Test whether the masks have a common bit.
            pub const fn intersects(self,other:Self)->bool{self.0&other.0!=0}
        }
        impl BitOr for $name{
            type Output=Self;
            /// Combine compatible pipeline or resource flags.
            fn bitor(self,other:Self)->Self{Self(self.0|other.0)}
        }
        impl BitOrAssign for $name{
            /// Extend the accumulated state of a merged access.
            fn bitor_assign(&mut self,other:Self){self.0|=other.0;}
        }
    }
}

flags!(
    ERDGPassFlags,
    u16,
    NONE = 0,
    RASTER = 1,
    COMPUTE = 1 << 1,
    ASYNC_COMPUTE = 1 << 2,
    COPY = 1 << 3,
    NEVER_CULL = 1 << 4,
    SKIP_RENDER_PASS = 1 << 5,
    NEVER_MERGE = 1 << 6,
    NEVER_PARALLEL = 1 << 7,
    ASYNC_COMPUTE_WITH_PRODUCERS = 1 << 8,
    READBACK = (1 << 3) | (1 << 4)
);

flags!(
    ERHIAccess,
    u32,
    UNKNOWN = 0,
    CPU_READ = 1,
    PRESENT = 1 << 1,
    INDIRECT_ARGS = 1 << 2,
    VERTEX_OR_INDEX_BUFFER = 1 << 3,
    SRV_COMPUTE = 1 << 4,
    SRV_GRAPHICS_PIXEL = 1 << 5,
    SRV_GRAPHICS_NON_PIXEL = 1 << 6,
    COPY_SRC = 1 << 7,
    RESOLVE_SRC = 1 << 8,
    DSV_READ = 1 << 9,
    UAV_COMPUTE = 1 << 10,
    UAV_GRAPHICS = 1 << 11,
    RTV = 1 << 12,
    COPY_DEST = 1 << 13,
    RESOLVE_DST = 1 << 14,
    DSV_WRITE = 1 << 15,
    BVH_READ = 1 << 16,
    BVH_WRITE = 1 << 17,
    DISCARD = 1 << 18,
    SHADING_RATE_SOURCE = 1 << 19,
    SRV_GRAPHICS = (1 << 5) | (1 << 6),
    SRV_MASK = (1 << 4) | (1 << 5) | (1 << 6),
    UAV_MASK = (1 << 10) | (1 << 11)
);

impl ERHIAccess {
    pub const READ_ONLY_EXCLUSIVE_MASK: Self = Self(0x1ff | (1 << 16) | (1 << 19));
    pub const READ_ONLY_MASK: Self = Self(Self::READ_ONLY_EXCLUSIVE_MASK.0 | Self::DSV_READ.0);
    pub const WRITE_ONLY_EXCLUSIVE_MASK: Self = Self(0x7000);
    pub const WRITABLE_MASK: Self = Self(0xfc00 | (1 << 17));
    /// Include read-modify-write UAVs in the set of producers.
    pub const fn writable(self) -> bool {
        self.intersects(Self::WRITABLE_MASK)
    }
    /// Test for shader-readable or fixed-function inputs.
    pub const fn readable(self) -> bool {
        self.intersects(Self::READ_ONLY_MASK) || self.intersects(Self::UAV_MASK)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ERHIPipeline {
    #[default]
    Graphics,
    AsyncCompute,
}

impl ERDGPassFlags {
    /// Select the hardware queue requested by the pass.
    pub const fn pipeline(self) -> ERHIPipeline {
        if self.intersects(Self::ASYNC_COMPUTE) {
            ERHIPipeline::AsyncCompute
        } else {
            ERHIPipeline::Graphics
        }
    }
}

macro_rules! handle {
    ($name:ident) => {
        #[repr(transparent)]
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        pub struct $name(u32);
        impl $name {
            /// Encode a local registry index without consuming the null sentinel.
            pub(crate) fn new(index: usize) -> Result<Self, String> {
                let id = u32::try_from(index)
                    .map_err(|e| format!("{} index {index}: {e}", stringify!($name)))?;
                if id == u32::MAX {
                    return Err(format!("{} registry exhausted", stringify!($name)));
                }
                Ok(Self(id))
            }
            /// Inspect a compiled registry slot without creating a graph reference.
            pub const fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

handle!(FRDGResourceHandle);
handle!(FRDGPassHandle);
handle!(FRDGAllocationHandle);
