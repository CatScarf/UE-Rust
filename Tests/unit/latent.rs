use ue_engine::latent::{FDelayAction, FLatentActionInfo, FLatentActionManager};

/// Advance a script target through duplicate, retriggered and chained delays without wall time.
pub fn run() -> Result<(), String> {
    let mut manager = FLatentActionManager::default();
    let info = |uuid| FLatentActionInfo {
        uuid,
        linkage: uuid + 1,
        execution_function: "Graph".into(),
    };
    for (id, delay, reset) in [
        (1, FDelayAction::NextFrame, false),
        (2, FDelayAction::Seconds(0.5), false),
        (2, FDelayAction::Seconds(0.), false),
    ] {
        manager
            .add_new_action(info(id), delay, reset)
            .map_err(|e| format!("Queue delay {id}: {e}"))?;
    }
    assert_eq!(manager.process_latent_actions(1, 0.25), Ok(vec![info(1)]));
    manager
        .add_new_action(info(1), FDelayAction::NextFrame, false)
        .map_err(|e| format!("Chain delay: {e}"))?;
    manager
        .add_new_action(info(2), FDelayAction::Seconds(0.5), true)
        .map_err(|e| format!("Reset delay: {e}"))?;
    assert_eq!(manager.process_latent_actions(1, 0.25), Ok(vec![]));
    assert_eq!(manager.process_latent_actions(2, 0.25), Ok(vec![info(1)]));
    assert_eq!(manager.process_latent_actions(3, 0.25), Ok(vec![info(2)]));
    assert_eq!(manager.pending_count(), 0);
    Ok(())
}
