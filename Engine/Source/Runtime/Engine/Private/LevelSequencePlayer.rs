use super::{ULevel, scene::FSceneComponentBindings};
use core_uobject::{frame::Value, package::FPackage, property::FPropertyTag};
use movie_scene::FMovieSceneDoubleChannel;
use std::{collections::BTreeMap, path::Path};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

#[derive(Clone)]
struct FTransformTrack {
    pose: FTransform,
    scene: FSceneComponentBindings,
    channels: [Option<FMovieSceneDoubleChannel>; 9],
}

#[derive(Clone)]
pub(super) struct FLevelSequencePlayer {
    tracks: Vec<FTransformTrack>,
    range: [f64; 2],
    frame: f64,
    rate: f64,
    playing: bool,
    loops: i32,
}

/// Resolve a required field while preserving the missing field name in the error.
fn field<'a, 'b>(
    fields: &'b [FPropertyTag<'a>],
    name: &str,
) -> Result<&'b FPropertyTag<'a>, String> {
    fields
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("Missing sequence field {name}"))
}

/// Decode a property list stored inside a tagged struct.
fn fields<'a>(package: &FPackage, tag: &FPropertyTag<'a>) -> Result<Vec<FPropertyTag<'a>>, String> {
    FPropertyTag::fields(
        &mut FArchive::new(tag.data),
        &package.names,
        package.summary.property_version(),
    )
    .map_err(|e| format!("Sequence {}: {e}", tag.name))
}

/// Read an array of local track or section export references.
fn references(tag: &FPropertyTag<'_>) -> Result<Vec<i32>, String> {
    let mut ar = FArchive::new(tag.data);
    let count = ar
        .count("object references")
        .map_err(|e| format!("Count {}: {e}", tag.name))?;
    if count * 4 + 4 != tag.data.len() {
        return Err(format!("Invalid {} array size", tag.name));
    }
    (0..count)
        .map(|_| {
            ar.i32("reference")
                .map_err(|e| format!("Reference in {}: {e}", tag.name))
        })
        .collect()
}

struct FSequencePackage<'a> {
    bytes: &'a [u8],
    package: FPackage,
}

