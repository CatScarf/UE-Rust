use crate::render_scheduler::{FAudioRenderScheduler, FAudioRenderStepId};
use crate::render_step::IAudioMixerRenderStep;
use hashbrown::HashMap;
use std::sync::{Arc, Mutex};

/// Minimal test step that appends its integer ID into the shared results log (`FTestStep`).
struct FAudioRenderSchedulerTestStep {
    id: i32,
    results: Arc<Mutex<Vec<i32>>>,
}

impl IAudioMixerRenderStep for FAudioRenderSchedulerTestStep {
    /// Append this step's identifier when executed by the scheduler (`DoRenderStep`).
    fn do_render_step(&mut self) {
        self.results
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(self.id);
    }

    /// Return empty debug name matching UE `FTestStep::GetRenderStepName`.
    fn get_render_step_name(&self) -> &str {
        ""
    }
}

/// Test harness wrapping `FAudioRenderScheduler` matching UE `Audio::FAudioRenderSchedulerTesterImpl`.
pub struct FAudioRenderSchedulerTester {
    steps: HashMap<i32, Arc<Mutex<FAudioRenderSchedulerTestStep>>>,
    scheduler: FAudioRenderScheduler,
    results: Arc<Mutex<Vec<i32>>>,
}

impl Default for FAudioRenderSchedulerTester {
    /// Construct an empty scheduler tester matching `IAudioRenderSchedulerTester::Create`.
    fn default() -> Self {
        Self::create()
    }
}

impl FAudioRenderSchedulerTester {
    /// Construct an empty scheduler tester matching `IAudioRenderSchedulerTester::Create`.
    pub fn create() -> Self {
        Self {
            steps: HashMap::new(),
            scheduler: FAudioRenderScheduler::new(),
            results: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Register step `id` if not already present matching `AddStep`.
    pub fn add_step(&mut self, id: i32) {
        if self.steps.contains_key(&id) {
            return;
        }
        let step = Arc::new(Mutex::new(FAudioRenderSchedulerTestStep {
            id,
            results: Arc::clone(&self.results),
        }));
        self.steps.insert(id, Arc::clone(&step));
        self.scheduler.add_step(
            FAudioRenderStepId::from_wave_instance_play_order(id as u32),
            step,
        );
    }

    /// Declare that `second_step` runs after `first_step` matching `AddDependency`.
    pub fn add_dependency(&mut self, first_step: i32, second_step: i32) {
        self.scheduler.add_dependency(
            FAudioRenderStepId::from_wave_instance_play_order(first_step as u32),
            FAudioRenderStepId::from_wave_instance_play_order(second_step as u32),
        );
    }

    /// Remove a previously added dependency edge matching `RemoveDependency`.
    pub fn remove_dependency(&mut self, first_step: i32, second_step: i32) {
        self.scheduler.remove_dependency(
            FAudioRenderStepId::from_wave_instance_play_order(first_step as u32),
            FAudioRenderStepId::from_wave_instance_play_order(second_step as u32),
        );
    }

    /// Execute one scheduler render block and return the step execution order (`Run`).
    pub fn run(&mut self) -> Vec<i32> {
        self.results
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.scheduler.render_block(false);
        self.results
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}
