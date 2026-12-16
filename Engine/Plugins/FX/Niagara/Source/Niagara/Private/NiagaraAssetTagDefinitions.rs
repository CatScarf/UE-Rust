use std::collections::BTreeMap;

/// Asset type bitflags matching `ENiagaraAssetLibraryAssetTypes`.
pub const ASSET_FLAG_EMITTERS: u32 = 1 << 0;
/// Systems asset flag bit.
pub const ASSET_FLAG_SYSTEMS: u32 = 1 << 1;
/// Scripts asset flag bit.
pub const ASSET_FLAG_SCRIPTS: u32 = 1 << 2;

/// Display importance tier matching `ENiagaraAssetTagDefinitionImportance`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraAssetTagDefinitionImportance {
    #[default]
    Primary,
    Secondary,
}

/// Asset tag definition matching UE `FNiagaraAssetTagDefinition`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraAssetTagDefinition {
    pub asset_tag: String,
    pub asset_flags: u32,
    pub description: String,
    pub display_type: ENiagaraAssetTagDefinitionImportance,
    pub color: [f32; 4],
    pub tag_guid: [u32; 4],
}

impl FNiagaraAssetTagDefinition {
    /// Return true if GUID is non-zero and tag name is non-empty (`IsValid`).
    pub fn is_valid(&self) -> bool {
        self.tag_guid != [0, 0, 0, 0] && !self.asset_tag.is_empty()
    }

    /// Return whether tag applies to emitters (`SupportsEmitters`).
    pub fn supports_emitters(&self) -> bool {
        (self.asset_flags & ASSET_FLAG_EMITTERS) != 0
    }

    /// Return whether tag applies to systems (`SupportsSystems`).
    pub fn supports_systems(&self) -> bool {
        (self.asset_flags & ASSET_FLAG_SYSTEMS) != 0
    }

    /// Return whether tag applies to scripts (`SupportsScripts`).
    pub fn supports_scripts(&self) -> bool {
        (self.asset_flags & ASSET_FLAG_SCRIPTS) != 0
    }

    /// Return supported UE Niagara asset class names (`GetSupportedClasses`).
    pub fn get_supported_classes(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.supports_emitters() {
            out.push("UNiagaraEmitter");
        }
        if self.supports_systems() {
            out.push("UNiagaraSystem");
        }
        if self.supports_scripts() {
            out.push("UNiagaraScript");
        }
        out
    }

    /// Format GUID in `DigitsWithHyphens` layout (`GetGuidAsString`).
    pub fn get_guid_as_string(&self) -> String {
        format_guid_hyphens(self.tag_guid)
    }

    /// Check whether an asset registry tag map contains this tag GUID (`DoesAssetDataContainTag`).
    pub fn does_asset_data_contain_tag(&self, asset_tags: &BTreeMap<String, String>) -> bool {
        asset_tags.contains_key(&self.get_guid_as_string())
    }
}

/// Reference to an asset tag definition matching `FNiagaraAssetTagDefinitionReference`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraAssetTagDefinitionReference {
    pub asset_tag_definition_guid: [u32; 4],
}

impl FNiagaraAssetTagDefinitionReference {
    /// Construct a tag reference from a definition.
    pub fn from_definition(def: &FNiagaraAssetTagDefinition) -> Self {
        Self {
            asset_tag_definition_guid: def.tag_guid,
        }
    }

    /// Format referenced GUID with hyphens (`GetGuidAsString`).
    pub fn get_guid_as_string(&self) -> String {
        format_guid_hyphens(self.asset_tag_definition_guid)
    }

    /// Insert non-empty `"  "` tag marker into asset registry tags if absent (`AddTagToAssetRegistryTags`).
    pub fn add_tag_to_asset_registry_tags(&self, registry_tags: &mut BTreeMap<String, String>) {
        registry_tags
            .entry(self.get_guid_as_string())
            .or_insert_with(|| "  ".to_string());
    }
}

/// Format a 128-bit GUID as canonical `XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX`.
fn format_guid_hyphens(g: [u32; 4]) -> String {
    let a = g[0];
    let b = (g[1] >> 16) & 0xFFFF;
    let c = g[1] & 0xFFFF;
    let d = (g[2] >> 16) & 0xFFFF;
    let e_hi = g[2] & 0xFFFF;
    let e_lo = g[3];
    format!("{a:08X}-{b:04X}-{c:04X}-{d:04X}-{e_hi:04X}{e_lo:08X}")
}
