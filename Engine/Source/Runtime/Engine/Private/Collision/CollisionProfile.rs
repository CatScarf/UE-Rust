use crate::sphere_component::ECollisionResponse as Response;
use std::{collections::BTreeMap, path::Path};
use ue_core::config::{FConfigFile, FConfigStruct};

#[derive(Clone, Debug)]
pub struct FCollisionResponseContainer {
    pub(crate) query: bool,
    pub(crate) object: String,
    fallback: Response,
    channels: BTreeMap<String, Response>,
}

impl FCollisionResponseContainer {
    /// Initialize all unspecified channel entries with a common response.
    pub(crate) fn new(fallback: Response) -> Self {
        Self {
            query: true,
            object: "WorldStatic".into(),
            fallback,
            channels: Default::default(),
        }
    }

    /// Restrict ray and sweep queries to bodies enabled for scene queries.
    pub fn response(&self, channel: &str) -> Response {
        if !self.query {
            return Response::Ignore;
        }
        self.channels
            .get(channel)
            .copied()
            .or_else(|| {
                self.channels
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(channel))
                    .map(|(_, value)| *value)
            })
            .unwrap_or(self.fallback)
    }

    /// Apply a project's per-channel sparse overrides.
    pub(crate) fn set(&mut self, channel: &str, value: Response) {
        if let Some((_, old)) = self
            .channels
            .iter_mut()
            .find(|(key, _)| key.eq_ignore_ascii_case(channel))
        {
            *old = value
        } else {
            self.channels.insert(channel.into(), value);
        }
    }

    /// Read the query bit for the native collision enabled enumeration.
    pub(crate) fn queries(value: &str) -> Result<bool, String> {
        match value.rsplit("::").next() {
            Some("NoCollision" | "PhysicsOnly" | "ProbeOnly") => Ok(false),
            Some("QueryOnly" | "QueryAndPhysics" | "QueryAndProbe") => Ok(true),
            _ => Err(format!("Invalid collision enabled state {value}")),
        }
    }

    /// Decode serialized byte properties and config response names consistently.
    pub(crate) fn decode(value: &str) -> Result<Response, String> {
        match value.rsplit("::").next() {
            Some("ECR_Block") => Ok(Response::Block),
            Some("ECR_Overlap") => Ok(Response::Overlap),
            Some("ECR_Ignore") => Ok(Response::Ignore),
            _ => Err(format!("Invalid collision response {value}")),
        }
    }

    /// Overlay channel entries on a new or edited collision profile.
    fn apply(&mut self, record: &FConfigStruct<'_>) -> Result<(), String> {
        if let Some(channel) = record.member("ObjectTypeName").filter(|s| !s.is_empty()) {
            self.object = channel.to_owned()
        }
        if let Some(enabled) = record.member("CollisionEnabled") {
            self.query = Self::queries(enabled).map_err(|e| format!("Profile mode: {e}"))?;
        }
        let Some(raw) = record.member("CustomResponses").filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        for row in FConfigStruct::array(raw).map_err(|e| format!("Profile responses: {e}"))? {
            let channel = row
                .get("Channel")
                .map_err(|e| format!("Response key: {e}"))?;
            let response = Self::decode(row.member("Response").unwrap_or("ECR_Block"))
                .map_err(|e| format!("Response {channel}: {e}"))?;
            self.set(channel, response);
        }
        Ok(())
    }
}

pub struct UCollisionProfile {
    defaults: FCollisionResponseContainer,
    profiles: BTreeMap<String, FCollisionResponseContainer>,
    redirects: BTreeMap<String, String>,
    traces: Vec<String>,
    objects: Vec<String>,
}

impl UCollisionProfile {
    /// Combine engine and project arrays with native addition and removal semantics.
    pub fn load(content: Option<&Path>) -> Result<Self, String> {
        let engine = std::env::var_os("UE_ENGINE_DIR")
            .map(|p| FConfigFile::optional(&Path::new(&p).join("Config/BaseEngine.ini")))
            .transpose()
            .map_err(|e| format!("Base collision settings: {e}"))?
            .flatten();
        let project = content
            .and_then(Path::parent)
            .map(|p| FConfigFile::optional(&p.join("Config/DefaultEngine.ini")))
            .transpose()
            .map_err(|e| format!("Project collision settings: {e}"))?
            .flatten();
        Self::from_config(&engine.iter().chain(project.iter()).collect::<Vec<_>>())
            .map_err(|e| format!("Collision profiles: {e}"))
    }

