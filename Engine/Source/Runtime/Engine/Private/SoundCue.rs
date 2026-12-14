use crate::sound_wave::USoundWave;
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};
use ue_core::archive::FArchive;

#[path = "SoundNode.rs"]
mod node;
#[path = "SoundNodeWavePlayer.rs"]
mod player;

#[derive(Clone)]
pub struct FWaveInstance {
    pub wave: Arc<USoundWave>,
    pub start: f64,
    pub volume: f32,
    pub pitch: f32,
    pub looping: bool,
}

#[derive(Clone, Copy)]
struct FSoundParseParameters {
    start: f64,
    volume: f32,
    pitch: f32,
}

type Resolver<'a> = dyn Fn(&str) -> Result<Option<PathBuf>, String> + 'a;

struct FSoundGraph<'a> {
    pkg: FPackage,
    bytes: &'a [u8],
    resolve: &'a Resolver<'a>,
    cache: BTreeMap<String, Arc<USoundWave>>,
    instances: Vec<FWaveInstance>,
    seed: u32,
    remaining: usize,
}

pub struct USoundCue {
    pub instances: Vec<FWaveInstance>,
    pub duration: f64,
}

impl USoundCue {
    /// Traverse only the connected runtime graph, ignoring detached editor nodes.
    pub fn read(bytes: &[u8], resolve: &Resolver<'_>, seed: u32) -> Result<Self, String> {
        let pkg = FPackage::read(bytes).map_err(|e| format!("SoundCue package: {e}"))?;
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing SoundCue")?;
        let class = pkg
            .object(asset.class)
            .map_err(|e| format!("Cue class: {e}"))?;
        if class != "SoundCue" {
            return Err(format!("Expected SoundCue, got {class}"));
        }
        let fields = Tag::read(bytes, &pkg, asset).map_err(|e| format!("Cue fields: {e}"))?;
        let root = fields
            .iter()
            .find(|t| t.name == "FirstNode")
            .ok_or("Disconnected sound cue")?
            .object_index()
            .map_err(|e| format!("FirstNode: {e}"))?;
        let params = FSoundParseParameters {
            volume: FSoundGraph::scalar(&fields, "VolumeMultiplier", 0.75)
                .map_err(|e| format!("Cue volume: {e}"))?,
            pitch: FSoundGraph::scalar(&fields, "PitchMultiplier", 1.)
                .map_err(|e| format!("Cue pitch: {e}"))?,
            start: 0.,
        };
        let mut graph = FSoundGraph {
            pkg,
            bytes,
            resolve,
            cache: BTreeMap::new(),
            instances: Vec::new(),
            seed,
            remaining: 1024,
        };
        let duration = graph
            .visit(root, params, 0)
            .map_err(|e| format!("First node {root}: {e}"))?;
        if graph.instances.is_empty() {
            return Err("No connected wave players".into());
        }
        Ok(Self {
            instances: graph.instances,
            duration,
        })
    }
}
