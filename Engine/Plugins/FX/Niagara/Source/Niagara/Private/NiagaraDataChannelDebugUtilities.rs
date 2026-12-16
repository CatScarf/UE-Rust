use crate::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelGameData, UNiagaraDataChannel,
};
use crate::niagara_data_channel_variable::FNiagaraTypeDefinition;

/// Captured write request record matching `FNiagaraDataChannelDebugUtilities::FChannelWriteRequest`.
#[derive(Clone, Debug)]
pub struct FNDCDebugWriteRequest {
    pub channel_name: String,
    pub debug_source: String,
    pub visible_to_game: bool,
    pub visible_to_cpu_sims: bool,
    pub visible_to_gpu_sims: bool,
    pub tick_group: ETickingGroup,
    pub num_instances: usize,
    pub payload_json: String,
}

/// Per-frame collection of captured NDC writes matching `FFrameDebugData`.
#[derive(Clone, Debug, Default)]
pub struct FNDCFrameDebugData {
    pub frame_number: u64,
    pub write_requests: Vec<FNDCDebugWriteRequest>,
}

/// Debug logger and ring-buffer recorder matching UE `FNiagaraDataChannelDebugUtilities`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataChannelDebugUtilities {
    pub log_writes_to_output_log: i32,
    pub frame_data_to_capture: usize,
    pub frame_data: Vec<FNDCFrameDebugData>,
    pub output_log_lines: Vec<String>,
}

impl FNiagaraDataChannelDebugUtilities {
    /// Record and optionally log one NDC publish request matching `LogWrite`.
    #[allow(clippy::too_many_arguments)]
    pub fn log_write(
        &mut self,
        frame_number: u64,
        channel: &UNiagaraDataChannel,
        debug_source: &str,
        visible_to_game: bool,
        visible_to_cpu_sims: bool,
        visible_to_gpu_sims: bool,
        tick_group: ETickingGroup,
        game_data: Option<&FNiagaraDataChannelGameData>,
        fallback_num_instances: usize,
    ) {
        let num_instances = game_data.map_or(fallback_num_instances, |gd| gd.num() as usize);
        let payload_json =
            game_data.map_or_else(|| "{}".to_string(), |gd| Self::to_json(channel, gd));

        if self.frame_data_to_capture > 0 {
            if self.frame_data.len() > self.frame_data_to_capture {
                self.frame_data.truncate(self.frame_data_to_capture);
            }
            let same_frame = self
                .frame_data
                .last()
                .is_some_and(|f| f.frame_number == frame_number);
            if !same_frame {
                if self.frame_data.len() == self.frame_data_to_capture {
                    self.frame_data.remove(0);
                }
                self.frame_data.push(FNDCFrameDebugData {
                    frame_number,
                    write_requests: Vec::new(),
                });
            }
            if let Some(frame) = self.frame_data.last_mut() {
                frame.write_requests.push(FNDCDebugWriteRequest {
                    channel_name: channel.name.clone(),
                    debug_source: debug_source.to_string(),
                    visible_to_game,
                    visible_to_cpu_sims,
                    visible_to_gpu_sims,
                    tick_group,
                    num_instances,
                    payload_json: payload_json.clone(),
                });
            }
        } else if !self.frame_data.is_empty() {
            self.frame_data.clear();
        }

        if self.log_writes_to_output_log > 0 {
            let extra = if self.log_writes_to_output_log > 1 {
                format!("\n{payload_json}")
            } else {
                String::new()
            };
            self.output_log_lines.push(format!(
                "Frame {frame_number}, TG {}, NDC write by {debug_source} (BP[{}]/CPU[{}]/GPU[{}]): {num_instances} entries to data channel {}{extra}",
                Self::tick_group_to_string(tick_group),
                if visible_to_game { "X" } else { " " },
                if visible_to_cpu_sims { "X" } else { " " },
                if visible_to_gpu_sims { "X" } else { " " },
                channel.name,
            ));
        }
    }

