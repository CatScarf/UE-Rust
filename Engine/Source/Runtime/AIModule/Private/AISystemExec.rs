use crate::ai_system::UAISystem;

/// Console command dispatcher for AI debugging commands matching UE 6 AISystemExec.cpp.
#[derive(Debug, Default, Clone, Copy)]
pub struct FAISystemExec;

impl FAISystemExec {
    /// Execute an AI console command string against `ai_system`, returning true if handled.
    pub fn exec(ai_system: &mut UAISystem, cmd: &str) -> bool {
        let trimmed = cmd.trim();
        if trimmed.eq_ignore_ascii_case("AI.Reset") {
            ai_system.cleanup_world(true);
            return true;
        }
        if let Some(seed_str) = trimmed.strip_prefix("AI.SetSeed ")
            && let Ok(seed) = seed_str.trim().parse::<u64>()
        {
            ai_system.random_seed = seed;
            return true;
        }
        false
    }
}
