use render_core::render_graph_allocator::{FRDGAllocator, RenderThreadToken};
use render_core::render_graph_builder::FRDGBuilder;
use rhi::{ERHIScenePass as Pass, FRHISceneGraph};

/// Compile the actual renderer schedule for every deferred feature combination.
pub fn run() -> Result<(), String> {
    let mut allocator = FRDGAllocator::default();
    RenderThreadToken::scope(|owner| {
        for mask in 0..32 {
            let view = FRHISceneGraph {
                extent: [1920, 1080],
                shadow_extent: (mask & 16 != 0).then_some([2048, 2048]),
                deferred: mask & 1 != 0,
                screen_probes: mask & 2 != 0,
                reflections: mask & 4 != 0,
                dump: mask & 8 != 0,
            };
            let mut recorded = Vec::new();
            let stats = FRDGBuilder::execute(
                &mut allocator,
                owner,
                |g| renderer::build_scene_graph(g, view),
                |context, command| {
                    assert!(context.producers.iter().all(|id| *id < context.handle));
                    recorded.push(command);
                    Ok(())
                },
            )
            .map_err(|e| format!("Scene graph permutation {mask}: {e}"))?;
            assert_eq!(stats.culled, 0);
            assert_eq!(recorded[..2], [Pass::ShadowDepth, Pass::BasePass]);
            if !view.deferred {
                assert_eq!(recorded.last(), Some(&Pass::Primary));
                continue;
            }
            assert_eq!(
                recorded.contains(&Pass::Hzb),
                view.screen_probes || view.reflections
            );
            assert_eq!(
                recorded.contains(&Pass::ScreenProbeGather),
                view.screen_probes
            );
            assert_eq!(recorded.contains(&Pass::Reflections), view.reflections);
            assert_eq!(recorded.contains(&Pass::Translucency), view.deferred);
            assert_eq!(recorded.contains(&Pass::DumpGpu), view.dump);
            assert_eq!(
                recorded.last(),
                Some(if view.dump {
                    &Pass::DumpGpu
                } else {
                    &Pass::PostProcessing
                })
            );
        }
        Ok(())
    })
}
