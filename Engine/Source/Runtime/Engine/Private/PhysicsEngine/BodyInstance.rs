use crate::{
    collision_profile::{FCollisionResponseContainer, UCollisionProfile},
    sphere_component::ECollisionResponse,
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

#[derive(Clone, Default, Debug)]
pub struct FBodyInstance {
    profile: Option<String>,
    object: Option<String>,
    query: Option<bool>,
    channels: BTreeMap<String, ECollisionResponse>,
    custom: bool,
}

/// Read name-backed collision enums and channel names.
fn name(package: &FPackage, field: &FPropertyTag<'_>) -> Result<String, String> {
    package
        .names
        .resolve(&mut FArchive::new(field.data))
        .map_err(|e| format!("Collision {}: {e}", field.name))
}

/// Resolve channels through the nested BodyInstance response container.
fn fields<'a>(package: &FPackage, tag: &FPropertyTag<'a>) -> Result<Vec<FPropertyTag<'a>>, String> {
    FPropertyTag::fields(
        &mut FArchive::new(tag.data),
        &package.names,
        package.summary.property_version(),
    )
    .map_err(|e| format!("Decode {}: {e}", tag.name))
}

impl FBodyInstance {
    /// Decode only property overrides that were serialized for this component.
    pub fn read(package: &FPackage, props: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut body = Self::default();
        if let Some(field) = props.iter().find(|t| t.name == "BodyInstance") {
            body.apply(package, field)
                .map_err(|e| format!("Component body: {e}"))?;
        }
        Ok(body)
    }

    /// Preserve template data when a placed component omits an inherited field.
    pub fn inherit(&mut self, parent: &Self) {
        if self.profile.is_none() {
            self.profile.clone_from(&parent.profile)
        }
        if self.object.is_none() {
            self.object.clone_from(&parent.object)
        }
        self.query = self.query.or(parent.query);
        if !self.custom {
            self.channels.clone_from(&parent.channels);
            self.custom = parent.custom;
        }
    }

    /// Rebuild the effective response table after archetype inheritance.
    pub fn resolve(
        &self,
        profiles: &UCollisionProfile,
        default: &str,
    ) -> FCollisionResponseContainer {
        let key = self.profile.as_deref().unwrap_or(default);
        let mut result = profiles.resolve(key);
        if let Some(object) = &self.object {
            result.object.clone_from(object)
        }
        if let Some(enabled) = self.query {
            result.query = enabled
        }
        if self.custom && matches!(key, "Custom" | "None" | "") {
            for (channel, &response) in &self.channels {
                result.set(channel, response)
            }
        }
        result
    }

    /// Read query mode and profile before applying the sparse response container.
    pub(crate) fn apply(
        &mut self,
        package: &FPackage,
        body: &FPropertyTag<'_>,
    ) -> Result<(), String> {
        let tags = fields(package, body).map_err(|e| format!("Body properties: {e}"))?;
        for field in &tags {
            match field.name.as_str() {
                "ObjectType" if field.data.len() == 8 => {
                    let value = name(package, field).map_err(|e| format!("Object channel: {e}"))?;
                    let channel = value.rsplit("::").next().unwrap_or(&value);
                    self.object = Some(channel.strip_prefix("ECC_").unwrap_or(channel).into())
                }
                "CollisionProfileName" => {
                    self.profile =
                        Some(name(package, field).map_err(|e| format!("Collision profile: {e}"))?)
                }
                "CollisionEnabled" => {
                    let mode = name(package, field).map_err(|e| format!("Collision mode: {e}"))?;
                    self.query = Some(
                        FCollisionResponseContainer::queries(&mode)
                            .map_err(|e| format!("Body mode: {e}"))?,
                    );
                }
                "CollisionResponses" => self
                    .responses(package, field)
                    .map_err(|e| format!("Body channels: {e}"))?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Read FResponseChannel entries keyed by their project trace channel names.
    fn responses(
        &mut self,
        package: &FPackage,
        container: &FPropertyTag<'_>,
    ) -> Result<(), String> {
        let entries =
            fields(package, container).map_err(|e| format!("Collision responses: {e}"))?;
        for array in entries.iter().filter(|f| f.name == "ResponseArray") {
            self.custom = true;
            self.channels.clear();
            let rows = array
                .structures(
                    &package.names,
                    package.summary.property_version(),
                    "ResponseChannel",
                )
                .map_err(|e| format!("Response entries: {e}"))?;
            for row in rows {
                let channel = row
                    .iter()
                    .find(|t| t.name == "Channel")
                    .ok_or("Missing response channel")?;
                let channel = name(package, channel).map_err(|e| format!("Trace channel: {e}"))?;
                let response = if let Some(field) = row.iter().find(|t| t.name == "Response") {
                    let mode =
                        name(package, field).map_err(|e| format!("Response {channel}: {e}"))?;
                    FCollisionResponseContainer::decode(&mode)
                        .map_err(|e| format!("Channel {channel}: {e}"))?
                } else {
                    ECollisionResponse::Block
                };
                self.channels.insert(channel, response);
            }
        }
        Ok(())
    }
}
