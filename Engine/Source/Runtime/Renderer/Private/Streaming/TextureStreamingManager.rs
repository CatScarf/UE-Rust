use render_core::FShaderParameters;
use std::collections::BTreeMap;
use ue_engine::material_compiler::{FMaterialProgram, FMaterialRegisters};

type Row = [f32; 4];

/// Keep relative material sampler addresses exact independently of mesh storage.
const MAX_TEXTURE_ROWS: usize = 1 << 24;
const MAX_BUFFER_ROWS: usize = (u32::MAX as usize) / 16;

struct FStreamingTexture<'a> {
    rows: &'a [Row],
    allocation: &'a std::sync::Arc<Vec<Row>>,
    start: usize,
    levels: Vec<usize>,
    first: usize,
    address: usize,
}

impl<'a> FStreamingTexture<'a> {
    /// Walk a complete packed mip chain, including the terminal one-texel level.
    fn new(allocation: &'a std::sync::Arc<Vec<Row>>, start: usize) -> Result<Self, String> {
        let rows = allocation
            .get(start..)
            .ok_or("Texture starts outside the material")?;
        let &[w, h, gamma, remaining] = rows.first().ok_or("Missing texture extent")?;
        let [width, height] = [w, h].map(|v| v as usize);
        if !(1..=16384).contains(&width)
            || !(1..=16384).contains(&height)
            || w != width as f32
            || h != height as f32
            || !matches!(gamma, 0. | 1.)
        {
            return Err(format!("Invalid streaming texture {w}x{h}"));
        }
        let mut levels = Vec::new();
        let mut cursor = 0;
        let last = FMaterialProgram::last_mip([width as u32, height as u32], remaining)
            .map_err(|e| format!("Streaming mip header at {start}: {e}"))?;
        for level in 0..=last {
            let x = (width >> level).max(1);
            let y = (height >> level).max(1);
            let expected = [x as f32, y as f32, gamma, (last - level) as f32];
            if rows.get(cursor) != Some(&expected) {
                return Err(format!("Missing {x}x{y} streaming mip at {cursor}"));
            }
            levels.push(cursor);
            cursor += 1 + (x * y).div_ceil(4);
        }
        let rows = rows.get(..cursor).ok_or("Incomplete texture mip chain")?;
        Ok(Self {
            rows,
            allocation,
            start,
            levels,
            first: 0,
            address: 0,
        })
    }

    /// Return the contiguous tail that remains resident in this view.
    fn resident(&self) -> &'a [Row] {
        &self.rows[self.levels[self.first]..]
    }

    /// Count the rows saved by evicting the most detailed resident level.
    fn savings(&self) -> Option<usize> {
        self.levels
            .get(self.first + 1)
            .map(|&next| next - self.levels[self.first])
    }
}

#[derive(Default)]
pub(super) struct FTextureStreamingManager<'a> {
    textures: Vec<FStreamingTexture<'a>>,
    sources: BTreeMap<([u8; 32], usize), usize>,
    bindings: BTreeMap<(*const FMaterialProgram, usize), usize>,
    base: usize,
}

impl<'a> FTextureStreamingManager<'a> {
    /// Share identical package payloads while keeping procedural textures local to the program.
    fn register(&mut self, program: &'a FMaterialProgram) -> Result<(), String> {
        let bindings = program
            .texture_bindings()
            .map_err(|e| format!("Texture references: {e}"))?;
        for offset in bindings {
            let key = (std::ptr::from_ref(program), offset);
            if self.bindings.contains_key(&key) {
                continue;
            }
            let texture = FStreamingTexture::new(&program.textures, offset)
                .map_err(|e| format!("Texture at {offset}: {e}"))?;
            let source = program
                .texture_source_id(offset)
                .map(|id| (id, texture.rows.len()));
            let index = match source.and_then(|id| self.sources.get(&id)) {
                Some(&id) => id,
                None => {
                    let id = self.textures.len();
                    self.textures.push(texture);
                    if let Some(identity) = source {
                        self.sources.insert(identity, id);
                    }
                    id
                }
            };
            self.bindings.insert(key, index);
        }
        Ok(())
    }

