use std::collections::BTreeMap;

/// Legacy access context type identifier matching `FNDCAccessContextLegacy`.
pub const NDC_ACCESS_CONTEXT_LEGACY_TYPE: &str = "FNDCAccessContextLegacy";

/// Access context instance carrying a schema type and typed properties (`FNDCAccessContextInst`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FDataChannelAccessContextInst {
    pub struct_type: String,
    pub properties: BTreeMap<String, (String, Vec<u8>)>,
}

impl FDataChannelAccessContextInst {
    /// Return true when bound to a non-empty access context struct type.
    pub fn is_valid(&self) -> bool {
        !self.struct_type.is_empty()
    }

    /// Clear struct type and properties matching `Reset`.
    pub fn reset(&mut self) {
        self.struct_type.clear();
        self.properties.clear();
    }
}

/// Target data channel schema metadata consulted by `FNiagaraDataChannelReference`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FDataChannelSchemaInfo {
    pub asset_id: u64,
    pub expected_context_type: String,
    pub expected_properties: Vec<(String, String)>,
}

/// Reference pairing a data channel asset with an optional custom access context (`FNiagaraDataChannelReference`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelReference {
    pub data_channel_asset_id: Option<u64>,
    pub custom_access_context: bool,
    pub access_context: FDataChannelAccessContextInst,
}

impl FNiagaraDataChannelReference {
    /// Initialize or migrate `access_context` to match the channel's expected schema (`InitAccessContext`).
    pub fn init_access_context(
        &mut self,
        schema: Option<&FDataChannelSchemaInfo>,
        transfer_existing: bool,
    ) {
        if let Some(ch) = schema
            && self.custom_access_context
            && !ch.expected_context_type.is_empty()
            && ch.expected_context_type != NDC_ACCESS_CONTEXT_LEGACY_TYPE
        {
            if self.access_context.is_valid() && transfer_existing {
                if self.access_context.struct_type != ch.expected_context_type {
                    let old_props = std::mem::take(&mut self.access_context.properties);
                    self.access_context.struct_type = ch.expected_context_type.clone();
                    for (prop_name, prop_type) in &ch.expected_properties {
                        if let Some((old_ty, bytes)) = old_props.get(prop_name)
                            && old_ty == prop_type
                        {
                            self.access_context
                                .properties
                                .insert(prop_name.clone(), (old_ty.clone(), bytes.clone()));
                        }
                    }
                }
            } else {
                self.access_context.struct_type = ch.expected_context_type.clone();
                self.access_context.properties.clear();
            }
            return;
        }
        self.access_context.reset();
    }

    /// Switch referenced data channel and refresh access context (`SetDataChannel` & `OnValueChanged`).
    pub fn set_data_channel(&mut self, schema: Option<&FDataChannelSchemaInfo>) {
        let new_id = schema.map(|s| s.asset_id);
        if self.data_channel_asset_id != new_id {
            self.data_channel_asset_id = new_id;
            if schema.is_some() {
                self.init_access_context(schema, true);
            } else {
                self.access_context.reset();
            }
        }
    }

    /// Build a usable transient access context copying custom properties when active (`GetUsableAccessContext`).
    pub fn get_usable_access_context(
        &mut self,
        schema: Option<&FDataChannelSchemaInfo>,
    ) -> FDataChannelAccessContextInst {
        let Some(ch) = schema else {
            return FDataChannelAccessContextInst::default();
        };
        self.init_access_context(Some(ch), true);
        if self.custom_access_context && self.access_context.is_valid() {
            self.access_context.clone()
        } else {
            FDataChannelAccessContextInst {
                struct_type: ch.expected_context_type.clone(),
                properties: BTreeMap::new(),
            }
        }
    }
}
