use crate::niagara_data_channel_accessor::{UNiagaraDataChannelReader, UNiagaraDataChannelWriter};
use crate::niagara_data_channel_game_data::FNiagaraDataChannelGameDataBuffer;
use hashbrown::HashMap;

/// Outcome of a single-element Blueprint data channel read matching `ENiagartaDataChannelReadResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDataChannelReadResult {
    Success,
    #[default]
    Failure,
}

/// Property value stored inside a dynamic `FNDCAccessContextInst`.
#[derive(Clone, Debug, PartialEq)]
pub enum FNDCAccessContextValue {
    Bool(bool),
    Int32(i32),
    Float(f64),
    Vector([f64; 3]),
    String(String),
}

/// Dynamic access context struct instance matching UE `FNDCAccessContextInst`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDCAccessContextInst {
    pub struct_type_name: String,
    pub properties: HashMap<String, FNDCAccessContextValue>,
}

impl FNDCAccessContextInst {
    /// Initialize a typed access context matching `execMakeNDCAccessContextInstance`.
    pub fn init(struct_type_name: impl Into<String>) -> Self {
        Self {
            struct_type_name: struct_type_name.into(),
            properties: HashMap::new(),
        }
    }

    /// Return true when a valid access context struct type is set matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.struct_type_name.is_empty()
    }

    /// Set a single property verifying type compatibility matching `execSetSinglePropertyInNDCAccessContextInstance`.
    pub fn set_single_property(
        &mut self,
        expected_struct: &str,
        property_name: &str,
        value: FNDCAccessContextValue,
    ) -> Result<(), String> {
        if !self.is_valid() || self.struct_type_name != expected_struct {
            return Err("Incompatible NDC access context struct type".to_string());
        }
        if let Some(existing) = self.properties.get(property_name)
            && std::mem::discriminant(existing) != std::mem::discriminant(&value)
        {
            return Err(format!("Mismatched property type for {property_name}"));
        }
        self.properties.insert(property_name.to_string(), value);
        Ok(())
    }

    /// Read a single property matching `execGetSinglePropertyInNDCAccessContextInstance`.
    pub fn get_single_property(
        &self,
        expected_struct: &str,
        property_name: &str,
    ) -> Result<&FNDCAccessContextValue, String> {
        if !self.is_valid() || self.struct_type_name != expected_struct {
            return Err("Incompatible NDC access context struct type".to_string());
        }
        self.properties
            .get(property_name)
            .ok_or_else(|| format!("Property {property_name} not found"))
    }
}

/// World-level data channel handler registry backing `UNiagaraDataChannelLibrary`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataChannelWorldRegistry {
    channels: HashMap<String, FNiagaraDataChannelGameDataBuffer>,
    subscribers: HashMap<String, Vec<(i32, String)>>,
    next_token: i32,
}

impl FNiagaraDataChannelWorldRegistry {
    /// Register a channel with its initial game-data buffer.
    pub fn register_channel(
        &mut self,
        channel_name: impl Into<String>,
        buffer: FNiagaraDataChannelGameDataBuffer,
    ) {
        self.channels.insert(channel_name.into(), buffer);
    }

    /// Borrow a registered channel's game-data buffer.
    pub fn find_channel(&self, channel_name: &str) -> Option<&FNiagaraDataChannelGameDataBuffer> {
        self.channels.get(channel_name)
    }

    /// Replace a registered channel's game-data buffer after a write completes.
    pub fn commit_channel(
        &mut self,
        channel_name: &str,
        updated: FNiagaraDataChannelGameDataBuffer,
    ) {
        self.channels.insert(channel_name.to_string(), updated);
    }

    /// Advance all registered channels to the next frame.
    pub fn begin_frame_all(&mut self) {
        for buf in self.channels.values_mut() {
            buf.begin_frame();
        }
    }

    /// Return subscriber count for `channel_name`.
    pub fn subscriber_count(&self, channel_name: &str) -> usize {
        self.subscribers
            .get(channel_name)
            .map(Vec::len)
            .unwrap_or(0)
    }
}

/// Blueprint and C++ Niagara Data Channel function library matching `UNiagaraDataChannelLibrary`.
pub struct UNiagaraDataChannelLibrary;

