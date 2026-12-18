use core_uobject::package::{FPackage, FPackageFileSummary, Table};
use core_uobject::resource::{FNameMap, FObjectExport, FObjectImport};
use ue_engine::material_compiler::FNoiseExpression;
use ue_engine::material_compiler::{
    EBlendMode, EMaterialDomain, FHLSLMaterialTranslator, FMaterialCompiler, FMaterialProgram,
};

struct SyntheticPackage {
    names: Vec<String>,
    imports: Vec<FObjectImport>,
    exports: Vec<Vec<u8>>,
    classes: Vec<(i32, bool)>,
}

impl SyntheticPackage {
    /// Initialize a minimal modern UE5 material package builder.
    fn new() -> Self {
        let base = [
            "None",
            "StructProperty",
            "ExpressionInput",
            "FloatProperty",
            "IntProperty",
            "BoolProperty",
            "ByteProperty",
            "ArrayProperty",
            "ObjectProperty",
            "NameProperty",
        ];
        Self {
            names: base.into_iter().map(str::to_owned).collect(),
            imports: Vec::new(),
            exports: Vec::new(),
            classes: Vec::new(),
        }
    }

    /// Intern a package FName entry and return its 32-bit table index.
    fn name(&mut self, value: &str) -> u32 {
        if let Some(index) = self.names.iter().position(|entry| entry == value) {
            return index as u32;
        }
        self.names.push(value.to_owned());
        (self.names.len() - 1) as u32
    }

    /// Register a negative UClass import for an engine material or node class.
    fn class_import(&mut self, class_name: &str) -> i32 {
        self.imports.push(FObjectImport {
            class_package: "/Script/CoreUObject".into(),
            class_name: "Class".into(),
            name: class_name.into(),
            outer: 0,
            package: "/Script/Engine".into(),
            optional: false,
        });
        -(self.imports.len() as i32)
    }

    /// Append one serialized export object from a builder closure and return its 1-based export index.
    fn export(&mut self, class: i32, asset: bool, build: impl FnOnce(&mut Self) -> Vec<u8>) -> u8 {
        let body = build(self);
        self.classes.push((class, asset));
        self.exports.push(body);
        self.exports.len() as u8
    }

    /// Encode one modern property tag header and raw value bytes.
    fn tag(&mut self, key: &str, types: &[(&str, u32)], value: &[u8]) -> Vec<u8> {
        let mut bytes = (self.name(key) as u64).to_le_bytes().to_vec();
        for &(ty, count) in types {
            bytes.extend((self.name(ty) as u64).to_le_bytes());
            bytes.extend(count.to_le_bytes());
        }
        bytes.extend((value.len() as i32).to_le_bytes());
        bytes.push(0);
        bytes.extend(value);
        bytes
    }

    /// Encode a boolean property tag whose value lives in flag bit 16.
    fn bool_tag(&mut self, key: &str, value: bool) -> Vec<u8> {
        let mut bytes = self.tag(key, &[("BoolProperty", 0)], &[]);
        if let Some(flags) = bytes.last_mut() {
            *flags = if value { 16 } else { 0 };
        }
        bytes
    }

    /// Encode a native expression or material input pin linking an export and output index.
    fn pin(&mut self, key: &str, kind: &str, expr: u8, output: i32) -> Vec<u8> {
        let size = match kind {
            "ColorMaterialInput" | "VectorMaterialInput" => 56,
            "ScalarMaterialInput" => 44,
            _ => 36,
        };
        let mut raw = vec![0; size];
        raw[0..4].copy_from_slice(&i32::from(expr).to_le_bytes());
        raw[4..8].copy_from_slice(&output.to_le_bytes());
        self.tag(key, &[("StructProperty", 1), (kind, 0)], &raw)
    }

    /// Encode a legacy scalar float property tag.
    fn scalar(&mut self, key: &str, value: f32) -> Vec<u8> {
        self.tag(key, &[("FloatProperty", 0)], &value.to_le_bytes())
    }

