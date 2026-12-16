use crate::navigation_system_types::FNavBox;

/// Serialized navmesh tile payload stored inside a streaming level chunk matching UE 6 FRecastTileData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRecastTileData {
    pub tile_x: i32,
    pub tile_y: i32,
    pub tile_layer: i32,
    pub bounds: FNavBox,
    pub raw_data: Vec<u8>,
    pub cache_data: Vec<u8>,
    pub version: u32,
}

/// Streamable navmesh tile chunk attached to a sublevel matching UE 6 URecastNavMeshDataChunk.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct URecastNavMeshDataChunk {
    pub navigation_data_name: String,
    pub tiles: Vec<FRecastTileData>,
}

impl URecastNavMeshDataChunk {
    /// Return the number of baked navmesh tiles stored in this chunk.
    pub fn get_num_tiles(&self) -> usize {
        self.tiles.len()
    }

    /// Add or replace a tile entry matching `(tile_x, tile_y, tile_layer)`.
    pub fn attach_tile(&mut self, tile: FRecastTileData) {
        if let Some(existing) = self.tiles.iter_mut().find(|t| {
            t.tile_x == tile.tile_x && t.tile_y == tile.tile_y && t.tile_layer == tile.tile_layer
        }) {
            *existing = tile;
        } else {
            self.tiles.push(tile);
        }
    }

    /// Detach all tiles and return them for unloading.
    pub fn release_tiles(&mut self) -> Vec<FRecastTileData> {
        std::mem::take(&mut self.tiles)
    }
}
