use crate::render_graph_definitions::{ERDGPassFlags, ERHIAccess as A, FRDGResourceHandle};
use crate::render_graph_resources as res;
use crate::render_graph_validation::FRDGUserValidation;
use smallvec::SmallVec;
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug)]
pub struct FRDGParameter {
    pub resource: FRDGResourceHandle,
    pub access: A,
    pub subresource: u32,
    pub requires_input: bool,
}

/// Borrow initialized shader elements for the duration of a native upload.
pub struct FRDGUploadData<'a, T: bytemuck::Pod> {
    elements: &'a [T],
}

impl<'a, T: bytemuck::Pod> FRDGUploadData<'a, T> {
    /// Preserve the source lifetime while rejecting zero-stride shader elements.
    pub fn new(elements: &'a [T]) -> Self {
        const {
            assert!(std::mem::size_of::<T>() > 0);
        }
        Self { elements }
    }

    /// Describe the same memory for structured-buffer registration.
    pub fn descriptor(&self) -> Result<res::FRDGBufferDesc, String> {
        let bytes_per_element = u32::try_from(std::mem::size_of::<T>())
            .map_err(|e| format!("Structured buffer stride: {e}"))?;
        let elements = u32::try_from(self.elements.len())
            .map_err(|e| format!("Structured buffer length: {e}"))?;
        Ok(res::FRDGBufferDesc {
            bytes_per_element,
            elements,
        })
    }

    /// Expose the exact initialized representation without extending the borrow.
    pub fn bytes(&self) -> &'a [u8] {
        bytemuck::cast_slice(self.elements)
    }
}

pub(crate) type FParameters = SmallVec<[FRDGParameter; 8]>;

pub struct FRDGPassSetup<'pass, 'graph> {
    pub(crate) flags: ERDGPassFlags,
    pub(crate) bindings: &'pass mut FParameters,
    pub(crate) pass: res::FGraphBrand<'pass>,
    pub(crate) graph: res::FGraphBrand<'graph>,
}

impl<'pass, 'graph> FRDGPassSetup<'pass, 'graph> {
    /// Combine duplicate reads and reject conflicting declarations on the same plane.
    fn bind(
        &mut self,
        id: FRDGResourceHandle,
        access: A,
        subresource: u32,
        requires_input: bool,
    ) -> Result<(), String> {
        FRDGUserValidation::access(self.flags, access)
            .map_err(|e| format!("Declare {id:?}: {e}"))?;
        if let Some(previous) = self
            .bindings
            .iter_mut()
            .find(|p| p.resource == id && p.subresource == subresource)
        {
            if previous.access != access && (previous.access.writable() || access.writable()) {
                return Err(format!(
                    "Conflicting accesses {:?} and {access:?} to {id:?} plane {subresource}",
                    previous.access
                ));
            }
            previous.access |= access;
            previous.requires_input |= requires_input;
        } else {
            self.bindings.push(FRDGParameter {
                resource: id,
                access,
                subresource,
                requires_input,
            });
        }
        Ok(())
    }

    /// Select a shader view for the declared pipeline.
    fn shader_access(&self, write: bool) -> A {
        if self
            .flags
            .intersects(ERDGPassFlags::COMPUTE | ERDGPassFlags::ASYNC_COMPUTE)
        {
            if write {
                A::UAV_COMPUTE
            } else {
                A::SRV_COMPUTE
            }
        } else if write {
            A::UAV_GRAPHICS
        } else {
            A::SRV_GRAPHICS
        }
    }

