/// RGBA channel letters matching `FNiagaraDataInterfaceRWAttributeHelper::Channels`.
pub const RW_ATTRIBUTE_CHANNELS: [&str; 4] = ["r", "g", "b", "a"];

/// Specifier key for attribute name matching `UNiagaraDataInterfaceRWBase::NAME_Attribute`.
pub const RW_ATTRIBUTE_SPECIFIER_NAME: &str = "Attribute";

/// Generated shader function entry inspected by `FNiagaraDataInterfaceRWAttributeHelper::Init`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FRwGeneratedFunctionSpec {
    pub definition_name: String,
    pub attribute_name: Option<String>,
    pub value_type_name: String,
    pub num_channels: usize,
}

/// Packed attribute descriptor built by `FNiagaraDataInterfaceRWAttributeHelper`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FRwAttributeInfo {
    pub name: String,
    pub value_type_name: String,
    pub num_channels: usize,
    pub channel_offset: usize,
    pub attribute_index: usize,
}

/// Grid2D/Grid3D named-attribute channel allocator matching `FNiagaraDataInterfaceRWAttributeHelper`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceRWAttributeHelper {
    pub attribute_infos: Vec<FRwAttributeInfo>,
    pub total_channels: usize,
}

impl FNiagaraDataInterfaceRWAttributeHelper {
    /// Collect unique attributes, assign channel offsets, and detect type mismatches (`Init`).
    pub fn init(&mut self, functions: &[FRwGeneratedFunctionSpec]) -> Vec<String> {
        self.attribute_infos.clear();
        self.total_channels = 0;
        let mut warnings = Vec::new();

        for func in functions {
            let Some(ref attr_name) = func.attribute_name else {
                continue;
            };
            if let Some(existing) = self.find_attribute_info(attr_name) {
                if existing.value_type_name != func.value_type_name {
                    warnings.push(format!(
                        "Same name, different types! {} vs {}, Attribute {}",
                        func.value_type_name, existing.value_type_name, existing.name
                    ));
                }
                continue;
            }
            let attr_idx = self.attribute_infos.len();
            self.attribute_infos.push(FRwAttributeInfo {
                name: attr_name.clone(),
                value_type_name: func.value_type_name.clone(),
                num_channels: func.num_channels,
                channel_offset: self.total_channels,
                attribute_index: attr_idx,
            });
            self.total_channels += func.num_channels;
        }
        warnings
    }

    /// Look up attribute info by name matching `FindAttributeInfo`.
    pub fn find_attribute_info(&self, attribute_name: &str) -> Option<&FRwAttributeInfo> {
        self.attribute_infos
            .iter()
            .find(|a| a.name == attribute_name)
    }

    /// Format the flat channel index string for an attribute channel (`GetAttributeIndex`).
    pub fn get_attribute_index(info: &FRwAttributeInfo, channel: usize) -> String {
        format!("{}", info.channel_offset + channel)
    }

    /// Return HLSL vector suffix for `total_channels` (`GetGridChannelString`).
    pub fn get_grid_channel_string(&self) -> String {
        if self.total_channels > 1 {
            self.total_channels.to_string()
        } else {
            String::new()
        }
    }

    /// Return `(NumChannelsString, AttrGridChannels)` swizzle strings matching `GetChannelStrings`.
    pub fn get_channel_strings(attribute_index: usize, num_channels: usize) -> (String, String) {
        let num_str = if num_channels > 1 {
            num_channels.to_string()
        } else {
            String::new()
        };
        let mut swizzle = String::new();
        for i in 0..num_channels {
            if let Some(&ch) = RW_ATTRIBUTE_CHANNELS.get(attribute_index + i) {
                swizzle.push_str(ch);
            }
        }
        (num_str, swizzle)
    }
}
