/// Default wire-sphere debug radius matching `fx.Niagara.Array.PositionDebugRadius`.
pub const NDI_ARRAY_POSITION_DEBUG_RADIUS_DEFAULT: f32 = 32.0;

/// Projected debug wire-sphere draw record produced by `UNiagaraDataInterfaceArrayPosition::DrawDebugHud`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNdiArrayPositionDebugSphere {
    pub world_position: [f64; 3],
    pub radius: f32,
    pub segments: u32,
}

/// Position array debug HUD renderer matching UE `NiagaraDataInterfaceArrayFloat.cpp`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayPositionDebug {
    pub position_data: Vec<[f32; 3]>,
    pub lwc_tile_origin: [f64; 3],
    pub debug_radius: f32,
}

impl UNiagaraDataInterfaceArrayPositionDebug {
    /// Construct position array debug helper with UE default radius `32.0`.
    pub fn new(lwc_tile_origin: [f64; 3]) -> Self {
        Self {
            position_data: Vec::new(),
            lwc_tile_origin,
            debug_radius: NDI_ARRAY_POSITION_DEBUG_RADIUS_DEFAULT,
        }
    }

    /// Emit wire spheres for all positions with positive screen projection Z when verbose (`DrawDebugHud`).
    pub fn draw_debug_hud<F>(
        &self,
        is_verbose: bool,
        mut project_to_screen_z: F,
    ) -> Vec<FNdiArrayPositionDebugSphere>
    where
        F: FnMut([f64; 3]) -> f64,
    {
        let mut spheres = Vec::new();
        if !is_verbose {
            return spheres;
        }
        for pos in &self.position_data {
            let world_pos = [
                self.lwc_tile_origin[0] + pos[0] as f64,
                self.lwc_tile_origin[1] + pos[1] as f64,
                self.lwc_tile_origin[2] + pos[2] as f64,
            ];
            if project_to_screen_z(world_pos) <= 0.0 {
                continue;
            }
            spheres.push(FNdiArrayPositionDebugSphere {
                world_position: world_pos,
                radius: self.debug_radius,
                segments: 16,
            });
        }
        spheres
    }
}