    /// Format all captured frames oldest-to-newest matching `DumpAllWritesToLog`.
    pub fn dump_all_writes_to_log(&self, current_frame: u64) -> Vec<String> {
        if self.frame_data.is_empty() {
            return vec![format!(
                "No writes are currently stored in the log. fx.Niagara.DataChannels.FrameDataToCapture = {}",
                self.frame_data_to_capture
            )];
        }
        let mut lines = vec![format!(
            "Current Frame is {current_frame}, logging data from oldest to newest:"
        )];
        for frame in &self.frame_data {
            lines.push(format!(
                "Frame {}: {} entries",
                frame.frame_number,
                frame.write_requests.len()
            ));
            for req in &frame.write_requests {
                lines.push(format!(
                    "Write by {} (BP[{}]/CPU[{}]/GPU[{}], TG {}): {} entries to data channel {}\n{}",
                    req.debug_source,
                    if req.visible_to_game { "X" } else { " " },
                    if req.visible_to_cpu_sims { "X" } else { " " },
                    if req.visible_to_gpu_sims { "X" } else { " " },
                    Self::tick_group_to_string(req.tick_group),
                    req.num_instances,
                    req.channel_name,
                    req.payload_json
                ));
            }
            lines.push("----------------------------------------------".to_string());
        }
        lines
    }

    /// Serialize `FNiagaraDataChannelGameData` rows to JSON matching `ToJson`.
    pub fn to_json(channel: &UNiagaraDataChannel, data: &FNiagaraDataChannelGameData) -> String {
        let count = data.num();
        let vars = channel.get_variables();
        let mut rows = Vec::with_capacity(count.max(0) as usize);
        for i in 0..count {
            let mut fields = Vec::with_capacity(vars.len());
            for var in vars {
                let val_str = match var.variable.type_definition {
                    FNiagaraTypeDefinition::Double | FNiagaraTypeDefinition::Float => data
                        .read_double(&var.name, i, false)
                        .map_or_else(|| "\"???\"".to_string(), |v| format!("{v}")),
                    FNiagaraTypeDefinition::Vector | FNiagaraTypeDefinition::Vec3 => {
                        data.read_vector(&var.name, i, false).map_or_else(
                            || "\"???\"".to_string(),
                            |v| format!("\"X={} Y={} Z={}\"", v[0], v[1], v[2]),
                        )
                    }
                    FNiagaraTypeDefinition::Vector2D | FNiagaraTypeDefinition::Vec2 => {
                        let mut b = [0u8; 16];
                        if data.read_bytes(&var.name, i, &mut b, false) {
                            let x = f64::from_le_bytes([
                                b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                            ]);
                            let y = f64::from_le_bytes([
                                b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15],
                            ]);
                            format!("\"X={x} Y={y}\"")
                        } else {
                            "\"???\"".to_string()
                        }
                    }
                    FNiagaraTypeDefinition::Vector4
                    | FNiagaraTypeDefinition::Vec4
                    | FNiagaraTypeDefinition::Quat => {
                        let mut b = [0u8; 32];
                        if data.read_bytes(&var.name, i, &mut b, false) {
                            let mut c = [0.0f64; 4];
                            for (dst, chunk) in c.iter_mut().zip(b.as_chunks::<8>().0.iter()) {
                                *dst = f64::from_le_bytes(*chunk);
                            }
                            format!("\"X={} Y={} Z={} W={}\"", c[0], c[1], c[2], c[3])
                        } else {
                            "\"???\"".to_string()
                        }
                    }
                    _ => "\"???\"".to_string(),
                };
                fields.push(format!("\"{}\":{}", var.name, val_str));
            }
            rows.push(format!("{{{}}}", fields.join(",")));
        }
        format!("[{}]", rows.join(","))
    }

    /// Format an `ETickingGroup` name matching `TickGroupToString`.
    pub fn tick_group_to_string(tick_group: ETickingGroup) -> &'static str {
        match tick_group {
            ETickingGroup::PrePhysics => "PrePhysics",
            ETickingGroup::StartPhysics => "StartPhysics",
            ETickingGroup::DuringPhysics => "DuringPhysics",
            ETickingGroup::EndPhysics => "EndPhysics",
            ETickingGroup::PostPhysics => "PostPhysics",
            ETickingGroup::PostUpdateWork => "PostUpdateWork",
            ETickingGroup::LastDemotable => "LastDemotable",
        }
    }
}
