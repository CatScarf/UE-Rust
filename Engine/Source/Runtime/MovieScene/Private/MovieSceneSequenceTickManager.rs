use crate::movie_scene_sequence_tick_interval::FMovieSceneSequenceTickInterval;

/// Registered tick client entry managed by UMovieSceneSequenceTickManager.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneSequenceTickClient {
    pub client_id: u64,
    pub interval: FMovieSceneSequenceTickInterval,
    pub accumulated_delta: f32,
}

/// World-level batch sequence tick scheduler matching UE 6 UMovieSceneSequenceTickManager.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSequenceTickManager {
    pub clients: Vec<FMovieSceneSequenceTickClient>,
}

impl UMovieSceneSequenceTickManager {
    /// Register a sequence tick client with its throttling interval.
    pub fn register_tick_client(
        &mut self,
        client_id: u64,
        interval: FMovieSceneSequenceTickInterval,
    ) {
        if let Some(existing) = self.clients.iter_mut().find(|c| c.client_id == client_id) {
            existing.interval = interval;
        } else {
            self.clients.push(FMovieSceneSequenceTickClient {
                client_id,
                interval,
                accumulated_delta: 0.0,
            });
        }
    }

    /// Unregister a sequence tick client by ID.
    pub fn unregister_tick_client(&mut self, client_id: u64) {
        self.clients.retain(|c| c.client_id != client_id);
    }

    /// Advance all clients by `delta_seconds` and return `(client_id, effective_delta)` due to tick.
    pub fn tick_clients(&mut self, delta_seconds: f32, world_paused: bool) -> Vec<(u64, f32)> {
        let mut ready = Vec::new();
        for client in &mut self.clients {
            if world_paused && !client.interval.tick_when_paused {
                continue;
            }
            client.accumulated_delta += delta_seconds;
            if client.accumulated_delta >= client.interval.tick_interval_seconds {
                let dt = client.accumulated_delta;
                client.accumulated_delta = 0.0;
                ready.push((client.client_id, dt));
            }
        }
        ready
    }
}
