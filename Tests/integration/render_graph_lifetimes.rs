//! Positive control for imports and a correctly aligned register.
//!
//! ```
//! use render_core::render_graph_allocator::FRDGAllocator;
//! use render_core::FShaderParameterStruct;
//! #[repr(C,align(16))]
//! #[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable,render_core::FShaderParameters)]
//! struct Aligned { values:[u32;4] }
//! let mut arena=FRDGAllocator::default();
//! arena.frame(|frame|assert_eq!(frame.copy(&[Aligned{values:[1;4]}])[0].parameter_bytes().len(),16));
//! ```
//!
//! Graph references cannot cross a generative registry boundary.
//!
//! ```compile_fail
//! use render_core::render_graph_builder::FRDGBuilder;
//! use render_core::render_graph_resources::FRDGTextureRef;
//! fn transplant<'a,'b>(builder:&mut FRDGBuilder<'a,()>, foreign:FRDGTextureRef<'b>){
//!     builder.queue_texture_extraction(foreign);
//! }
//! ```
//!
//! A shader view cannot escape pass setup as an owned command.
//!
//! ```compile_fail
//! use render_core::render_graph_builder::FRDGBuilder;
//! use render_core::render_graph_resources::{FRDGTextureRef,FRDGTextureSrv};
//! use render_core::render_graph_definitions::ERDGPassFlags;
//! fn leak<'g>(graph:&mut FRDGBuilder<'g,FRDGTextureSrv<'g>>, texture:FRDGTextureRef<'g>){
//!     let _=graph.add_pass("Leak",ERDGPassFlags::COMPUTE,|p|p.srv(texture));
//! }
//! ```
//!
//! Scratch storage cannot outlive the next arena reset.
//!
//! ```compile_fail
//! use render_core::render_graph_allocator::FRDGAllocator;
//! let mut pool=FRDGAllocator::default();
//! let saved=pool.frame(|arena|arena.copy(&[0u32,1]));
//! assert_eq!(saved[0],0);
//! ```
//!
//! The render thread capability cannot enter even a scoped worker.
//!
//! ```compile_fail
//! use render_core::render_graph_allocator::RenderThreadToken;
//! RenderThreadToken::scope(|token|std::thread::scope(|scope|{
//!     scope.spawn(move || { std::hint::black_box(token); });
//! }));
//! ```
//!
//! An otherwise valid POD with insufficient alignment is not a shader register.
//!
//! ```compile_fail,E0080
//! #[repr(C)]
//! #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters)]
//! struct Misaligned { values:[u32;4] }
//! ```
