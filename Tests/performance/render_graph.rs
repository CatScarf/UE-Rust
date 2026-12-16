use crossbeam_deque::{Injector, Steal, Worker};
use crossbeam_queue::ArrayQueue;
use parking_lot::Mutex;
use render_core::render_graph_allocator::{
    FRDGAllocator, FRenderFrameSnapshot, GameThreadToken, RenderThreadToken,
};
use render_core::render_graph_builder::FRDGBuilder;
use rhi::FRHISceneGraph;
use std::sync::Barrier;

type FPacket = FRenderFrameSnapshot<FRHISceneGraph>;

/// Compile independent frames with worker-local graph allocators and thread tokens.
fn worker(
    start: &Barrier,
    allocation: &Mutex<usize>,
    frames: &Injector<FPacket>,
    results: &ArrayQueue<usize>,
) -> Result<(), String> {
    let mut arena = FRDGAllocator::default();
    let local = Worker::new_fifo();
    start.wait();
    let result = RenderThreadToken::scope(|owner| {
        loop {
            let packet = if let Some(packet) = local.pop() {
                packet
            } else {
                match frames.steal_batch_and_pop(&local) {
                    Steal::Success(packet) => packet,
                    Steal::Retry => continue,
                    Steal::Empty => break,
                }
            };
            let view = *packet.read(owner);
            let stats = FRDGBuilder::execute(
                &mut arena,
                owner,
                |g| renderer::build_scene_graph(g, view),
                |context, command| {
                    std::hint::black_box((context.transitions, command));
                    Ok(())
                },
            )
            .map_err(|e| format!("Compile benchmark scene: {e}"))?;
            results
                .push(stats.executed)
                .map_err(|_| "Too many completed render graphs")?;
        }
        Ok(())
    });
    *allocation.lock() += arena.allocated_bytes();
    result
}

/// Exercise the Send boundary and verify every submitted frame is consumed exactly once.
pub fn run() -> Result<(), String> {
    const FRAMES: usize = 256;
    let frames = Injector::new();
    GameThreadToken::scope(|owner| {
        for frame in 0..FRAMES {
            let view = FRHISceneGraph {
                extent: [1920, 1080],
                shadow_extent: Some([2048, 2048]),
                deferred: true,
                screen_probes: true,
                reflections: frame % 2 == 0,
                dump: false,
            };
            frames.push(FRenderFrameSnapshot::capture(owner, view));
        }
    });
    let results = ArrayQueue::new(FRAMES);
    let start = Barrier::new(2);
    let allocation = Mutex::new(0);
    let begin = std::time::Instant::now();
    std::thread::scope(|scope| -> Result<(), String> {
        let other = scope.spawn(|| worker(&start, &allocation, &frames, &results));
        worker(&start, &allocation, &frames, &results)
            .map_err(|e| format!("Primary compiler: {e}"))?;
        other
            .join()
            .map_err(|_| "Render graph worker panicked")?
            .map_err(|e| format!("Secondary compiler: {e}"))
    })?;
    let elapsed = begin.elapsed();
    let count = results.len();
    let passes: usize = std::iter::from_fn(|| results.pop()).sum();
    if count != FRAMES || passes != FRAMES * 7 + FRAMES / 2 {
        return Err(format!(
            "Unexpected scheduling totals: {count} frames, {passes} passes"
        ));
    }
    eprintln!(
        "RDG compiled {count} frames and {passes} passes in {elapsed:?}, {} arena bytes",
        allocation.into_inner()
    );
    Ok(())
}