    /// Build a table ordered by engine trace channels followed by configured game slots.
    pub fn from_config(configs: &[&FConfigFile]) -> Result<Self, String> {
        let entries = |key: &str| {
            let mut values = Vec::new();
            for config in configs {
                config.apply_array("/Script/Engine.CollisionProfile", key, &mut values)
            }
            values
        };
        let mut defaults = FCollisionResponseContainer::new(Response::Block);
        let mut traces = vec!["Visibility".to_string(), "Camera".to_string()];
        let mut objects = [
            "WorldStatic",
            "WorldDynamic",
            "Pawn",
            "PhysicsBody",
            "Vehicle",
            "Destructible",
        ]
        .map(String::from)
        .to_vec();
        let mut object_slots = BTreeMap::new();
        let mut game = BTreeMap::new();
        for raw in entries("DefaultChannelResponses") {
            let row = FConfigStruct::parse(raw).map_err(|e| format!("Channel declaration: {e}"))?;
            let name = row.get("Name").map_err(|e| format!("Channel name: {e}"))?;
            let response = FCollisionResponseContainer::decode(
                row.member("DefaultResponse").unwrap_or("ECR_Block"),
            )
            .map_err(|e| format!("Default {name}: {e}"))?;
            defaults.set(name, response);
            let trace = row
                .flag("bTraceType")
                .map_err(|e| format!("Channel {name}: {e}"))?;
            {
                let channel = row
                    .get("Channel")
                    .map_err(|e| format!("Channel slot: {e}"))?;
                if let Some(suffix) = channel.strip_prefix("ECC_GameTraceChannel") {
                    let index = suffix
                        .parse::<u8>()
                        .map_err(|e| format!("Trace channel {channel}: {e}"))?;
                    if trace {
                        game.insert(index, name.to_owned());
                    } else {
                        object_slots.insert(index, name.to_owned());
                    }
                }
            }
        }
        traces.extend(game.into_values());
        objects.extend(object_slots.into_values());
        let mut profiles: BTreeMap<String, FCollisionResponseContainer> = BTreeMap::new();
        for key in ["Profiles", "EditProfiles"] {
            for raw in entries(key) {
                let row = FConfigStruct::parse(raw).map_err(|e| format!("{key}: {e}"))?;
                let name = row
                    .get("Name")
                    .map_err(|e| format!("{key} name: {e}"))?
                    .to_ascii_lowercase();
                let entry = if key == "EditProfiles" {
                    let Some(profile) = profiles.get_mut(&name) else {
                        continue;
                    };
                    profile
                } else {
                    match profiles.entry(name.clone()) {
                        std::collections::btree_map::Entry::Vacant(v) => v.insert(defaults.clone()),
                        std::collections::btree_map::Entry::Occupied(mut o) => {
                            o.get_mut().clone_from(&defaults);
                            o.into_mut()
                        }
                    }
                };
                entry
                    .apply(&row)
                    .map_err(|e| format!("Profile {name}: {e}"))?;
            }
        }
        let mut redirects = BTreeMap::new();
        for raw in entries("ProfileRedirects") {
            let row = FConfigStruct::parse(raw).map_err(|e| format!("Profile redirect: {e}"))?;
            let old = row
                .get("OldName")
                .map_err(|e| format!("Old profile: {e}"))?;
            let new = row
                .get("NewName")
                .map_err(|e| format!("New profile: {e}"))?;
            redirects.insert(old.to_ascii_lowercase(), new.to_ascii_lowercase());
        }
        Ok(Self {
            defaults,
            profiles,
            redirects,
            traces,
            objects,
        })
    }

    /// Resolve the object query ordinal independently of trace channels.
    pub fn object_channel(&self, index: i32) -> Option<&str> {
        self.objects
            .get(usize::try_from(index).ok()?)
            .map(String::as_str)
    }

    /// Map Blueprint trace query ordinals to the active project's channel names.
    pub fn trace_channel(&self, index: i32) -> Option<&str> {
        self.traces
            .get(usize::try_from(index).ok()?)
            .map(String::as_str)
    }

    /// Restore defaults for custom response arrays and native profiles without external config.
    pub(crate) fn resolve(&self, profile: &str) -> FCollisionResponseContainer {
        let key = profile.to_ascii_lowercase();
        let key = self.redirects.get(&key).unwrap_or(&key);
        if let Some(value) = self.profiles.get(key) {
            return value.clone();
        }
        match key.as_str() {
            "nocollision" => FCollisionResponseContainer {
                query: false,
                ..FCollisionResponseContainer::new(Response::Ignore)
            },
            "overlapall" | "overlapalldynamic" | "trigger" => {
                FCollisionResponseContainer::new(Response::Overlap)
            }
            _ => self.defaults.clone(),
        }
    }
}
