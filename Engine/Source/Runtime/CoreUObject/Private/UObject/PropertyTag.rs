use super::{
    package::FPackage,
    resource::{FNameMap, FObjectExport},
};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FPropertyTag<'a> {
    pub name: String,
    pub types: Vec<String>,
    pub index: usize,
    pub flags: u8,
    pub data: &'a [u8],
}

impl<'a> FPropertyTag<'a> {
    /// Read the preorder type nodes using the serialized parameter counts.
    fn type_name(ar: &mut FArchive<'_>, names: &FNameMap) -> Result<Vec<String>, String> {
        let mut nodes = Vec::new();
        let mut remaining = 1usize;
        while remaining != 0 {
            let name = names
                .resolve(ar)
                .map_err(|e| format!("Property type name failed: {e}"))?;
            let children = ar
                .count("inner count")
                .map_err(|e| format!("Invalid type node {name}: {e}"))?;
            remaining = remaining - 1 + children;
            nodes.push(name);
        }
        Ok(nodes)
    }

    /// Read the optional tag fields in their on-disk order.
    fn attributes(ar: &mut FArchive<'_>) -> Result<(u8, usize), String> {
        let flags = ar.take(1).map_err(|e| format!("Missing tag flags: {e}"))?[0];
        if flags & !0x3f != 0 {
            return Err(format!("Unknown property flags {flags:#x}"));
        }
        let index = if flags & 1 != 0 {
            ar.count("property index")
                .map_err(|e| format!("Property index failed: {e}"))?
        } else {
            0
        };
        if flags & 2 != 0 {
            ar.guid()
                .map_err(|e| format!("Property GUID failed: {e}"))?;
        }
        if flags & 4 != 0 {
            Self::extensions(ar).map_err(|e| format!("Tag extensions: {e}"))?;
        }
        Ok((flags, index))
    }

    /// Decode extensions shared by the transitional and compact tag formats.
    fn extensions(ar: &mut FArchive<'_>) -> Result<(), String> {
        let ext = ar.take(1).map_err(|e| format!("Missing extension: {e}"))?[0];
        if ext & !6 != 0 {
            return Err(format!("Unknown tag extension {ext:#x}"));
        }
        if ext & 2 != 0 {
            ar.take(5)
                .map_err(|e| format!("Override data failed: {e}"))?;
        }
        if ext & 4 != 0 {
            ar.boolean()
                .map_err(|e| format!("External flag failed: {e}"))?;
        }
        Ok(())
    }

