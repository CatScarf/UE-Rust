use crate::audio_mixer_clock_manager::FQuartzClockManager;
use crate::quartz_quantized_commands as qcmd;

/// Execute `IQuartzQuantizedCommand::OnQueued` against `clock_manager` and notify game-thread subscribers.
pub fn on_quartz_command_queued(
    command: &mut qcmd::FQuartzQuantizedCommand,
    init_info: &qcmd::FQuartzQuantizedCommandInitInfo,
    clock_manager: Option<&FQuartzClockManager>,
) {
    if let Some(mgr) = clock_manager {
        let latency_ms = command.message_timer.request_received();
        mgr.push_latency_tracker_result(latency_ms);
    }

    command
        .subscribers
        .extend(init_info.game_thread_subscribers.iter().cloned());
    command.delegate_id = init_info.game_thread_delegate_id;

    if !command.subscribers.is_empty() {
        let data = qcmd::FQuartzQuantizedCommandDelegateData {
            command_type: command.get_command_type(),
            delegate_sub_type: qcmd::EQuartzCommandDelegateSubType::CommandOnQueued,
            delegate_id: command.delegate_id,
        };
        for subscriber in &mut command.subscribers {
            subscriber.push_command_event(data);
        }
    }
}

/// Cancel a queued Quartz command via `clock_manager` matching `FQuartzQuantizedCommandHandle::Cancel`.
pub fn cancel_quartz_command_handle(
    handle: &qcmd::FQuartzQuantizedCommandHandle,
    clock_manager: &FQuartzClockManager,
) -> (bool, Vec<qcmd::FQuartzCommandEffect>) {
    let Some(cmd_ptr) = &handle.command_ptr else {
        return (false, Vec::new());
    };
    if handle.owning_clock_name.is_empty() {
        return (false, Vec::new());
    }
    clock_manager.cancel_command_on_clock(&handle.owning_clock_name, cmd_ptr)
}

/// Clear owning clock and command pointer matching `FQuartzQuantizedCommandHandle::Reset`.
pub fn reset_quartz_command_handle(handle: &mut qcmd::FQuartzQuantizedCommandHandle) {
    handle.command_ptr = None;
    handle.owning_clock_name.clear();
    handle.has_mixer_device = false;
}