    /// Encode an int32 property tag.
    fn int(&mut self, key: &str, value: i32) -> Vec<u8> {
        self.tag(key, &[("IntProperty", 0)], &value.to_le_bytes())
    }

    /// Encode a ByteProperty or EnumProperty value resolved through the package FName map.
    fn enum_tag(&mut self, key: &str, enum_name: &str, value: &str) -> Vec<u8> {
        let id = u64::from(self.name(value));
        self.tag(
            key,
            &[("ByteProperty", 1), (enum_name, 0)],
            &id.to_le_bytes(),
        )
    }

    /// Finalize synthetic package bytes and tables for direct compiler calls.
    fn into_package(self) -> (Vec<u8>, FPackage) {
        let mut bytes = Vec::new();
        let mut exports = Vec::with_capacity(self.exports.len());
        for (i, ((class, asset), body)) in self.classes.into_iter().zip(self.exports).enumerate() {
            let offset = bytes.len() as u64;
            bytes.push(0);
            bytes.extend(body);
            bytes.extend([0; 8]);
            let size = bytes.len() as u64 - offset;
            exports.push(FObjectExport {
                super_index: 0,
                template_index: 0,
                class,
                outer: 0,
                name: format!("Node{i}"),
                offset,
                size,
                asset,
                script: 0..size,
            });
        }
        let empty = Table {
            count: 0,
            offset: 0,
        };
        let pkg = FPackage {
            summary: FPackageFileSummary {
                ue4: 522,
                ue5: 1018,
                fortnite_main: Some(171),
                custom_versions: Vec::new(),
                name: "/Game/M16MaterialTest".into(),
                flags: 0,
                flags_offset: 0,
                header: 0,
                thumbnails: 0,
                asset_registry: 0,
                bulk_data_start: 0,
                soft_object_paths: empty,
                names: empty,
                imports: empty,
                exports: empty,
            },
            names: FNameMap(self.names),
            imports: self.imports,
            exports,
        };
        (bytes, pkg)
    }

    /// Materialize the binary package buffer and compile via FMaterialCompiler.
    fn compile(self) -> Result<FMaterialProgram, String> {
        let (bytes, pkg) = self.into_package();
        let deny = |_: &str| Err("Unexpected package import".to_owned());
        FMaterialCompiler::compile(&bytes, &pkg, &[], &deny)
    }
}

/// Build the pair of noise configs and HLSL translator program for M1.6 ops.
fn m1_6_hlsl_program() -> FMaterialProgram {
    let base_noise = FNoiseExpression {
        scale: 0.25,
        quality: 2,
        noise_function: 0,
        turbulence: true,
        levels: 4,
        output_min: -0.5,
        output_max: 1.5,
        level_scale: 2.0,
        tiling: false,
        repeat_size: 256,
    };
    let voronoi = FNoiseExpression {
        noise_function: 5,
        tiling: true,
        turbulence: false,
        ..base_noise.clone()
    };
    FMaterialProgram {
        blend: EBlendMode::Opaque,
        two_sided: true,
        instructions: vec![
            [47., 0., 0., 0.],
            [3., 0., 2., 2.],
            [88., 0., 0., 0.],
            [71., 0., 2., 0.],
            [87., 1., 3., 0.],
            [90., 4., 2., 0.],
            [89., 0., 1., 0.],
            [89., 0., 1., 1.],
            [91., 0., 0., 0.],
            [6., 6., 8., 0.],
            [4., 5., 9., 0.],
        ],
        dims: vec![3, 1, 1, 4, 4, 4, 1, 1, 1, 1, 3],
        noise_expressions: vec![base_noise, voronoi],
        color: 10,
        normal_output: Some(8),
        roughness: 0.5,
        specular: 0.5,
        ..Default::default()
    }
}