impl UNiagaraDataChannelLibrary {
    /// Create a configured writer for `channel_name` matching `CreateDataChannelWriter`.
    pub fn create_data_channel_writer(
        registry: &FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        count: usize,
        b_visible_to_game: bool,
        b_visible_to_cpu: bool,
        b_visible_to_gpu: bool,
        debug_source: &str,
    ) -> Option<UNiagaraDataChannelWriter> {
        if count == 0 {
            return None;
        }
        let buf = registry.find_channel(channel_name)?.clone();
        let mut writer = UNiagaraDataChannelWriter::default();
        if writer.begin_write(
            buf,
            count,
            b_visible_to_game,
            b_visible_to_cpu,
            b_visible_to_gpu,
            debug_source,
        ) {
            Some(writer)
        } else {
            None
        }
    }

    /// Create a writer gated by a valid access context matching `CreateDataChannelWriter_WithContext`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_data_channel_writer_with_context(
        registry: &FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        access_context: &FNDCAccessContextInst,
        count: usize,
        b_visible_to_game: bool,
        b_visible_to_cpu: bool,
        b_visible_to_gpu: bool,
        debug_source: &str,
    ) -> Option<UNiagaraDataChannelWriter> {
        if !access_context.is_valid() {
            return None;
        }
        Self::create_data_channel_writer(
            registry,
            channel_name,
            count,
            b_visible_to_game,
            b_visible_to_cpu,
            b_visible_to_gpu,
            debug_source,
        )
    }

    /// Create a reader for `channel_name` matching `CreateDataChannelReader`.
    pub fn create_data_channel_reader(
        registry: &FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        b_read_previous_frame: bool,
    ) -> Option<UNiagaraDataChannelReader> {
        let buf = registry.find_channel(channel_name)?.clone();
        let mut reader = UNiagaraDataChannelReader::default();
        if reader.begin_read(buf, b_read_previous_frame) {
            Some(reader)
        } else {
            None
        }
    }

    /// Create a reader gated by a valid access context matching `CreateDataChannelReader_WithContext`.
    pub fn create_data_channel_reader_with_context(
        registry: &FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        access_context: &FNDCAccessContextInst,
        b_read_previous_frame: bool,
    ) -> Option<UNiagaraDataChannelReader> {
        if !access_context.is_valid() {
            return None;
        }
        Self::create_data_channel_reader(registry, channel_name, b_read_previous_frame)
    }

    /// Query readable element count matching `GetDataChannelElementCount`.
    pub fn get_data_channel_element_count(
        registry: &FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        b_read_previous_frame: bool,
    ) -> usize {
        Self::create_data_channel_reader(registry, channel_name, b_read_previous_frame)
            .map(|r| r.num())
            .unwrap_or(0)
    }

    /// Query element count gated by a valid access context matching `GetDataChannelElementCount_WithContext`.
    pub fn get_data_channel_element_count_with_context(
        registry: &FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        access_context: &FNDCAccessContextInst,
        b_read_previous_frame: bool,
    ) -> usize {
        Self::create_data_channel_reader_with_context(
            registry,
            channel_name,
            access_context,
            b_read_previous_frame,
        )
        .map(|r| r.num())
        .unwrap_or(0)
    }

    /// Register a publish subscription and return its unsubscribe token matching `SubscribeToNiagaraDataChannel`.
    pub fn subscribe_to_niagara_data_channel(
        registry: &mut FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        listener_tag: impl Into<String>,
    ) -> Option<i32> {
        if !registry.channels.contains_key(channel_name) {
            return None;
        }
        registry.next_token = registry.next_token.saturating_add(1);
        let token = registry.next_token;
        registry
            .subscribers
            .entry(channel_name.to_string())
            .or_default()
            .push((token, listener_tag.into()));
        Some(token)
    }

    /// Remove a subscription by token matching `UnsubscribeFromNiagaraDataChannel`.
    pub fn unsubscribe_from_niagara_data_channel(
        registry: &mut FNiagaraDataChannelWorldRegistry,
        channel_name: &str,
        unsubscribe_token: i32,
    ) -> bool {
        if let Some(list) = registry.subscribers.get_mut(channel_name) {
            let before = list.len();
            list.retain(|(tok, _)| *tok != unsubscribe_token);
            return list.len() != before;
        }
        false
    }
}
