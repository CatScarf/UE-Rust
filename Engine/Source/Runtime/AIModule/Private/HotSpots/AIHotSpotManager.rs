use ue_core::transform::FVector;

/// Registered AI tactical hotspot entry matching UE 6 UAIHotSpotManager.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FAIHotSpot {
    pub spot_id: u64,
    pub location: FVector,
    pub claimed_by: Option<u64>,
}

/// Manager tracking tactical AI hotspots and claims matching UE 6 UAIHotSpotManager.
#[derive(Debug, Default, Clone)]
pub struct UAIHotSpotManager {
    pub spots: Vec<FAIHotSpot>,
}

impl UAIHotSpotManager {
    /// Register a hotspot at `location`.
    pub fn register_spot(&mut self, spot_id: u64, location: FVector) {
        self.spots.push(FAIHotSpot {
            spot_id,
            location,
            claimed_by: None,
        });
    }

    /// Claim an unclaimed hotspot by `spot_id` for `agent_id`.
    pub fn claim_spot(&mut self, spot_id: u64, agent_id: u64) -> bool {
        if let Some(spot) = self.spots.iter_mut().find(|s| s.spot_id == spot_id)
            && spot.claimed_by.is_none()
        {
            spot.claimed_by = Some(agent_id);
            return true;
        }
        false
    }

    /// Release any hotspot claimed by `agent_id`.
    pub fn release_agent_spots(&mut self, agent_id: u64) {
        for spot in &mut self.spots {
            if spot.claimed_by == Some(agent_id) {
                spot.claimed_by = None;
            }
        }
    }
}
