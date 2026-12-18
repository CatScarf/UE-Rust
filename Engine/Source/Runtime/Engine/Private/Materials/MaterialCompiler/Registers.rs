use super::{FMaterialCompiler, FMaterialProgram};

/// Map immutable expression indices to the fixed-size register file of the preview interpreter.
pub struct FMaterialRegisters {
    physical: Vec<u8>,
}

impl FMaterialRegisters {
    const CAPACITY: usize = 64;

    /// Retain graph outputs until export and reclaim intermediates immediately after their last read.
    pub(super) fn allocate(program: &FMaterialProgram) -> Result<Self, String> {
        let count = program.instructions.len();
        if count > 16384 {
            return Err(format!("Invalid material instruction count {count}"));
        }
        let mut last: Vec<_> = (0..count).collect();
        for register in [
            Some(program.color),
            program.roughness_output,
            program.metallic_output,
            program.specular_output,
            program.normal_output,
            program.emissive_output,
            program.subsurface_output,
            program.pixel_depth_offset,
            program.opacity_output,
            program.refraction_output,
            program.ambient_occlusion,
        ]
        .into_iter()
        .flatten()
        {
            let end = last
                .get_mut(register)
                .ok_or_else(|| format!("Invalid material output {register}"))?;
            *end = count;
        }
        for (i, row) in program.instructions.iter().enumerate() {
            for &value in &row[1..1 + FMaterialCompiler::arity(row[0])] {
                let reg = value as usize;
                if reg >= i || value != reg as f32 {
                    return Err(format!("Invalid operand {value} at expression {i}"));
                }
                last[reg] = last[reg].max(i);
            }
        }
        if count <= Self::CAPACITY {
            return Ok(Self {
                physical: Vec::new(),
            });
        }
        let mut physical = Vec::with_capacity(count);
        let mut live_until = [0; Self::CAPACITY];
        for (i, &end) in last.iter().enumerate() {
            // All operands are read before the destination is written.
            let slot = live_until
                .iter()
                .position(|&next| next <= i)
                .ok_or_else(|| {
                    format!(
                        "Material exceeds {} simultaneous values at {i}",
                        Self::CAPACITY
                    )
                })?;
            live_until[slot] = end;
            physical.push(slot as u8);
        }
        Ok(Self { physical })
    }

    /// Keep the compact sequential layout for short programs and remap larger graphs.
    fn register(&self, logical: usize) -> u32 {
        self.physical
            .get(logical)
            .map_or(logical as u32, |&r| u32::from(r))
    }

    /// Pack surface outputs with one-based optional register IDs.
    pub fn outputs(&self, program: &FMaterialProgram) -> u32 {
        let index = |slot: Option<usize>| slot.map_or(0, |r| self.register(r) + 1);
        self.register(program.color)
            | (index(program.roughness_output) << 6)
            | (index(program.metallic_output) << 13)
    }

    /// Encode the remaining shading outputs without overflowing the exact integer range of float32.
    pub fn flags(&self, program: &FMaterialProgram, compiled: bool) -> u32 {
        let index = |slot: Option<usize>| slot.map_or(0, |r| self.register(r) + 1);
        u32::from(compiled)
            | (index(program.normal_output) << 1)
            | (u32::from(program.world_space_normal) << 8)
            | (index(program.specular_output) << 9)
            | (index(program.emissive_output) << 16)
            | (u32::from(program.has_auxiliary_inputs()) << 23)
    }

    /// Describe the optical register assignments for traversal and transparent shading.
    pub fn optics(&self, program: &FMaterialProgram) -> Option<[f32; 4]> {
        let index = |slot: Option<usize>| slot.map_or(0., |r| (self.register(r) + 1) as f32);
        let (kind, clip) = match program.blend {
            super::EBlendMode::Opaque if !program.has_auxiliary_inputs() => return None,
            super::EBlendMode::Opaque => (0., 0.),
            super::EBlendMode::Masked { clip } => (1., clip),
            super::EBlendMode::Additive => (2., 0.),
            super::EBlendMode::Translucent => (3., 0.),
            super::EBlendMode::Modulate => (4., 0.),
        };
        Some([
            kind,
            clip,
            index(program.opacity_output),
            index(program.refraction_output) + 128. * index(program.ambient_occlusion),
        ])
    }

    /// Remap only register operands, leaving swizzles, sampler indices and constants unchanged.
    pub fn instruction(&self, index: usize, mut row: [f32; 4]) -> [f32; 4] {
        if !self.physical.is_empty() {
            let arity = FMaterialCompiler::arity(row[0]);
            for operand in &mut row[1..1 + arity] {
                *operand = self.register(*operand as usize) as f32;
            }
            row[0] += ((self.register(index) + 1) << 8) as f32;
        }
        row
    }
}