/// Verify HLSL translation of Step, EyeAdaptation, EyeAdaptationInverse, Noise and TwoSidedSign.
fn translator_m1_6_hlsl() -> Result<(), String> {
    let mut program = m1_6_hlsl_program();
    let deferred = FHLSLMaterialTranslator::gbuffer(&program, 3)?.ok_or("Missing GBuffer HLSL")?;
    for token in [
        "ResolvedView.Origin",
        "EyeAdaptationLookup()",
        "EyeAdaptationInverseLookup(",
        "step(r1.xxxx,r4_3)",
        "MaterialExpressionNoise(",
        "Noise3D_Multiplexer(",
        "ResolvedView.PrimitiveDeterminantSign",
        "GetFloatFacingSign(In.bIsFrontFace)",
        "// --- MAIN ---",
    ] {
        assert!(deferred.expressions.contains(token), "Missing {token}");
    }
    let card = FHLSLMaterialTranslator::gbuffer(&program, 6)?.ok_or("Missing Card HLSL")?;
    assert!(
        card.expressions
            .contains("LumenCardPass.PrimitiveDeterminantSign")
    );
    program.domain = EMaterialDomain::PostProcess;
    program.emissive_output = Some(5);
    program.two_sided = false;
    program.world_space_normal = true;
    program.normal_output = None;
    let pp = FHLSLMaterialTranslator::gbuffer(&program, 9)?.ok_or("Missing PostProcess HLSL")?;
    assert!(pp.expressions.contains("EyeAdaptationInverseLookup("));
    assert!(!pp.expressions.contains("GetFloatFacingSign"));
    Ok(())
}

/// Populate the synthetic graph nodes exercising WorldPosition, Step, EyeAdaptation, Noise, and Random.
fn build_m1_6_graph(p: &mut SyntheticPackage) {
    let (wp, st, eye, inv, noise, rnd, two) = (
        p.class_import("MaterialExpressionWorldPosition"),
        p.class_import("MaterialExpressionStep"),
        p.class_import("MaterialExpressionEyeAdaptation"),
        p.class_import("MaterialExpressionEyeAdaptationInverse"),
        p.class_import("MaterialExpressionNoise"),
        p.class_import("MaterialExpressionPerInstanceRandom"),
        p.class_import("MaterialExpressionTwoSidedSign"),
    );
    p.export(wp, false, |p| {
        p.enum_tag(
            "WorldPositionShaderOffset",
            "EWorldPositionIncludedOffsets",
            "WPT_CameraRelative",
        )
    });
    p.export(st, false, |p| {
        [
            p.pin("Y", "ExpressionInput", 3, 2),
            p.pin("X", "ExpressionInput", 3, 1),
        ]
        .concat()
    });
    p.export(eye, false, |_| Vec::new());
    p.export(inv, false, |p| {
        [
            p.pin("LightValue", "ExpressionInput", 4, 0),
            p.pin("Alpha", "ExpressionInput", 5, 0),
        ]
        .concat()
    });
    p.export(noise, false, |p| {
        [
            p.scalar("Scale", 2.0),
            p.int("Quality", 3),
            p.enum_tag(
                "NoiseFunction",
                "ENoiseFunction",
                "NOISEFUNCTION_VoronoiALU",
            ),
            p.bool_tag("bTurbulence", false),
            p.int("Levels", 2),
            p.scalar("OutputMin", 0.0),
            p.scalar("OutputMax", 2.0),
            p.scalar("LevelScale", 3.0),
            p.bool_tag("bTiling", true),
            p.int("RepeatSize", 128),
        ]
        .concat()
    });
    p.export(two, false, |_| Vec::new());
    p.export(rnd, false, |_| Vec::new());
}