impl FSequencePackage<'_> {
    /// Read only the export type selected by the binding or track list.
    fn tags(&self, id: i32, class: &str) -> Result<Vec<FPropertyTag<'_>>, String> {
        let export =
            ULevel::export(&self.package, id).map_err(|e| format!("Sequence export {id}: {e}"))?;
        if self.package.object(export.class) != Ok(class) {
            return Err(format!("Expected {class} at {id}"));
        }
        FPropertyTag::read(self.bytes, &self.package, export)
            .map_err(|e| format!("Sequence {class}: {e}"))
    }

    /// Recover persistent level actor paths from Universal Object Locator fragments.
    fn bindings(&self, root: &[FPropertyTag<'_>]) -> Result<BTreeMap<[u32; 4], String>, String> {
        let package = &self.package;
        let version = package.summary.property_version();
        let binding =
            field(root, "BindingReferences").map_err(|e| format!("Sequence locator: {e}"))?;
        let table = fields(package, binding).map_err(|e| format!("Binding references: {e}"))?;
        let rows = field(&table, "SortedReferences")
            .map_err(|e| format!("Reference table: {e}"))?
            .structures(&package.names, version, "MovieSceneBindingReference")
            .map_err(|e| format!("Binding rows: {e}"))?;
        let mut paths = BTreeMap::new();
        for row in rows {
            let guid = field(&row, "ID").map_err(|e| format!("Reference ID: {e}"))?;
            let id = FArchive::new(guid.data)
                .guid()
                .map_err(|e| format!("Binding GUID: {e}"))?;
            let locator = field(&row, "Locator").map_err(|e| format!("Binding locator: {e}"))?;
            let data = fields(package, locator).map_err(|e| format!("Locator properties: {e}"))?;
            let fragments =
                field(&data, "Fragments").map_err(|e| format!("Actor fragments: {e}"))?;
            let mut ar = FArchive::new(fragments.data);
            if ar
                .count("fragments")
                .map_err(|e| format!("Fragment count: {e}"))?
                != 1
            {
                return Err("Expected a single actor locator".into());
            }
            let kind = package
                .names
                .resolve(&mut ar)
                .map_err(|e| format!("Locator kind: {e}"))?;
            if kind != "actor" {
                return Err(format!("Unsupported locator {kind}"));
            }
            let tags = FPropertyTag::fields(&mut ar, &package.names, version)
                .map_err(|e| format!("Actor fragment: {e}"))?;
            let path = field(&tags, "Path").map_err(|e| format!("Actor path: {e}"))?;
            let index = FArchive::new(path.data)
                .i32("soft path")
                .map_err(|e| format!("Path index: {e}"))?;
            let object = package
                .soft_object_path(self.bytes, index)
                .map_err(|e| format!("Actor path {index}: {e}"))?
                .ok_or("Empty actor path")?;
            let name = object
                .sub_path
                .strip_prefix("PersistentLevel.")
                .ok_or_else(|| format!("Nonpersistent target {}", object.sub_path))?;
            if paths.insert(id, name.to_owned()).is_some() {
                return Err(format!("Multiple actors for {id:?}"));
            }
        }
        Ok(paths)
    }

    /// Link one absolute transform section to its placed mesh and preserve the initial frame.
    fn track(
        &self,
        id: i32,
        slot: usize,
        partition: &crate::partition::UWorldPartition,
    ) -> Result<FTransformTrack, String> {
        let tags = self
            .tags(id, "MovieScene3DTransformTrack")
            .map_err(|e| format!("Track: {e}"))?;
        let section_ids =
            references(field(&tags, "Sections").map_err(|e| format!("Track sections: {e}"))?)
                .map_err(|e| format!("Section list: {e}"))?;
        let [section] = section_ids.as_slice() else {
            return Err(format!("Expected one transform section on {id}"));
        };
        let data = self
            .tags(*section, "MovieScene3DTransformSection")
            .map_err(|e| format!("Section: {e}"))?;
        let mut channels = std::array::from_fn(|_| None);
        for channel in data {
            let base = match channel.name.as_str() {
                "Translation" => 0,
                "Rotation" => 3,
                "Scale" => 6,
                _ => continue,
            };
            if channel.index >= 3
                || channel
                    .types
                    .get(1)
                    .is_none_or(|t| t != "MovieSceneDoubleChannel")
            {
                return Err(format!(
                    "Invalid {} channel {}",
                    channel.name, channel.index
                ));
            }
            channels[base + channel.index] = Some(
                FMovieSceneDoubleChannel::read(channel.data)
                    .map_err(|e| format!("{} axis {}: {e}", channel.name, channel.index))?,
            );
        }
        let scene = FSceneComponentBindings::gather(partition, slot)
            .map_err(|e| format!("Sequenced primitive {slot}: {e}"))?;
        Ok(FTransformTrack {
            pose: scene.parent,
            scene,
            channels,
        })
    }

    /// Match track GUIDs to level exports and decode the inclusive-exclusive playback range.
    fn player(
        &self,
        map: &FPackage,
        partition: &crate::partition::UWorldPartition,
    ) -> Result<FLevelSequencePlayer, String> {
        let root_id = self
            .package
            .exports
            .iter()
            .position(|e| self.package.object(e.class) == Ok("LevelSequence"))
            .ok_or("Missing sequence")? as i32
            + 1;
        let root = self
            .tags(root_id, "LevelSequence")
            .map_err(|e| format!("Sequence root: {e}"))?;
        let paths = self
            .bindings(&root)
            .map_err(|e| format!("Sequence bindings: {e}"))?;
        let scene_id = field(&root, "MovieScene")
            .map_err(|e| format!("Root scene: {e}"))?
            .object_index()
            .map_err(|e| format!("Scene index: {e}"))?;
        let scene = self
            .tags(scene_id, "MovieScene")
            .map_err(|e| format!("Movie scene: {e}"))?;
        let range = field(&scene, "PlaybackRange")
            .map_err(|e| format!("Scene frames: {e}"))?
            .data;
        if range.len() != 10 || range[0] != 1 || range[5] != 0 {
            return Err("Unsupported sequence bounds".into());
        }
        let frame = |bytes: &[u8]| {
            FArchive::new(bytes)
                .i32("bound")
                .map(f64::from)
                .map_err(|e| format!("Sequence bound: {e}"))
        };
        let range = [
            frame(&range[1..]).map_err(|e| format!("Start: {e}"))?,
            frame(&range[6..]).map_err(|e| format!("End: {e}"))?,
        ];
        if range[1] <= range[0] {
            return Err("Empty sequence range".into());
        }
        let bindings = field(&scene, "ObjectBindings")
            .map_err(|e| format!("Scene binding list: {e}"))?
            .structures(
                &self.package.names,
                self.package.summary.property_version(),
                "MovieSceneBinding",
            )
            .map_err(|e| format!("Scene bindings: {e}"))?;
        let level = partition
            .persistent_level
            .as_ref()
            .ok_or("Missing persistent level")?;
        let mut tracks = Vec::new();
        for binding in bindings {
            let guid = field(&binding, "ObjectGuid").map_err(|e| format!("Track object: {e}"))?;
            let id = FArchive::new(guid.data)
                .guid()
                .map_err(|e| format!("Object GUID: {e}"))?;
            let target = paths
                .get(&id)
                .ok_or_else(|| format!("Missing binding {id:?}"))?;
            let slot = level
                .actor_exports
                .iter()
                .position(|i| map.object(*i) == Ok(target.as_str()))
                .ok_or_else(|| format!("Unknown sequenced actor {target}"))?;
            let list = field(&binding, "Tracks").map_err(|e| format!("Binding tracks: {e}"))?;
            for track in references(list).map_err(|e| format!("Track list: {e}"))? {
                tracks.push(
                    self.track(track, slot, partition)
                        .map_err(|e| format!("Actor {target}: {e}"))?,
                );
            }
        }
        let mut rates = tracks
            .iter()
            .flat_map(|t| t.channels.iter().flatten())
            .map(FMovieSceneDoubleChannel::tick_resolution);
        let [n, d] = rates.next().ok_or("No transform channels")?;
        if n <= 0 || d <= 0 || rates.any(|r| r != [n, d]) {
            return Err("Inconsistent sequence tick rates".into());
        }
        Ok(FLevelSequencePlayer {
            tracks,
            range,
            rate: f64::from(n) / f64::from(d),
            frame: range[0],
            playing: false,
            loops: 0,
        })
    }
}