    /// Budget unique mip tails after reserving all primitive and material instruction rows.
    pub(super) fn prepare(
        ordered: &[(usize, &'a FMaterialProgram)],
        base: usize,
        mesh_rows: usize,
    ) -> Result<Self, String> {
        let mut pool = Self {
            base,
            ..Self::default()
        };
        let budget = MAX_BUFFER_ROWS
            .checked_sub(base)
            .and_then(|v| v.checked_sub(mesh_rows))
            .ok_or_else(|| {
                format!(
                    "Scene exceeds buffer range with {base} header and {mesh_rows} geometry rows"
                )
            })?
            .min(MAX_TEXTURE_ROWS);
        for &(_, program) in ordered {
            pool.register(program)
                .map_err(|e| format!("Register material texture: {e}"))?;
        }
        let mut used = pool.textures.iter().map(|t| t.rows.len()).sum::<usize>();
        let mut candidates = std::collections::BinaryHeap::new();
        for (slot, texture) in pool.textures.iter().enumerate() {
            if let Some(rows) = texture.savings() {
                candidates.push((rows, slot));
            }
        }
        while used > budget {
            let (saved, slot) = candidates
                .pop()
                .ok_or_else(|| format!("Texture tails require {used} rows, available {budget}"))?;
            used -= saved;
            let texture = &mut pool.textures[slot];
            texture.first += 1;
            if let Some(rows) = texture.savings() {
                candidates.push((rows, slot));
            }
        }
        let mut cursor = 0;
        for texture in &mut pool.textures {
            texture.address = cursor;
            cursor += texture.resident().len();
        }
        Ok(pool)
    }

    /// Locate the first geometry row immediately following the packed texture table.
    pub(super) fn end(&self) -> usize {
        self.base
            + self
                .textures
                .last()
                .map_or(0, |last| last.address + last.resident().len())
    }

    /// Rebase material sampler operands without modifying the persistent hardware program.
    pub(super) fn upload_code(
        &self,
        data: &mut FShaderParameters,
        program: &FMaterialProgram,
        layout: &FMaterialRegisters,
        clock: [f32; 2],
    ) -> Result<(), String> {
        for (index, &row) in program.instructions.iter().enumerate() {
            let [op, x, y, z] = layout.instruction(index, row);
            if row[0] == 29. {
                let seconds = clock[usize::from(x != 0.)];
                let value = if y > 0. { seconds % y } else { seconds };
                data.push([op, value, value], value);
                continue;
            }
            let value = if matches!(row[0] as u8, 11 | 14 | 76..=79) {
                let key = (std::ptr::from_ref(program), z as usize);
                let id = self
                    .bindings
                    .get(&key)
                    .ok_or_else(|| format!("Unbound sampler at {z}"))?;
                self.textures[*id].address as f32
            } else {
                z
            };
            data.push([op, x, y], value);
        }
        if let Some([kind, clip, opacity, refraction]) = layout.optics(program) {
            data.push([kind, clip, opacity], refraction);
        }
        Ok(())
    }

    /// Bind each shared texture once per view without repacking its texels.
    pub(super) fn upload(&self, layout: &mut rhi::FRHISceneLayout<'a>) -> Result<(), String> {
        for texture in &self.textures {
            let end = texture.start + texture.rows.len();
            layout
                .texture(texture.allocation, end - texture.resident().len()..end)
                .map_err(|e| format!("Bind texture tail at {}: {e}", texture.start))?;
        }
        Ok(())
    }

    /// Report unique resources and reductions in the most detailed resident levels.
    pub(super) fn stats(&self) -> (usize, usize, usize) {
        (
            self.textures.len(),
            self.bindings.len() - self.textures.len(),
            self.textures.iter().map(|texture| texture.first).sum(),
        )
    }
}