    /// Declare every mip and layer consumed by a whole-texture shader view.
    pub fn srv(
        &mut self,
        texture: res::FRDGTextureRef<'graph>,
    ) -> Result<res::FRDGTextureSrv<'pass>, String> {
        let access = self.shader_access(false);
        let count = res::ERDGResourceDesc::Texture(texture.desc).subresources();
        for plane in 0..count {
            self.bind(texture.id, access, plane, true)
                .map_err(|e| format!("Texture SRV: {e}"))?;
        }
        Ok(res::FRDGTextureSrv {
            id: texture.id,
            brand: PhantomData,
        })
    }

    /// Restrict a shader read to one independently transitioned plane.
    pub fn srv_mip(
        &mut self,
        texture: res::FRDGTextureRef<'graph>,
        mip: u8,
        slice: u16,
    ) -> Result<res::FRDGTextureSrv<'pass>, String> {
        let plane = texture
            .desc
            .subresource(mip, slice)
            .map_err(|e| format!("SRV range: {e}"))?;
        self.bind(texture.id, self.shader_access(false), plane, true)
            .map_err(|e| format!("SRV plane: {e}"))?;
        Ok(res::FRDGTextureSrv {
            id: texture.id,
            brand: PhantomData,
        })
    }

    /// Write mip zero without reading prior contents.
    pub fn uav(
        &mut self,
        texture: res::FRDGTextureRef<'graph>,
    ) -> Result<res::FRDGTextureUav<'pass>, String> {
        self.uav_mip(texture, 0, 0, false)
            .map_err(|e| format!("Texture UAV: {e}"))
    }

    /// Issue a write or read-modify-write view for a single subresource.
    pub fn uav_mip(
        &mut self,
        texture: res::FRDGTextureRef<'graph>,
        mip: u8,
        slice: u16,
        load: bool,
    ) -> Result<res::FRDGTextureUav<'pass>, String> {
        let plane = texture
            .desc
            .subresource(mip, slice)
            .map_err(|e| format!("UAV range: {e}"))?;
        self.bind(texture.id, self.shader_access(true), plane, load)
            .map_err(|e| format!("UAV plane: {e}"))?;
        Ok(res::FRDGTextureUav {
            id: texture.id,
            brand: PhantomData,
        })
    }

    /// A loading render target requires earlier contents on this plane.
    pub fn rtv(
        &mut self,
        texture: res::FRDGTextureRef<'graph>,
        load: bool,
    ) -> Result<res::FRDGTextureRtv<'pass>, String> {
        self.bind(texture.id, A::RTV, 0, load)
            .map_err(|e| format!("Render target: {e}"))?;
        Ok(res::FRDGTextureRtv {
            id: texture.id,
            brand: PhantomData,
        })
    }

    /// Declare the depth attachment's independent read or write mode.
    pub fn depth(
        &mut self,
        texture: res::FRDGTextureRef<'graph>,
        write: bool,
        load: bool,
    ) -> Result<res::FRDGTextureDsv<'pass>, String> {
        self.bind(
            texture.id,
            if write { A::DSV_WRITE } else { A::DSV_READ },
            0,
            load || !write,
        )
        .map_err(|e| format!("Depth attachment: {e}"))?;
        Ok(res::FRDGTextureDsv {
            id: texture.id,
            brand: PhantomData,
        })
    }

    /// Bind a structured input in the current pass only.
    pub fn buffer_srv(
        &mut self,
        buffer: res::FRDGBufferRef<'graph>,
    ) -> Result<res::FRDGBufferSrv<'pass>, String> {
        self.bind(buffer.id, self.shader_access(false), 0, true)
            .map_err(|e| format!("Buffer SRV: {e}"))?;
        Ok(res::FRDGBufferSrv {
            id: buffer.id,
            brand: PhantomData,
        })
    }

    /// Issue a writable buffer view, optionally preserving the existing contents.
    pub fn buffer_uav(
        &mut self,
        buffer: res::FRDGBufferRef<'graph>,
        load: bool,
    ) -> Result<res::FRDGBufferUav<'pass>, String> {
        self.bind(buffer.id, self.shader_access(true), 0, load)
            .map_err(|e| format!("Buffer UAV: {e}"))?;
        Ok(res::FRDGBufferUav {
            id: buffer.id,
            brand: PhantomData,
        })
    }

    /// Register indirect dispatch arguments separately from shader loads.
    pub fn indirect_args(&mut self, buffer: res::FRDGBufferRef<'graph>) -> Result<(), String> {
        self.bind(buffer.id, A::INDIRECT_ARGS, 0, true)
            .map_err(|e| format!("Indirect arguments: {e}"))
    }

    /// Register a texture transfer including every source plane.
    pub fn copy_source(&mut self, texture: res::FRDGTextureRef<'graph>) -> Result<(), String> {
        for plane in 0..res::ERDGResourceDesc::Texture(texture.desc).subresources() {
            self.bind(texture.id, A::COPY_SRC, plane, true)
                .map_err(|e| format!("Copy source: {e}"))?;
        }
        Ok(())
    }

    /// Register a complete texture transfer destination.
    pub fn copy_dest(&mut self, texture: res::FRDGTextureRef<'graph>) -> Result<(), String> {
        for plane in 0..res::ERDGResourceDesc::Texture(texture.desc).subresources() {
            self.bind(texture.id, A::COPY_DEST, plane, false)
                .map_err(|e| format!("Copy destination: {e}"))?;
        }
        Ok(())
    }

    /// Register a copy or readback of a structured buffer.
    pub fn copy_buffer(
        &mut self,
        buffer: res::FRDGBufferRef<'graph>,
        write: bool,
    ) -> Result<(), String> {
        self.bind(
            buffer.id,
            if write { A::COPY_DEST } else { A::COPY_SRC },
            0,
            !write,
        )
        .map_err(|e| format!("Copy buffer: {e}"))
    }
}