/// Verify compiler lowering of WorldPosition outputs, Step folding, EyeAdaptation, Noise, and Random.
fn compile_world_step_eye_noise_and_random() -> Result<(), String> {
    let mut p = SyntheticPackage::new();
    let mat = p.class_import("Material");
    let ed = p.class_import("MaterialEditorOnlyData");
    p.export(mat, true, |p| {
        [
            p.bool_tag("TwoSided", true),
            p.tag(
                "EditorOnlyData",
                &[("ObjectProperty", 0)],
                &2i32.to_le_bytes(),
            ),
        ]
        .concat()
    });
    p.export(ed, false, |p| {
        [
            p.pin("BaseColor", "ColorMaterialInput", 6, 0),
            p.pin("EmissiveColor", "ColorMaterialInput", 5, 0),
            p.pin("Normal", "VectorMaterialInput", 7, 0),
            p.pin("Metallic", "ScalarMaterialInput", 8, 0),
            p.pin("Roughness", "ScalarMaterialInput", 9, 0),
        ]
        .concat()
    });
    build_m1_6_graph(&mut p);
    let prog = p.compile()?;
    assert!(prog.two_sided && prog.uses_instance_card_data);
    for op in [47., 87., 88., 89., 90., 91.] {
        assert!(
            prog.instructions.iter().any(|r| r[0] == op),
            "Missing op {op}"
        );
    }
    assert_eq!(prog.noise_expressions.len(), 1);
    let n = &prog.noise_expressions[0];
    assert!(n.scale == 2.0 && n.quality == 3 && n.noise_function == 5 && !n.turbulence);
    assert!(
        n.levels == 2
            && n.output_min == 0.0
            && n.output_max == 2.0
            && n.tiling
            && n.repeat_size == 128
    );
    Ok(())
}

/// Verify Step uniform evaluation and MaterialUniformExpressions linking through vertex_colors.
fn compile_uniform_step() -> Result<(), String> {
    let mut p = SyntheticPackage::new();
    let (mat, ed, uv, st, c_half) = (
        p.class_import("Material"),
        p.class_import("MaterialEditorOnlyData"),
        p.class_import("MaterialExpressionTextureCoordinate"),
        p.class_import("MaterialExpressionStep"),
        p.class_import("MaterialExpressionConstant"),
    );
    p.export(mat, true, |p| {
        p.tag(
            "EditorOnlyData",
            &[("ObjectProperty", 0)],
            &2i32.to_le_bytes(),
        )
    });
    p.export(ed, false, |p| {
        p.pin("BaseColor", "ColorMaterialInput", 4, 0)
    });
    let uv_id = p.export(uv, false, |p| p.int("CoordinateIndex", 0));
    p.export(st, false, |p| {
        [
            p.pin("Y", "ExpressionInput", 5, 0),
            p.pin("X", "ExpressionInput", uv_id, 0),
        ]
        .concat()
    });
    p.export(c_half, false, |p| p.scalar("R", 0.5));
    let (bytes, pkg) = p.into_package();
    let deny = |_: &str| Err("Unexpected package import".to_owned());
    let colors = FMaterialCompiler::vertex_colors(&bytes, &pkg, &[], &deny)?;
    assert_eq!(colors.textures().count(), 0);
    Ok(())
}

/// Build the Layers array payload for LandscapeLayerBlend tests.
fn landscape_layers_tag(p: &mut SyntheticPackage, coord_export: u8) -> Vec<u8> {
    let l0 = [
        p.enum_tag("BlendType", "ELandscapeLayerBlendType", "LB_AlphaBlend"),
        p.pin("LayerInput", "ExpressionInput", coord_export, 0),
        p.scalar("PreviewWeight", 0.75),
        (p.name("None") as u64).to_le_bytes().to_vec(),
    ]
    .concat();
    let l1 = [
        p.enum_tag("BlendType", "ELandscapeLayerBlendType", "LB_WeightBlend"),
        p.scalar("PreviewWeight", 0.25),
        (p.name("None") as u64).to_le_bytes().to_vec(),
    ]
    .concat();
    let mut array = 2i32.to_le_bytes().to_vec();
    array.extend(l0);
    array.extend(l1);
    p.tag(
        "Layers",
        &[
            ("ArrayProperty", 1),
            ("StructProperty", 1),
            ("LayerBlendInput", 0),
        ],
        &array,
    )
}