    /// Read a legacy property header including optional array and struct type metadata.
    pub fn legacy(
        ar: &mut FArchive<'_>,
        names: &FNameMap,
        version: i32,
    ) -> Result<Option<(Self, usize)>, String> {
        let name = names
            .resolve(ar)
            .map_err(|e| format!("Legacy name failed: {e}"))?;
        if name == "None" {
            return Ok(None);
        }
        let mut types = vec![
            names
                .resolve(ar)
                .map_err(|e| format!("{name} type failed: {e}"))?,
        ];
        let size = ar
            .count("size")
            .map_err(|e| format!("{name} size failed: {e}"))?;
        let index = ar
            .count("index")
            .map_err(|e| format!("{name} index failed: {e}"))?;
        let mut flags = 0;
        match types[0].as_str() {
            "StructProperty" => {
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Struct type failed: {e}"))?,
                );
                if version >= 441 {
                    ar.guid().map_err(|e| format!("Struct ID failed: {e}"))?;
                }
            }
            "BoolProperty" => {
                if ar.take(1).map_err(|e| format!("Boolean failed: {e}"))?[0] != 0 {
                    flags |= 16;
                }
            }
            "MapProperty" if version >= 509 => {
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Key type failed: {e}"))?,
                );
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Value type failed: {e}"))?,
                );
            }
            "SetProperty" if version < 509 => {}
            "ArrayProperty" | "SetProperty" | "ByteProperty" | "EnumProperty"
            | "OptionalProperty" => {
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Inner type failed: {e}"))?,
                );
            }
            _ => {}
        }
        if version >= 503
            && ar
                .take(1)
                .map_err(|e| format!("Missing property GUID flag: {e}"))?[0]
                != 0
        {
            ar.guid()
                .map_err(|e| format!("Missing property GUID: {e}"))?;
        }
        if version >= 1011 {
            Self::extensions(ar).map_err(|e| format!("Read {name} extensions: {e}"))?;
        }
        Ok(Some((
            Self {
                name,
                types,
                index,
                flags,
                data: &[],
            },
            size,
        )))
    }

    /// Read a terminated tagged struct while retaining slices of unknown native payloads.
    pub fn fields(
        ar: &mut FArchive<'a>,
        names: &FNameMap,
        version: i32,
    ) -> Result<Vec<Self>, String> {
        let mut fields = Vec::new();
        if version < 1012 {
            if !(315..=522).contains(&version) && !(1002..=1011).contains(&version) {
                return Err(format!("Unsupported legacy tag version {version}"));
            }
            while let Some((mut tag, size)) =
                Self::legacy(ar, names, version).map_err(|e| format!("Legacy tag failed: {e}"))?
            {
                tag.data = ar
                    .take(size)
                    .map_err(|e| format!("Legacy {} failed: {e}", tag.name))?;
                fields.push(tag);
            }
            return Ok(fields);
        }
        loop {
            let name = names
                .resolve(ar)
                .map_err(|e| format!("Field at {} failed: {e}", ar.position))?;
            if name == "None" {
                return Ok(fields);
            }
            let types =
                Self::type_name(ar, names).map_err(|e| format!("{name} type failed: {e}"))?;
            let size = ar
                .count("property size")
                .map_err(|e| format!("{name} length failed: {e}"))?;
            let (flags, index) =
                Self::attributes(ar).map_err(|e| format!("{name} attributes failed: {e}"))?;
            let data = ar
                .take(size)
                .map_err(|e| format!("{name} payload failed: {e}"))?;
            fields.push(Self {
                name,
                types,
                index,
                flags,
                data,
            });
        }
    }

    /// Decode a counted array of tagged structures inside the enclosing property.
    pub fn structures(
        &self,
        names: &FNameMap,
        version: i32,
        kind: &str,
    ) -> Result<Vec<Vec<Self>>, String> {
        let ty = |i| self.types.get(i).map(String::as_str);
        if ty(0) != Some("ArrayProperty") || ty(1) != Some("StructProperty") {
            return Err(format!("Expected a struct array in {}", self.name));
        }
        let mut data = FArchive::new(self.data);
        let count = data
            .count("struct array")
            .map_err(|e| format!("{} count failed: {e}", self.name))?;
        if (500..1012).contains(&version) {
            let (inner, _) = Self::legacy(&mut data, names, version)
                .map_err(|e| format!("{} array header failed: {e}", self.name))?
                .ok_or("Missing struct array tag")?;
            if inner.types.get(1).map(String::as_str) != Some(kind) {
                return Err(format!("Expected legacy {kind} elements"));
            }
        } else if version >= 1012 && ty(2) != Some(kind) {
            return Err(format!("Expected {kind} in {}", self.name));
        }
        if count > self.data.len().saturating_sub(data.position) / 8 {
            return Err(format!("Truncated {} array", self.name));
        }
        let mut items = Vec::new();
        for i in 0..count {
            items.push(
                Self::fields(&mut data, names, version)
                    .map_err(|e| format!("{} element {i} failed: {e}", self.name))?,
            );
        }
        if data.position != self.data.len() {
            return Err(format!("Unexpected bytes after {} array", self.name));
        }
        Ok(items)
    }

    /// Read a signed reference to a native exported or imported object.
    pub fn object_index(&self) -> Result<i32, String> {
        if !matches!(
            self.types.first().map(String::as_str),
            Some("ObjectProperty" | "ClassProperty")
        ) || self.data.len() != 4
        {
            return Err(format!("Expected an object reference in {}", self.name));
        }
        FArchive::new(self.data)
            .i32("object")
            .map_err(|e| format!("{} index failed: {e}", self.name))
    }

    /// Identify export classes with a verified leading tag stream before script offsets.
    pub fn legacy_export(class: &str) -> bool {
        class.starts_with("ParticleModule")
            || class.starts_with("DistributionFloat")
            || class.starts_with("DistributionVector")
            || matches!(
                class,
                "ParticleSystem"
                    | "ParticleSpriteEmitter"
                    | "ParticleLODLevel"
                    | "ParticleSystemComponent"
            )
            || class.starts_with("MaterialExpression")
            || class.ends_with("_C")
            || matches!(
                class,
                "Material"
                    | "Blueprint"
                    | "BlueprintGeneratedClass"
                    | "MaterialEditorOnlyData"
                    | "MaterialInstanceConstant"
                    | "MaterialParameterCollection"
                    | "BodySetup"
                    | "Texture2D"
                    | "TextureLightProfile"
                    | "TextureCube"
                    | "Font"
                    | "InputAxisDelegateBinding"
                    | "InputActionDelegateBinding"
                    | "InputKeyDelegateBinding"
                    | "BoxComponent"
                    | "SphereComponent"
                    | "CapsuleComponent"
                    | "CharacterMovementComponent"
                    | "CameraComponent"
                    | "CineCameraComponent"
                    | "ArrowComponent"
                    | "SpringArmComponent"
                    | "CurveVector"
                    | "CurveLinearColor"
                    | "CurveFloat"
                    | "TextRenderComponent"
                    | "PointLightComponent"
                    | "SpotLightComponent"
                    | "RectLightComponent"
                    | "StaticMesh"
                    | "StaticMeshDescriptionBulkData"
                    | "StaticMeshComponent"
                    | "InstancedStaticMeshComponent"
                    | "SplineMeshComponent"
                    | "SceneComponent"
                    | "SplineComponent"
                    | "SCS_Node"
                    | "SoundCue"
                    | "SoundNodeWavePlayer"
                    | "SoundNodeMixer"
                    | "SoundNodeConcatenator"
                    | "SoundNodeDelay"
                    | "SoundNodeModulator"
                    | "SoundAttenuation"
                    | "ReverbEffect"
                    | "PaperSprite"
                    | "PaperFlipbook"
                    | "PaperSpriteComponent"
                    | "PaperFlipbookComponent"
                    | "AudioComponent"
                    | "AudioVolume"
                    | "WidgetComponent"
                    | "SlatePostBufferBlur"
            )
    }

    /// Resolve a tagged export within a standalone versioned editor package.
    pub fn read(
        bytes: &'a [u8],
        package: &FPackage,
        export: &FObjectExport,
    ) -> Result<Vec<Self>, String> {
        if package.summary.flags & 0x2000 != 0 {
            return Err("Unversioned properties are unsupported".into());
        }
        let version = package.summary.ue5;
        if version < 1010 {
            let class = package
                .object(export.class)
                .map_err(|e| format!("Legacy class failed: {e}"))?;
            if !Self::legacy_export(class) {
                return Err(format!("No script range for {class} at version {version}"));
            }
            let end = export
                .offset
                .checked_add(export.size)
                .ok_or("Legacy export overflow")?;
            let data = bytes
                .get(export.offset as usize..end as usize)
                .ok_or("Missing legacy export payload")?;
            let tags_version = package.summary.property_version();
            return Self::fields(&mut FArchive::new(data), &package.names, tags_version)
                .map_err(|e| format!("Legacy {class} failed: {e}"));
        }
        if export.script.is_empty() {
            return Ok(Vec::new());
        }
        let at = |n: u64| {
            export
                .offset
                .checked_add(n)
                .and_then(|x| usize::try_from(x).ok())
        };
        let start = at(export.script.start).ok_or("Script start overflow")?;
        let end = at(export.script.end).ok_or("Script end overflow")?;
        let data = bytes
            .get(start..end)
            .ok_or_else(|| format!("Missing script payload {start}..{end}"))?;
        let mut ar = FArchive::new(data);
        let control = if version < 1011 {
            0
        } else {
            ar.take(1)
                .map_err(|e| format!("Serialization control failed: {e}"))?[0]
        };
        if control & !2 != 0 {
            return Err(format!("Unsupported class extension {control:#x}"));
        }
        if control & 2 != 0 {
            ar.take(1)
                .map_err(|e| format!("Class override failed: {e}"))?;
        }
        let fields = Self::fields(&mut ar, &package.names, version)
            .map_err(|e| format!("{} properties failed: {e}", export.name))?;
        if ar.position != data.len() {
            return Err(format!(
                "{} trailing script bytes for {}",
                data.len() - ar.position,
                export.name
            ));
        }
        Ok(fields)
    }
}

impl FPackage {
    /// Resolve a top-level imported asset to its owning package.
    pub fn imported_package(&self, index: i32) -> Result<Option<&str>, String> {
        if index == 0 {
            return Ok(None);
        }
        if index > 0 {
            return Err(format!("Expected a package import, got export {index}"));
        }
        let item = self
            .imports
            .get(index.unsigned_abs() as usize - 1)
            .ok_or_else(|| format!("Unknown import {index}"))?;
        let path = if item.outer == 0 {
            &item.package
        } else {
            self.object(item.outer)
                .map_err(|e| format!("Outer of {} failed: {e}", item.name))?
        };
        if !path.starts_with('/') {
            return Err(format!("Invalid package path {path} for {}", item.name));
        }
        Ok(Some(path))
    }

    /// Resolve an object's signed package index without accessing an invalid row.
    pub fn object(&self, index: i32) -> Result<&str, String> {
        if index == 0 {
            return Ok("None");
        }
        let row = index.unsigned_abs() as usize - 1;
        if index < 0 {
            self.imports.get(row).map(|i| i.name.as_str())
        } else {
            self.exports.get(row).map(|e| e.name.as_str())
        }
        .ok_or_else(|| format!("Invalid object index {index}"))
    }
}
