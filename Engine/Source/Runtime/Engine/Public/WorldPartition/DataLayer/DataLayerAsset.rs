use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

/// Runtime vs editor role matching UE's EDataLayerType.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EDataLayerType {
    Runtime = 0,
    #[default]
    Editor = 1,
    Unknown = 2,
}

impl EDataLayerType {
    /// Parse a reflected EDataLayerType enum string into a typed layer variant.
    pub fn from_name(name: &str) -> Self {
        match name.rsplit("::").next().unwrap_or(name) {
            "Runtime" => Self::Runtime,
            "Editor" => Self::Editor,
            _ => Self::Unknown,
        }
    }
}

/// Client/server load filter matching UE's EDataLayerLoadFilter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EDataLayerLoadFilter {
    #[default]
    None = 0,
    ClientOnly = 1,
    ServerOnly = 2,
}

impl EDataLayerLoadFilter {
    /// Parse a reflected EDataLayerLoadFilter enum string.
    pub fn from_name(name: &str) -> Self {
        match name.rsplit("::").next().unwrap_or(name) {
            "ClientOnly" => Self::ClientOnly,
            "ServerOnly" => Self::ServerOnly,
            _ => Self::None,
        }
    }
}

/// Parsed UDataLayerAsset descriptor controlling runtime/editor DataLayer behavior.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UDataLayerAsset {
    pub package_path: String,
    pub asset_name: String,
    pub data_layer_type: EDataLayerType,
    pub load_filter: EDataLayerLoadFilter,
    pub debug_color: [u8; 4],
    pub supports_actor_filters: bool,
}

impl Default for UDataLayerAsset {
    /// Construct an editor-type DataLayer asset matching UE 6 defaults.
    fn default() -> Self {
        Self {
            package_path: String::new(),
            asset_name: String::new(),
            data_layer_type: EDataLayerType::Editor,
            load_filter: EDataLayerLoadFilter::None,
            debug_color: [255; 4],
            supports_actor_filters: false,
        }
    }
}

impl UDataLayerAsset {
    /// Return true when this asset defines a runtime-toggleable DataLayer.
    pub fn is_runtime(&self) -> bool {
        self.data_layer_type == EDataLayerType::Runtime
    }

    /// Parse a serialized UDataLayerAsset package by path and bytes.
    pub fn read(bytes: &[u8], package_path: &str) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Read DataLayerAsset: {e}"))?;
        let export = package
            .exports
            .iter()
            .find(|e| e.asset && package.object(e.class) == Ok("DataLayerAsset"))
            .ok_or_else(|| format!("Missing DataLayerAsset export in {package_path}"))?;
        let tags = FPropertyTag::read(bytes, &package, export)
            .map_err(|e| format!("DataLayerAsset tags: {e}"))?;
        let mut out = Self {
            package_path: package_path.to_owned(),
            asset_name: export.name.clone(),
            ..Self::default()
        };
        if let Some(tag) = tags.iter().find(|t| t.name == "DataLayerType") {
            let v = Self::enum_value(&package, tag)?;
            out.data_layer_type = EDataLayerType::from_name(&v);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "LoadFilter") {
            let v = Self::enum_value(&package, tag)?;
            out.load_filter = EDataLayerLoadFilter::from_name(&v);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bSupportsActorFilters") {
            out.supports_actor_filters = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "DebugColor")
            && tag.data.len() >= 4
        {
            out.debug_color = [tag.data[0], tag.data[1], tag.data[2], tag.data[3]];
        }
        Ok(out)
    }

    /// Resolve either compact byte ordinals or full enum names for enum tags.
    fn enum_value(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<String, String> {
        if let [b] = tag.data {
            return Ok(match b {
                0 => "Runtime".to_owned(),
                1 => "Editor".to_owned(),
                _ => "Unknown".to_owned(),
            });
        }
        package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Enum resolve: {e}"))
    }
}
