use render_core::render_graph_allocator::{FRDGAllocator, RenderThreadToken};
use render_core::render_graph_builder::FRDGBuilder;
use render_core::render_graph_definitions::{ERDGPassFlags as F, ERHIAccess as A};
use render_core::render_graph_resources::{FRDGBufferDesc, FRDGTextureDesc};
use render_core::{FShaderParameterStruct, FShaderParameters};

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, FShaderParameters)]
#[repr(C, align(16))]
struct FParameters {
    weights: [f32; 4],
    indices: [u32; 4],
}

/// Test data hazards, merged subresources, unused work and queue handoffs.
fn visibility(owner: &RenderThreadToken<'_>, arena: &mut FRDGAllocator) -> Result<(), String> {
    let mut names = Vec::new();
    let stats = FRDGBuilder::execute(
        arena,
        owner,
        |g| {
            let mut desc = FRDGTextureDesc::texture_2d([32, 16], "PF_R32_FLOAT");
            desc.mip_count = 2;
            let depth = g.create_texture("Depth", desc)?;
            let bins = g.create_buffer(
                "Histogram",
                FRDGBufferDesc {
                    bytes_per_element: 4,
                    elements: 128,
                },
            )?;
            let target = g.register_external_texture(
                "Target",
                FRDGTextureDesc::texture_2d([32, 16], "PF_FloatRGBA"),
                A::PRESENT,
            )?;
            g.add_pass("Dead", F::COMPUTE, |_| Ok(()))?;
            g.add_pass("Build", F::COMPUTE, |p| {
                p.uav_mip(depth, 0, 0, false)?;
                p.uav_mip(depth, 1, 0, false)?;
                Ok(())
            })?;
            g.add_pass("Clear", F::ASYNC_COMPUTE, |p| {
                p.buffer_uav(bins, false)?;
                Ok(())
            })?;
            g.add_pass("Scatter", F::ASYNC_COMPUTE, |p| {
                p.srv(depth)?;
                p.buffer_uav(bins, true)?;
                Ok(())
            })?;
            g.add_pass("Display", F::RASTER, |p| {
                p.buffer_srv(bins)?;
                p.rtv(target, false)?;
                Ok(())
            })?;
            Ok(())
        },
        |ctx, ()| {
            names.push(ctx.name.to_owned());
            if ctx.name == "Scatter" {
                assert_eq!(ctx.transitions.len(), 2);
                assert_eq!(ctx.transitions[0].count, 2);
                let uav = ctx.transitions[1];
                assert_eq!(uav.before, uav.after);
                assert_eq!(uav.after.access, A::UAV_COMPUTE);
                assert_eq!(ctx.producers.len(), 2);
            }
            Ok(())
        },
    )
    .map_err(|e| format!("Visibility graph: {e}"))?;
    assert_eq!(names, ["Build", "Clear", "Scatter", "Display"]);
    assert_eq!(
        (
            stats.executed,
            stats.culled,
            stats.cross_pipeline_dependencies
        ),
        (4, 1, 2)
    );
    assert_eq!(stats.aliases, 0);
    Ok(())
}

/// Confirm disjoint allocation ranges and compatible shader-read merging.
fn reuse(owner: &RenderThreadToken<'_>, arena: &mut FRDGAllocator) -> Result<(), String> {
    let stats = FRDGBuilder::execute(
        arena,
        owner,
        |g| {
            let desc = FRDGTextureDesc::texture_2d([8, 8], "PF_FloatRGBA");
            let a = g.create_texture("A", desc)?;
            let b = g.create_texture("B", desc)?;
            g.add_pass("Render", F::RASTER, |p| {
                p.rtv(a, false)?;
                Ok(())
            })?;
            g.add_pass("Sample", F::COMPUTE | F::NEVER_CULL, |p| {
                p.srv(a)?;
                Ok(())
            })?;
            g.add_pass("Present", F::RASTER | F::NEVER_CULL, |p| {
                p.srv(a)?;
                Ok(())
            })?;
            g.add_pass("Reuse", F::COMPUTE | F::NEVER_CULL, |p| {
                p.uav(b)?;
                Ok(())
            })?;
            Ok(())
        },
        |ctx, ()| {
            match ctx.name {
                "Sample" => assert_eq!(ctx.transitions[0].after.access, A::SRV_MASK),
                "Present" => assert!(ctx.transitions.is_empty()),
                "Reuse" => assert!(ctx.allocations[0].previous.is_some()),
                _ => {}
            }
            Ok(())
        },
    )
    .map_err(|e| format!("Transient graph: {e}"))?;
    assert_eq!((stats.transient_allocations, stats.aliases), (1, 1));
    Ok(())
}

/// Reject missing producers before the first recording callback.
fn validation(owner: &RenderThreadToken<'_>, arena: &mut FRDGAllocator) -> Result<(), String> {
    let mut recorded = false;
    let result = FRDGBuilder::execute(
        arena,
        owner,
        |g| {
            let data = g.create_buffer(
                "Unwritten",
                FRDGBufferDesc {
                    bytes_per_element: 4,
                    elements: 32,
                },
            )?;
            g.add_pass("Read", F::COMPUTE | F::NEVER_CULL, |p| {
                p.buffer_srv(data)?;
                Ok(())
            })?;
            Ok(())
        },
        |_, ()| {
            recorded = true;
            Ok(())
        },
    );
    if recorded || !result.is_err_and(|e| e.contains("Unwritten")) {
        return Err("Accepted a graph with missing input".into());
    }
    Ok(())
}

/// Ensure weak identities expire on serial reset and on reuse of the sole slot.
fn generations() -> Result<(), String> {
    let mut pool = core_uobject::object_array::FUObjectArray::allocate_object_pool(1, true)
        .map_err(|e| format!("Allocate object pool: {e}"))?;
    let first = pool
        .allocate_uobject_index(17)
        .map_err(|e| format!("Create object: {e}"))?;
    let weak = pool.weak(first)?;
    assert_eq!(pool.resolve(weak), Some(&17));
    pool.reset_serial_number(first)?;
    let next = pool.weak(first)?;
    assert_ne!(weak, next);
    assert!(pool.resolve(weak).is_none());
    assert_eq!(
        pool.free_uobject_index(first)
            .map_err(|e| format!("Release object: {e}"))?,
        17
    );
    let replacement = pool
        .allocate_uobject_index(23)
        .map_err(|e| format!("Recycle object: {e}"))?;
    assert_ne!(first, replacement);
    assert!(pool.resolve(next).is_none());
    assert_eq!(pool.get(replacement), Some(&23));
    Ok(())
}

/// Verify register layout and compile multiple graphs against one reusable arena.
pub fn run() -> Result<(), String> {
    let data = FParameters {
        weights: [1., 2., 3., 4.],
        indices: [0, u32::MAX, 1 << 30, 9],
    };
    let mut parameters = FShaderParameters::default();
    parameters.append(&data);
    assert_eq!(parameters.bytes(), data.parameter_bytes());
    assert_eq!(&parameters.bytes()[20..24], &[255; 4]);
    generations().map_err(|e| format!("Object identity: {e}"))?;
    let mut arena = FRDGAllocator::default();
    RenderThreadToken::scope(|owner| {
        visibility(owner, &mut arena)?;
        reuse(owner, &mut arena)?;
        validation(owner, &mut arena)
    })
}