impl FLevelSequencePlayer {
    /// Mount the referenced native LevelSequence without copying it into the project.
    pub(super) fn load(
        content: &Path,
        bytes: &[u8],
        map: &FPackage,
        partition: &crate::partition::UWorldPartition,
        id: i32,
    ) -> Result<Self, String> {
        let actor = ULevel::export(map, id).map_err(|e| format!("Sequence actor: {e}"))?;
        let tags = FPropertyTag::read(bytes, map, actor)
            .map_err(|e| format!("LevelSequenceActor: {e}"))?;
        let asset = field(&tags, "LevelSequenceAsset")
            .map_err(|e| format!("Sequence asset: {e}"))?
            .object_index()
            .map_err(|e| format!("Sequence import: {e}"))?;
        let path = map
            .imported_package(asset)
            .map_err(|e| format!("Sequence path: {e}"))?
            .ok_or("Null sequence asset")?;
        let file = ue_core::paths::FPaths::game_asset(content, path)
            .map_err(|e| format!("Sequence file: {e}"))?;
        let data = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let package = FPackage::read(&data).map_err(|e| format!("Sequence package: {e}"))?;
        FSequencePackage {
            bytes: &data,
            package,
        }
        .player(map, partition)
        .map_err(|e| format!("Sequence {path}: {e}"))
    }

    /// Route playback commands without resetting paused sequence time.
    pub(super) fn invoke(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        match (name, args) {
            ("PlayLooping", [Value::Int(n)]) if *n >= -1 => {
                self.loops = *n;
                self.playing = true
            }
            ("Play", []) => self.playing = true,
            ("Pause", []) => self.playing = false,
            ("IsPlaying", []) => return Ok(Value::Bool(self.playing)),
            _ => return Err(format!("Unsupported sequence command {name} {args:?}")),
        }
        Ok(Value::Void)
    }

    /// Advance a bounded playback cursor and sample absolute UE transform channels.
    pub(super) fn tick(&mut self, seconds: f32) -> Result<(), String> {
        if !self.playing {
            return Ok(());
        }
        let [start, end] = self.range;
        let length = end - start;
        self.frame += f64::from(seconds) * self.rate;
        if self.frame >= end {
            let loops = ((self.frame - start) / length).floor();
            if self.loops >= 0 && loops > f64::from(self.loops) {
                self.frame = end - 1.;
                self.playing = false;
            } else {
                if self.loops > 0 {
                    self.loops -= loops as i32
                }
                self.frame = start + (self.frame - start).rem_euclid(length);
            }
        }
        for track in &mut self.tracks {
            let [pitch, yaw, roll] = track.pose.rotation.rotator();
            let [x, y, z] = track.pose.translation;
            let [sx, sy, sz] = track.pose.scale;
            let mut values = [x, y, z, roll, pitch, yaw, sx, sy, sz];
            for (value, channel) in values.iter_mut().zip(&track.channels) {
                if let Some(channel) = channel
                    && let Some(v) = channel
                        .evaluate(self.frame)
                        .map_err(|e| format!("Transform frame {}: {e}", self.frame))?
                {
                    *value = v;
                }
            }
            let [x, y, z, roll, pitch, yaw, sx, sy, sz] = values;
            track.scene.parent = FTransform {
                translation: [x, y, z],
                rotation: FQuat::from_rotator([pitch, yaw, roll]),
                scale: [sx, sy, sz],
            };
        }
        Ok(())
    }

    /// Read the animated component world transform for scene queries.
    pub(super) fn world(&self, id: i32) -> Option<FTransform> {
        self.tracks.iter().find_map(|track| track.scene.world(id))
    }

    /// Commit the same sampled transforms used for component queries to the render scene.
    pub(super) fn publish(&self, scene: &mut crate::mesh::FStaticMeshScene) -> Result<(), String> {
        for track in &self.tracks {
            track
                .scene
                .publish(scene)
                .map_err(|e| format!("Sequence geometry: {e}"))?;
        }
        Ok(())
    }
}
