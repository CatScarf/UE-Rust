use crate::render_graph_definitions::{ERDGPassFlags as F, ERHIAccess as A};
use crate::render_graph_resources::ERDGResourceDesc;

pub struct FRDGUserValidation;

impl FRDGUserValidation {
    /// Reject impossible resource descriptions before allocating tracking tables.
    pub fn resource(name: &str, desc: ERDGResourceDesc) -> Result<(), String> {
        if name.is_empty() {
            return Err("Missing RDG resource name".into());
        }
        let invalid = match desc {
            ERDGResourceDesc::Buffer(b) => b.size() == 0,
            ERDGResourceDesc::Texture(t) => {
                let [x, y, z] = t.extent;
                let levels = u32::BITS - x.max(y).max(z).leading_zeros();
                t.extent.contains(&0)
                    || t.format.is_empty()
                    || t.array_size == 0
                    || t.mip_count == 0
                    || u32::from(t.mip_count) > levels
                    || (z > 1 && t.array_size != 1)
            }
        };
        if invalid {
            return Err(format!("Invalid RDG resource {name}: {desc:?}"));
        }
        Ok(())
    }

    /// Validate the pipeline and render-pass policy before accepting bindings.
    pub fn flags(name: &str, flags: F) -> Result<(), String> {
        if name.is_empty() {
            return Err("Missing RDG pass name".into());
        }
        if flags.intersects(F::ASYNC_COMPUTE) && flags.intersects(F::RASTER | F::COMPUTE | F::COPY)
        {
            return Err(format!("{name} mixes async compute and graphics workloads"));
        }
        if flags.intersects(F::SKIP_RENDER_PASS) && !flags.contains(F::RASTER) {
            return Err(format!("{name} skips a render pass outside raster"));
        }
        if !flags.intersects(F::RASTER | F::COMPUTE | F::ASYNC_COMPUTE | F::COPY) {
            return Err(format!("{name} has no execution pipeline"));
        }
        Ok(())
    }

    /// Check that the requested access is legal for the declared pipe.
    pub fn access(flags: F, access: A) -> Result<(), String> {
        if access == A::UNKNOWN || access.intersects(A::DISCARD | A::PRESENT | A::CPU_READ) {
            return Err(format!("Invalid in-pass access {access:?}"));
        }
        let graphics = A::SRV_GRAPHICS
            | A::UAV_GRAPHICS
            | A::DSV_READ
            | A::DSV_WRITE
            | A::RTV
            | A::VERTEX_OR_INDEX_BUFFER;
        if access.intersects(graphics) && !flags.contains(F::RASTER) {
            return Err("Graphics access requires raster".into());
        }
        if access.intersects(A::UAV_COMPUTE | A::SRV_COMPUTE)
            && !flags.intersects(F::COMPUTE | F::ASYNC_COMPUTE)
        {
            return Err("Compute access requires a compute pass".into());
        }
        if access.intersects(A::COPY_SRC | A::COPY_DEST) && !flags.contains(F::COPY) {
            return Err("Transfer access requires a copy pass".into());
        }
        Ok(())
    }
}