/// Build SetMaterialAttributes AttributeSetTypes and Inputs tags exercising Normal-first ordering.
fn set_material_attributes_tags(p: &mut SyntheticPackage) -> Vec<u8> {
    let mut guids = 2i32.to_le_bytes().to_vec();
    for guid in [
        [0x679ffb17u32, 0x2bb5422c, 0xad520483, 0x166e0c75],
        [0x0fa2821au32, 0x200f4a4a, 0xb719b789, 0xc1259c64],
    ] {
        for word in guid {
            guids.extend(word.to_le_bytes());
        }
    }
    let mut pins = 3i32.to_le_bytes().to_vec();
    for expr in [4i32, 9, 8] {
        let mut raw = [0u8; 36];
        raw[0..4].copy_from_slice(&expr.to_le_bytes());
        pins.extend(raw);
    }
    [
        p.tag(
            "AttributeSetTypes",
            &[("ArrayProperty", 1), ("StructProperty", 1), ("Guid", 0)],
            &guids,
        ),
        p.tag(
            "Inputs",
            &[
                ("ArrayProperty", 1),
                ("StructProperty", 1),
                ("ExpressionInput", 0),
            ],
            &pins,
        ),
    ]
    .concat()
}

/// Populate Landscape expression nodes wired into MakeMaterialAttributes and SetMaterialAttributes.
fn build_landscape_nodes(p: &mut SyntheticPackage) {
    let (make_attr, blend, coords, sample, weight, vis, grass) = (
        p.class_import("MaterialExpressionMakeMaterialAttributes"),
        p.class_import("MaterialExpressionLandscapeLayerBlend"),
        p.class_import("MaterialExpressionLandscapeLayerCoords"),
        p.class_import("MaterialExpressionLandscapeLayerSample"),
        p.class_import("MaterialExpressionLandscapeLayerWeight"),
        p.class_import("MaterialExpressionLandscapeVisibilityMask"),
        p.class_import("MaterialExpressionLandscapeGrassOutput"),
    );
    p.export(make_attr, false, |p| {
        [
            p.pin("BaseColor", "ExpressionInput", 5, 0),
            p.pin("Roughness", "ExpressionInput", 7, 0),
        ]
        .concat()
    });
    p.export(blend, false, |p| landscape_layers_tag(p, 6));
    p.export(coords, false, |p| {
        [
            p.enum_tag("MappingType", "ETerrainCoordMappingType", "TCMT_YZ"),
            p.scalar("MappingScale", 2.0),
        ]
        .concat()
    });
    p.export(sample, false, |p| p.scalar("PreviewWeight", 0.5));
    p.export(weight, false, |p| {
        [
            p.pin("Base", "ExpressionInput", 10, 0),
            p.scalar("PreviewWeight", 0.5),
        ]
        .concat()
    });
    p.export(vis, false, |_| Vec::new());
    p.export(grass, false, |_| Vec::new());
}

/// Verify Material.bUseMaterialAttributes with Landscape layer expressions compiles end to end.
fn compile_landscape_attributes_and_layers() -> Result<(), String> {
    let mut p = SyntheticPackage::new();
    let (mat, ed, set_attr) = (
        p.class_import("Material"),
        p.class_import("MaterialEditorOnlyData"),
        p.class_import("MaterialExpressionSetMaterialAttributes"),
    );
    p.export(mat, true, |p| {
        [
            p.bool_tag("bUseMaterialAttributes", true),
            p.enum_tag("BlendMode", "EBlendMode", "BLEND_Masked"),
            p.tag(
                "EditorOnlyData",
                &[("ObjectProperty", 0)],
                &2i32.to_le_bytes(),
            ),
        ]
        .concat()
    });
    p.export(ed, false, |p| {
        p.pin("MaterialAttributes", "MaterialAttributesInput", 3, 0)
    });
    p.export(set_attr, false, set_material_attributes_tags);
    build_landscape_nodes(&mut p);
    let prog = p.compile()?;
    assert!(prog.normal_output.is_some() && prog.opacity_output.is_some());
    let deferred =
        FHLSLMaterialTranslator::gbuffer(&prog, 3)?.ok_or("Missing landscape GBuffer")?;
    assert!(deferred.uses_uv);
    Ok(())
}

/// Run Batch 7A M1.6 material expression and shader translator checks.
pub fn run() -> Result<(), String> {
    translator_m1_6_hlsl()?;
    compile_world_step_eye_noise_and_random()?;
    compile_uniform_step()?;
    compile_landscape_attributes_and_layers()
}
