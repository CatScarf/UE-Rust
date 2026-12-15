use super::{FMaterialProgram, UTexture2D};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

type Digest = [u8; 32];
type Cache = BTreeMap<Digest, Weak<FMaterialTextureData>>;

pub struct FMaterialTextureData {
    id: Digest,
    pub(super) full_size: Option<image_wrapper::FImage>,
    rows: Arc<Vec<[f32; 4]>>,
}

impl FMaterialTextureData {
    /// Cache converted source packages only while a material retains their mip chains.
    fn load(bytes: &[u8]) -> Result<Arc<Self>, String> {
        let id = *blake3::hash(bytes).as_bytes();
        Self::load_image(id, || {
            let source = UTexture2D::build_source(bytes, false)
                .map_err(|e| format!("Read texture source: {e}"))?;
            let image = image_wrapper::FImage::decode(&source.image)
                .map_err(|e| format!("Decode material texture: {e}"))?;
            Ok((image, source.srgb, source.generate_mips))
        })
        .map_err(|e| format!("Texture image: {e}"))
    }

    /// Share converted font pages and ordinary textures across material programs.
    pub(crate) fn load_image(
        id: Digest,
        decode: impl FnOnce() -> Result<(image_wrapper::FImage, bool, bool), String>,
    ) -> Result<Arc<Self>, String> {
        static CACHE: Mutex<Cache> = Mutex::new(Cache::new());
        let lock = || {
            CACHE
                .lock()
                .map_err(|e| format!("Material texture cache: {e}"))
        };
        if let Some(texture) = lock()?.get(&id).and_then(Weak::upgrade) {
            return Ok(texture);
        }
        let (image, srgb, generate_mips) = decode().map_err(|e| format!("Decode texture: {e}"))?;
        let mut program = FMaterialProgram::default();
        program
            .append_texture_levels(
                image.width,
                image.height,
                &image.pixels,
                srgb,
                generate_mips,
            )
            .map_err(|e| format!("Build texture mip chain: {e}"))?;
        let head = program.textures.first().ok_or("Missing source mip level")?;
        let full_size =
            (head[0] != image.width as f32 || head[1] != image.height as f32).then_some(image);
        let resource = Arc::new(Self {
            id,
            rows: program.textures,
            full_size,
        });
        let mut cache = lock()?;
        if let Some(existing) = cache.get(&id).and_then(Weak::upgrade) {
            return Ok(existing);
        }
        cache.retain(|_, weak| weak.strong_count() != 0);
        cache.insert(id, Arc::downgrade(&resource));
        Ok(resource)
    }
}

impl FMaterialProgram {
    /// Retain the source identity for identical texture objects across instance overrides.
    pub fn texture_source_id(&self, index: usize) -> Option<Digest> {
        self.sources.get(&index).map(|source| source.id)
    }

    /// Bind a package to this material's local instruction address space.
    pub(super) fn bind_texture(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let source = FMaterialTextureData::load(bytes)
            .map_err(|e| format!("Load material resource: {e}"))?;
        self.bind_source(source)
            .map_err(|e| format!("Bind texture: {e}"))
    }

    /// Assign shared mip data an address in the material texture table.
    pub(super) fn bind_source(
        &mut self,
        source: Arc<FMaterialTextureData>,
    ) -> Result<usize, String> {
        if let Some((&index, _)) = self
            .sources
            .iter()
            .find(|(_, other)| Arc::ptr_eq(other, &source))
        {
            return Ok(index);
        }
        let index = self.textures.len();
        if index + source.rows.len() > 1 << 24 {
            return Err("Material sampler offsets exceed exact float range".into());
        }
        if index == 0 {
            self.textures = source.rows.clone();
        } else {
            Arc::make_mut(&mut self.textures).extend_from_slice(&source.rows);
        }
        self.sources.insert(index, source);
        Ok(index)
    }
}
