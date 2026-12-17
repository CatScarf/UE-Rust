use asset_registry::{FAssetData, FAssetRegistry};
use std::path::Path;
use ue_projects::FProjectDescriptor;

/// Compile native material inputs and report the resolved layers and pixel program.
fn material(path: &Path) -> crate::Outcome<()> {
    use ue_engine::material_input::FMaterialGraph;
    let file = path
        .canonicalize()
        .map_err(|e| format!("Resolve material path: {e}"))?;
    let content = file
        .ancestors()
        .skip(1)
        .find(|dir| {
            dir.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("Content"))
        })
        .ok_or("Expected a material beneath a Content mount")?;
    let mounts = game_project_generation::UTemplateProjectDefs::read(content)
        .map_err(|e| format!("Read content mounts: {e}"))?;
    let graph = FMaterialGraph::load(&file, |name| {
        mounts
            .resolve(name)
            .map_err(|e| format!("Resolve {name}: {e}"))
    })
    .map_err(|e| format!("Read material graph: {e}"))?;
    eprintln!("Layers: {}", graph.layers.join(" -> "));
    let surface = graph
        .surface
        .map_err(|e| format!("Compile material: {e}"))?;
    let binding = |value: f32, output: Option<usize>| {
        output.map_or_else(|| value.to_string(), |i| format!("r{i}"))
    };
    let program = surface.program.as_deref();
    eprintln!(
        "Roughness {} Metallic {} Specular {} Sky terms {}",
        binding(
            surface.inputs.roughness,
            program.and_then(|p| p.roughness_output)
        ),
        binding(
            surface.inputs.metallic,
            program.and_then(|p| p.metallic_output)
        ),
        binding(
            surface.inputs.specular,
            program.and_then(|p| p.specular_output)
        ),
        surface.sky_terms
    );
    if let Some(program) = surface.program {
        let shader = ue_engine::material_compiler::FMaterialShader::translate(&program)
            .map_err(|e| format!("Translate material expressions: {e}"))?;
        eprintln!(
            "Material: {} instructions, {} texture bytes, {} HLSL bytes",
            program.instructions.len(),
            std::mem::size_of_val(program.textures.as_slice()),
            shader.source().len()
        );
    } else {
        eprintln!("Base color: {:?}", surface.inputs.base_color);
    }
    Ok(())
}

/// Inspect linked function signatures and stored script ranges without executing the package.
fn blueprint(path: &Path, disassemble: Option<&str>) -> crate::Outcome<()> {
    let bytes = std::fs::read(path).map_err(|e| format!("Read Blueprint: {e}"))?;
    let package = core_uobject::package::FPackage::read(&bytes)
        .map_err(|e| format!("Read Blueprint tables: {e}"))?;
    let mut functions = 0;
    for export in &package.exports {
        if package
            .object(export.class)
            .map_err(|e| format!("Resolve class of {}: {e}", export.name))?
            != "Function"
        {
            continue;
        }
        let f = core_uobject::UFunction::read(&bytes, &package, export)
            .map_err(|e| format!("Read function {}: {e}", export.name))?;
        let script = f
            .bytecode(&package)
            .map_err(|e| format!("Decode {}: {e}", f.name))?;
        if let Some(method) = disassemble {
            if !f.name.eq_ignore_ascii_case(method) {
                continue;
            }
            for stmt in &script.statements {
                eprintln!(
                    "{}",
                    stmt.disassemble(&package)
                        .map_err(|e| format!("Disassemble {method}: {e}"))?
                );
            }
        }
        let mut calls = std::collections::BTreeSet::new();
        let mut nodes = 0usize;
        for statement in &script.statements {
            let mut status = Ok(());
            statement.visit(&mut |expr| {
                nodes += 1;
                match expr.call(&package) {
                    Ok(Some(name)) => {
                        calls.insert(name);
                    }
                    Ok(None) => {}
                    Err(e) => status = Err(e),
                }
            });
            status.map_err(|e| format!("Resolve calls in {}: {e}", f.name))?;
        }
        let owner = package
            .object(f.owner)
            .map_err(|e| format!("Function owner: {e}"))?;
        let graph = package
            .object(f.event_graph_function)
            .map_err(|e| format!("Event target: {e}"))?;
        let params = f
            .properties
            .iter()
            .filter(|p| p.is_parameter())
            .map(|p| format!("{} {}", p.kind, p.name))
            .collect::<Vec<_>>();
        eprintln!(
            "{owner}.{}({}) fields={} flags={:#x} script={}/{} graph={graph}@{} expressions={nodes} calls={calls:?}",
            f.name,
            params.join(", "),
            f.properties.len(),
            f.flags,
            f.script.len(),
            f.bytecode_size,
            f.event_graph_offset
        );
        functions += 1;
    }
    if functions == 0
        && let Some(method) = disassemble
    {
        return Err(format!("No function {method}"));
    }
    eprintln!("Loaded {functions} UFunction exports");
    Ok(())
}

/// Execute a linked input graph on an isolated locally controlled character.
fn invoke(path: &Path, method: &str, params: &[String]) -> crate::Outcome<()> {
    use core_uobject::frame::{FScriptClass, Value};
    let bytes = std::fs::read(path).map_err(|e| format!("Read script package: {e}"))?;
    let package = core_uobject::package::FPackage::read(&bytes)
        .map_err(|e| format!("Script package tables: {e}"))?;
    let mut target = None;
    for export in package
        .exports
        .iter()
        .filter(|e| e.name.eq_ignore_ascii_case(method))
    {
        if package
            .object(export.class)
            .map_err(|e| format!("Class of {method}: {e}"))?
            == "Function"
            && target.replace(export).is_some()
        {
            return Err(format!("Ambiguous function {method}"));
        }
    }
    let export = target.ok_or_else(|| format!("Unknown function {method}"))?;
    let f = core_uobject::UFunction::read(&bytes, &package, export)
        .map_err(|e| format!("Load {method}: {e}"))?;
    let mut args = Vec::new();
    let mut values = params.iter();
    for p in f
        .properties
        .iter()
        .filter(|p| p.is_parameter() && p.flags & 0x400 == 0)
    {
        let s = values.next().ok_or_else(|| format!("Missing {}", p.name))?;
        args.push(match p.kind.as_str() {
            "IntProperty" => Value::Int(s.parse().map_err(|e| format!("Parse {}: {e}", p.name))?),
            "FloatProperty" => {
                Value::Float(s.parse().map_err(|e| format!("Parse {}: {e}", p.name))?)
            }
            "DoubleProperty" => {
                Value::Double(s.parse().map_err(|e| format!("Parse {}: {e}", p.name))?)
            }
            "BoolProperty" => Value::Bool(s.parse().map_err(|e| format!("Parse {}: {e}", p.name))?),
            "ObjectProperty" if s.eq_ignore_ascii_case("None") => Value::Object(0),
            "StructProperty" => {
                let kind = package
                    .object(*p.references.first().ok_or("No parameter struct")?)
                    .map_err(|e| format!("Parameter type: {e}"))?;
                let v = s
                    .split(',')
                    .map(|n| n.parse::<f64>().map_err(|e| format!("Parse {kind}: {e}")))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("Parameter {}: {e}", p.name))?;
                match (kind, v.as_slice()) {
                    ("Vector2D", [x, y]) => Value::Vector2([*x, *y]),
                    ("Vector", [x, y, z]) => Value::Vector([*x, *y, *z]),
                    ("InputActionValue", [x]) => Value::InputAction([*x, 0., 0.]),
                    ("InputActionValue", [x, y]) => Value::InputAction([*x, *y, 0.]),
                    ("InputActionValue", [x, y, z]) => Value::InputAction([*x, *y, *z]),
                    _ => return Err(format!("Invalid {kind} argument {s}")),
                }
            }
            other => return Err(format!("Unsupported input {other}")),
        });
    }
    if values.next().is_some() {
        return Err(format!("Too many arguments for {method}"));
    }
    let class = FScriptClass::load(&package, &bytes, f.owner)
        .map_err(|e| format!("Link script class: {e}"))?;
    let mut character = ue_engine::character::ACharacter::default();
    character.pawn.local_player = true;
    let result = class
        .process_event(
            method,
            &args,
            &mut enhanced_input::UEnhancedInputLibrary(&mut character),
            &mut Default::default(),
        )
        .map_err(|e| format!("Execute {method}: {e}"))?;
    eprintln!(
        "{method}({args:?}) returned {result:?}, movement={:?}, rotation={:?}, pressed_jump={}",
        character.pawn.control_input_vector, character.pawn.rotation_input, character.pressed_jump
    );
    Ok(())
}

/// Parse a finite scalar or comma-separated input vector.
fn input_value(action: &str, raw: &str) -> crate::Outcome<[f64; 3]> {
    let mut value = [0f64; 3];
    for (i, s) in raw.split(',').enumerate() {
        let n = s
            .parse::<f64>()
            .map_err(|e| format!("Input {action}: {e}"))?;
        if !n.is_finite() || i >= 3 {
            return Err(format!("Invalid action value {raw}"));
        }
        value[i] = n;
    }
    Ok(value)
}

/// Dispatch serialized delegates from action events or physical key changes.
fn input(path: &Path, sequence: &[String], mode: &str) -> crate::Outcome<()> {
    use enhanced_input::{FInputActionInstance, UEnhancedInputActionDelegateBinding};
    let mut expected = None;
    let mut startup = None;
    let file = if path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("uproject"))
    {
        FProjectDescriptor::read(path).map_err(|e| format!("Input project: {e}"))?;
        let root = path.parent().ok_or("No project directory")?;
        let content = root.join("Content");
        let config = ue_core::config::FConfigFile::read(&root.join("Config/DefaultEngine.ini"))
            .map_err(|e| format!("Project config: {e}"))?;
        let game = ue_engine::game_mode_base::AGameModeBase::load(&content, &config)
            .map_err(|e| format!("Project game mode: {e}"))?;
        eprintln!(
            "Mode={} controller={} pawn={}",
            game.class.name, game.player_controller_class.name, game.default_pawn_class.name
        );
        let pawn = game
            .default_pawn_class
            .file(&content)
            .map_err(|e| format!("Pawn path: {e}"))?;
        if mode == "--play-input" {
            let layers = game
                .player_controller_class
                .hierarchy(&content)
                .map_err(|e| format!("Project controller: {e}"))?;
            startup = Some(
                enhanced_input::UEnhancedInputLocalPlayerSubsystem::startup_hierarchy(
                    &content, &layers,
                )
                .map_err(|e| format!("Controller startup: {e}"))?,
            );
        }
        expected = Some(game.default_pawn_class);
        pawn
    } else {
        path.to_owned()
    };
    let bytes =
        std::fs::read(&file).map_err(|e| format!("Read input package {}: {e}", file.display()))?;
    let package =
        core_uobject::package::FPackage::read(&bytes).map_err(|e| format!("Input tables: {e}"))?;
    let owner = expected
        .map(|c| c.index(&package))
        .transpose()
        .map_err(|e| format!("Configured pawn: {e}"))?;
    let mut delegates = UEnhancedInputActionDelegateBinding::load(&bytes, &package)
        .map_err(|e| format!("Load input delegates: {e}"))?;
    delegates.retain(|d| owner.is_none_or(|id| id == d.owner));
    let [binding] = delegates.as_slice() else {
        return Err(format!(
            "Expected one input class, found {}",
            delegates.len()
        ));
    };
    let mut component = binding
        .bind(&bytes, &package)
        .map_err(|e| format!("Bind input: {e}"))?;
    let mut character = ue_engine::character::ACharacter::default();
    character.pawn.local_player = true;
    if mode != "--input" {
        let (context, keys) = if mode == "--play-input" {
            (startup.ok_or("Expected a game project")?, sequence)
        } else {
            let (file, keys) = sequence.split_first().ok_or("Missing mapping context")?;
            (
                enhanced_input::UInputMappingContext::load(Path::new(file))
                    .map_err(|e| format!("Context {file}: {e}"))?,
                keys,
            )
        };
        let (pairs, rest) = keys.as_chunks::<2>();
        if !rest.is_empty() || pairs.is_empty() {
            return Err("Expected KEY VALUE pairs".into());
        }

        eprintln!(
            "{} mappings, {} actions",
            context.mappings.len(),
            context.actions.len()
        );
        let mut player = enhanced_input::UEnhancedPlayerInput::new(context);
        for [key, raw] in pairs {
            character.pawn.consume_movement_input_vector();
            character.pawn.rotation_input = [0.; 3];
            if !player.input_key(
                key,
                input_value(key, raw).map_err(|e| format!("Key {key}: {e}"))?,
            ) {
                return Err(format!("Unmapped key {key}"));
            }
            let count = player
                .tick(0., &mut component, &mut character)
                .map_err(|e| format!("Process {key}: {e}"))?;
            eprintln!(
                "{key}={raw} callbacks={count} movement={:?} rotation={:?} pressed_jump={}",
                character.pawn.control_input_vector,
                character.pawn.rotation_input,
                character.pressed_jump
            );
        }
        character.pawn.consume_movement_input_vector();
        character.pawn.rotation_input = [0.; 3];
        let count = player
            .tick(0., &mut component, &mut character)
            .map_err(|e| format!("Final frame: {e}"))?;
        eprintln!(
            "Next frame callbacks={count} movement={:?} rotation={:?} pressed_jump={}",
            character.pawn.control_input_vector,
            character.pawn.rotation_input,
            character.pressed_jump
        );
        return Ok(());
    }
    let (events, rest) = sequence.as_chunks::<3>();
    if !rest.is_empty() || events.is_empty() {
        return Err("Expected ACTION EVENT VALUE triples".into());
    }
    for [action, trigger, raw] in events {
        let event = trigger
            .parse()
            .map_err(|e| format!("Trigger for {action}: {e}"))?;
        let value = input_value(action, raw).map_err(|e| format!("Action: {e}"))?;
        let state = FInputActionInstance {
            event,
            value,
            elapsed: 0.,
            triggered: 0.,
        };
        let count = component
            .dispatch(&mut character, action, state)
            .map_err(|e| format!("Input {action}: {e}"))?;
        if count == 0 {
            return Err(format!(
                "No {trigger} binding for {action}, available {:?}",
                binding.bindings
            ));
        }
        eprintln!(
            "{action} {event:?} callbacks={count} movement={:?} rotation={:?} pressed_jump={}",
            character.pawn.control_input_vector,
            character.pawn.rotation_input,
            character.pressed_jump
        );
    }
    Ok(())
}

/// Inspect native UE descriptors, package tables or an entire content directory.
pub fn inspect(args: &[String]) -> crate::Outcome<()> {
    let path = Path::new(&args[0]);
    if args.get(1).is_some_and(|s| s == "--rigvm") {
        let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let package = core_uobject::package::FPackage::read(&bytes)
            .map_err(|e| format!("Rig package: {e}"))?;
        let vm = rig_vm::URigVM::load(&bytes, &package)
            .map_err(|e| format!("Link {}: {e}", path.display()))?;
        eprintln!("{}", vm.disassemble());
        return Ok(());
    }
    if args.get(1).is_some_and(|s| s == "--bytecode") {
        return blueprint(path, args.get(2).map(String::as_str))
            .map_err(|e| format!("Bytecode {}: {e}", path.display()));
    }
    if let Some(mode @ ("--input" | "--keys" | "--play-input")) = args.get(1).map(String::as_str) {
        return input(path, &args[2..], mode)
            .map_err(|e| format!("Input package {}: {e}", path.display()));
    }
    if args.get(1).is_some_and(|s| s == "--invoke") {
        return invoke(
            path,
            args.get(2).ok_or("Missing function name")?,
            &args[3..],
        )
        .map_err(|e| format!("Script {}: {e}", path.display()));
    }
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("locres"))
        && (args.len() == 1 || args[1] == "--text")
    {
        let data = std::fs::read(path).map_err(|e| format!("Localization read failed: {e}"))?;
        let resource = ue_core::internationalization::FTextLocalizationResource::read(&data)
            .map_err(|e| format!("Localization parse failed: {e}"))?;
        eprintln!(
            "{} namespaces, {} entries",
            resource.namespaces.len(),
            resource.entries
        );
        if let Some(text) = args.get(2) {
            let mut matches = Vec::new();
            for (ns, keys) in &resource.namespaces {
                for (key, entry) in keys {
                    if text
                        .split('|')
                        .any(|value| value.eq_ignore_ascii_case(&entry.translation))
                    {
                        matches.push(format!(
                            "{} | {ns} | {key} | {:08x}",
                            entry.translation, entry.source_hash
                        ));
                    }
                }
            }
            matches.sort();
            for line in matches {
                eprintln!("{line}");
            }
        }
        return Ok(());
    }
    if args.get(1).is_some_and(|s| s == "--text") {
        return Err("Expected a .locres resource".into());
    }
    if args.get(1).is_some_and(|s| s == "--blueprint") {
        return blueprint(path, None).map_err(|e| format!("Inspect {}: {e}", path.display()));
    }
    if args.get(1).is_some_and(|s| s == "--material") {
        return material(path).map_err(|e| format!("Inspect material {}: {e}", path.display()));
    }
    if args.get(1).is_some_and(|s| s == "--payloads") {
        let bytes = std::fs::read(path).map_err(|e| format!("Package read failed: {e}"))?;
        let package = core_uobject::package::FPackage::read(&bytes)
            .map_err(|e| format!("Package header failed: {e}"))?;
        let mut mesh_asset = false;
        for export in package.exports.iter().filter(|e| e.asset) {
            if package
                .object(export.class)
                .map_err(|e| format!("Asset class failed: {e}"))?
                == "StaticMesh"
            {
                mesh_asset = true;
            }
        }
        let buffers = core_uobject::editor_bulk::FEditorBulkData::local_payloads(&bytes, &package)
            .map_err(|e| format!("Payload lookup failed: {e}"))?;
        eprintln!("{} local payloads", buffers.len());
        for (i, buffer) in buffers.iter().enumerate() {
            let raw = buffer
                .decompress(256 << 20)
                .map_err(|e| format!("Payload {i} failed: {e}"))?;
            if mesh_asset && buffers.len() == 1 {
                let mesh =
                    ue_engine::mesh::FMeshDescription::read(&raw, package.summary.fortnite_main)
                        .map_err(|e| format!("Mesh payload {i} failed: {e}"))?;
                eprintln!(
                    "Mesh: {} vertices, {} triangles, {} UV faces, slots {:?}",
                    mesh.positions.len(),
                    mesh.triangles.len(),
                    mesh.uv0.len(),
                    mesh.materials
                );
            }
            eprintln!(
                "Payload {i}: {} verified bytes, compression {}",
                raw.len(),
                buffer.method
            );
        }
        return Ok(());
    }
    if args.get(1).is_some_and(|s| s == "--properties") {
        return properties(path).map_err(|e| format!("{} failed: {e}", path.display()));
    }
    if args.get(1).is_some_and(|s| s == "--world") {
        return world(path, &args[2]).map_err(|e| format!("Map inspection failed: {e}"));
    }
    let is_ini = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("ini"));
    if is_ini {
        let mut config = ue_core::config::FConfigFile::read(path)
            .map_err(|e| format!("INI inspection failed: {e}"))?;
        if let Some(output) = args.get(2) {
            let destination = Path::new(output);
            if destination.extension() != path.extension() {
                return Err("Expected a matching INI extension".into());
            }
            if let Some(text) = args.get(4) {
                if args[3] != "--startup-map" {
                    return Err("Expected --startup-map".into());
                }
                config
                    .replace_scalar(
                        "/Script/EngineSettings.GameMapsSettings",
                        "EditorStartupMap",
                        text,
                    )
                    .map_err(|e| format!("Failed to edit startup map: {e}"))?;
            }
            config
                .save_as(destination)
                .map_err(|e| format!("INI save failed: {e}"))?;
        }
        eprintln!("EditorStartupMap = {:?}", config.startup_map());
        return Ok(());
    }
    if args.get(3).is_some_and(|s| s == "--startup-map") {
        return Err("Expected an INI file".into());
    }
    if args.get(3).is_some_and(|s| s == "--access") {
        let destination = Path::new(&args[2]);
        core_uobject::save::FSavePackage::save_as(path, destination, args[4] == "private")
            .map_err(|e| format!("Failed to save {}: {e}", destination.display()))?;
        eprintln!("Verified native package {}", destination.display());
        return Ok(());
    }
    if matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("uproject" | "uplugin")
    ) {
        let mut descriptor = FProjectDescriptor::read(path)
            .map_err(|e| format!("Descriptor inspection failed: {e}"))?;
        eprintln!(
            "{} file version {:?}",
            path.display(),
            descriptor.field("FileVersion")
        );
        if let Some(output) = args.get(2) {
            let destination = Path::new(output);
            if destination.extension() != path.extension() {
                return Err("Expected a matching native extension".into());
            }
            if let Some(text) = args.get(4) {
                descriptor.set_description(text.clone());
            }
            descriptor
                .save_as(destination)
                .map_err(|e| format!("Save failed: {e}"))?;
            eprintln!("Verified {}", destination.display());
        }
        return Ok(());
    }
    if args.len() != 1 {
        return Err("Package save-as requires --access private or public".into());
    }
    if path.is_dir() {
        let registry =
            FAssetRegistry::scan(path).map_err(|e| format!("Content scan failed: {e}"))?;
        let n = registry.errors.len();
        let mut images = 0;
        let mut jpeg = 0;
        for asset in &registry.assets {
            if let Some(t) = &asset.thumbnail {
                image_wrapper::FImage::decode(t)
                    .map_err(|e| format!("{} thumbnail failed: {e}", asset.path.display()))?;
                images += 1;
                jpeg += usize::from(t.encoding == ue_core::thumbnail::EThumbnailPayload::Jpeg);
            }
        }
        for map in registry
            .assets
            .iter()
            .filter(|a| a.class == "World" && a.package_name.starts_with("/Game/"))
        {
            let partition =
                ue_engine::partition::UWorldPartition::load(&registry.assets, &map.package_name)
                    .map_err(|e| format!("World Partition {} failed: {e}", map.name))?;
            let bounded = partition
                .actors
                .iter()
                .filter(|a| a.editor.is_some())
                .count();
            eprintln!(
                "{}: {} actors, {bounded} editor bounds",
                map.name,
                partition.actors.len()
            );
        }
        let objects: usize = registry.assets.iter().map(|a| a.records.len()).sum();
        let tags: usize = registry
            .assets
            .iter()
            .flat_map(|a| &a.records)
            .map(|r| r.tags.len())
            .sum();
        eprintln!("{objects} registry objects with {tags} tags");
        eprintln!(
            "{} packages loaded, {n} rejected, {images} thumbnails ({jpeg} JPEG)",
            registry.assets.len()
        );
        for e in &registry.errors {
            eprintln!("{e}");
        }
        if n > 0 {
            return Err(format!("{n} packages failed validation"));
        }
    } else {
        let data = FAssetData::read(path).map_err(|e| format!("Package query failed: {e}"))?;
        eprintln!("{data:#?}");
    }
    Ok(())
}

/// Print original actor pivots and derived editor bounds for one map.
fn world(path: &Path, name: &str) -> crate::Outcome<()> {
    let registry = FAssetRegistry::scan(path).map_err(|e| format!("World scan failed: {e}"))?;
    if let Some(first) = registry.errors.first() {
        return Err(format!("Invalid package: {first}"));
    }
    if !registry
        .assets
        .iter()
        .any(|a| a.class == "World" && a.package_name == name)
    {
        return Err(format!("Unknown map {name}"));
    }
    let world = ue_engine::partition::UWorldPartition::load(&registry.assets, name)
        .map_err(|e| format!("Partition load failed: {e}"))?;
    let mounts = game_project_generation::UTemplateProjectDefs::read(path)
        .map_err(|e| format!("Mount lookup failed: {e}"))?;
    use ue_engine::mesh::{EMeshView, FStaticMeshScene};
    let config = path
        .parent()
        .map(|p| ue_core::config::FConfigFile::optional(&p.join("Config/DefaultEngine.ini")))
        .transpose()
        .map_err(|e| format!("World engine config: {e}"))?
        .flatten();
    let default_surface = ue_engine::materials::FMaterialDefaultPaths::load(config.as_ref())
        .map_err(|e| format!("World default material: {e}"))?;
    for mode in [EMeshView::Collision, EMeshView::Source] {
        let scene = FStaticMeshScene::load(
            mode,
            &world,
            &registry.assets,
            default_surface.as_deref(),
            |name| mounts.resolve(name),
        )
        .map_err(|e| format!("{mode:?} view failed: {e}"))?;
        let resolved = scene
            .components
            .iter()
            .flatten()
            .filter(|c| c.resource().is_some())
            .count();
        eprintln!(
            "{mode:?}: {} components, {} triangles, {resolved} resolved materials, unresolved {:?}",
            scene.components.iter().flatten().count(),
            scene.triangles(),
            scene.unresolved
        );
        let varying = scene
            .components
            .iter()
            .flatten()
            .filter_map(|c| c.resource()?.program.as_ref());
        eprintln!(
            "{} varying surfaces, up to {} instructions",
            varying.clone().count(),
            varying.map(|p| p.instructions.len()).max().unwrap_or(0)
        );
        let mut unsupported = std::collections::BTreeSet::new();
        for mesh in scene.components.iter().flatten() {
            if let (Some(name), Some(Err(reason))) = (&mesh.material, &mesh.surface) {
                unsupported.insert((name, reason));
            }
        }
        for (material, reason) in unsupported {
            eprintln!("Material {material}: {reason}");
        }
    }
    for (a, &t) in world.actors.iter().zip(&world.transforms) {
        let bounds = a.editor.as_ref().map(|b| b.world_box(t));
        eprintln!(
            "{} {} pivot={:.2?} bounds={bounds:.2?}",
            a.class, a.label, t.translation
        );
    }
    for folder in world.folders.values() {
        let members = world
            .actors
            .iter()
            .filter(|a| a.folder == folder.guid)
            .count();
        eprintln!(
            "Folder {}: {members} direct actors, expanded={}, deleted={}",
            folder.label, folder.expanded, folder.deleted
        );
    }
    eprintln!("{} external actors in {name}", world.actors.len());
    Ok(())
}

/// Inspect native tagged export payloads without creating live UObjects.
fn properties(path: &Path) -> crate::Outcome<()> {
    use core_uobject::{package::FPackage, property::FPropertyTag};
    let bytes = std::fs::read(path).map_err(|e| format!("Package read failed: {e}"))?;
    let package = FPackage::read(&bytes).map_err(|e| format!("Header failed: {e}"))?;
    for export in package.exports.iter().filter(|e| e.asset) {
        let class = package
            .object(export.class)
            .map_err(|e| format!("Asset class failed: {e}"))?;
        if class == "Texture2D" {
            match ue_engine::materials::texture::UTexture2D::source(&bytes) {
                Ok(source) => {
                    let image = image_wrapper::FImage::decode(&source)
                        .map_err(|e| format!("Texture preview failed: {e}"))?;
                    let mut channels = [(255u8, 0u8); 4];
                    for pixel in &image.pixels {
                        for ((lo, hi), &value) in channels.iter_mut().zip(pixel) {
                            *lo = (*lo).min(value);
                            *hi = (*hi).max(value);
                        }
                    }
                    eprintln!(
                        "Texture source {}x{} BGRA ranges {channels:?}",
                        image.width, image.height
                    );
                }
                Err(reason) => eprintln!("Texture source unavailable: {reason}"),
            }
        }
        if class == "StaticMesh" && package.summary.ue5 >= 1012 {
            let slots = ue_engine::static_material::FStaticMaterial::read(&bytes, &package)
                .map_err(|e| format!("Material slots failed: {e}"))?;
            eprintln!("Static materials {slots:?}");
        }
        if class == "Material" {
            let inputs =
                ue_engine::material_input::FMaterialInputs::evaluate(&bytes, &package, &[]);
            eprintln!("Surface {inputs:?}");
        }
        if class == "MaterialInstanceConstant" {
            let material = ue_engine::materials::UMaterialInstance::read(&bytes, &package)
                .map_err(|e| format!("Material inspection failed: {e}"))?;
            eprintln!("Parent {:?}", material.parent);
            for p in &material.parameters {
                eprintln!("  {:?} = {:?}", p.info, p.value);
            }
        }
    }
    let body = ue_engine::body::UBodySetup::read(&bytes, &package)
        .map_err(|e| format!("Collision failed: {e}"))?;
    eprintln!(
        "{} hulls, {} vertices, {} triangles",
        body.hulls.len(),
        body.hulls.iter().map(|h| h.vertices.len()).sum::<usize>(),
        body.hulls.iter().map(|h| h.indices.len()).sum::<usize>()
    );
    for export in &package.exports {
        let class = package
            .object(export.class)
            .map_err(|e| format!("Class of {} failed: {e}", export.name))?;
        eprintln!("{} {} script {:?}", class, export.name, export.script);
        if package.summary.ue5 < 1010 && !FPropertyTag::legacy_export(class) {
            eprintln!("  No recorded script range");
            continue;
        }
        let props = FPropertyTag::read(&bytes, &package, export)
            .map_err(|e| format!("{} tags failed: {e}", export.name))?;
        print_fields(&package, &props, 1)
            .map_err(|e| format!("{} fields failed: {e}", export.name))?;
    }
    Ok(())
}

/// Describe a serialized graph edge using its package-local expression name.
fn describe_pin(
    package: &core_uobject::package::FPackage,
    field: &core_uobject::property::FPropertyTag<'_>,
) -> Result<String, String> {
    let pin = ue_engine::material_input::FExpressionInput::read_property(package, field)
        .map_err(|e| format!("Decode expression pin: {e}"))?;
    if let Some(value) = pin.constant {
        return Ok(format!("Constant {value:?}"));
    }
    if pin.expression == 0 {
        return Ok("Disconnected".into());
    }
    let node = package
        .object(pin.expression)
        .map_err(|e| format!("Expression lookup failed: {e}"))?;
    Ok(format!("{node}:{} mask={:?}", pin.output, pin.mask))
}

/// Format a tagged field's decoded scalar, vector, color or reference payload.
fn format_tag_value(
    package: &core_uobject::package::FPackage,
    field: &core_uobject::property::FPropertyTag<'_>,
) -> Result<String, String> {
    let mut data = ue_core::archive::FArchive::new(field.data);
    Ok(match field.types[0].as_str() {
        "StructProperty"
            if field.types.get(1).is_some_and(|v| v == "Guid") && field.data.len() == 16 =>
        {
            format!(
                "{:x?}",
                data.guid().map_err(|e| format!("GUID failed: {e}"))?
            )
        }
        "NameProperty" | "ByteProperty" | "EnumProperty" if field.data.len() == 8 => package
            .names
            .resolve(&mut data)
            .map_err(|e| format!("Property name failed: {e}"))?,
        "StructProperty"
            if field
                .types
                .get(1)
                .is_some_and(|t| t == "ExpressionInput" || t.ends_with("MaterialInput")) =>
        {
            describe_pin(package, field).map_err(|e| format!("{} link failed: {e}", field.name))?
        }
        "FloatProperty" if field.data.len() == 4 => format!(
            "{}",
            f32::from_le_bytes(
                field
                    .data
                    .try_into()
                    .map_err(|e| format!("Float bytes failed: {e}"))?
            )
        ),
        "IntProperty" if field.data.len() == 4 => format!(
            "{}",
            i32::from_le_bytes(
                field
                    .data
                    .try_into()
                    .map_err(|e| format!("Int bytes failed: {e}"))?
            )
        ),
        "BoolProperty" => format!("{}", field.flags & 16 != 0),
        "ObjectProperty" if field.data.len() == 4 => {
            let i = data
                .i32("object reference")
                .map_err(|e| format!("Reference failed: {e}"))?;
            let obj = package
                .object(i)
                .map_err(|e| format!("Object lookup failed: {e}"))?;
            match package.imported_package(i).ok().flatten() {
                Some(pkg) => format!("{pkg}.{obj}"),
                None => obj.into(),
            }
        }
        "StructProperty"
            if field.data.len() == 16
                && matches!(
                    field.types.get(1).map(String::as_str),
                    Some("LinearColor" | "Vector4")
                ) =>
        {
            let vals: [f32; 4] = std::array::from_fn(|k| {
                f32::from_le_bytes(field.data[4 * k..4 * k + 4].try_into().unwrap_or([0; 4]))
            });
            format!("{vals:.4?}")
        }
        "StructProperty"
            if field.data.len() == 32 && field.types.get(1).is_some_and(|v| v == "Vector4") =>
        {
            let vals: [f64; 4] = std::array::from_fn(|k| {
                f64::from_le_bytes(field.data[8 * k..8 * k + 8].try_into().unwrap_or([0; 8]))
            });
            format!("{vals:.4?}")
        }
        "StructProperty"
            if field.data.len() == 24
                && matches!(
                    field.types.get(1).map(String::as_str),
                    Some("Vector" | "Rotator")
                ) =>
        {
            format!(
                "{:.4?}",
                data.doubles::<3>()
                    .map_err(|e| format!("Coordinate failed: {e}"))?
            )
        }
        "StrProperty" if !field.data.is_empty() => {
            data.string().map_err(|e| format!("String failed: {e}"))?
        }
        _ => String::new(),
    })
}

/// Print expression pins inside function node arrays.
fn print_function_rows(
    package: &core_uobject::package::FPackage,
    field: &core_uobject::property::FPropertyTag<'_>,
) -> Result<(), String> {
    let rows = field
        .structures(
            &package.names,
            package.summary.property_version(),
            &field.types[2],
        )
        .map_err(|e| format!("{} inspection failed: {e}", field.name))?;
    for (i, row) in rows.iter().enumerate() {
        for pin in row {
            let value = match pin.types.get(1).map(String::as_str) {
                Some("ExpressionInput") => {
                    describe_pin(package, pin).map_err(|e| format!("Function pin failed: {e}"))?
                }
                Some("Guid") => format!(
                    "{:x?}",
                    ue_core::archive::FArchive::new(pin.data)
                        .guid()
                        .map_err(|e| format!("Pin ID failed: {e}"))?
                ),
                _ => format!("{} bytes", pin.data.len()),
            };
            eprintln!("    {}[{i}].{} = {value}", field.name, pin.name);
        }
    }
    Ok(())
}

/// Print property tags recursively for structured volumes and expression lists.
fn print_fields(
    package: &core_uobject::package::FPackage,
    props: &[core_uobject::property::FPropertyTag<'_>],
    depth: usize,
) -> Result<(), String> {
    let pad = "  ".repeat(depth);
    for field in props {
        if matches!(
            field.types.get(2).map(String::as_str),
            Some("FunctionExpressionInput" | "FunctionExpressionOutput")
        ) {
            print_function_rows(package, field)?;
        }
        let value = format_tag_value(package, field)?;
        eprintln!(
            "{pad}{}[{}] {} flags={:#x} bytes={} {}",
            field.name,
            field.index,
            field.types.join("/"),
            field.flags,
            field.data.len(),
            value
        );
        if depth < 4
            && field.types.first().is_some_and(|t| t == "StructProperty")
            && matches!(
                field.types.get(1).map(String::as_str),
                Some("PostProcessSettings" | "WeightedBlendables")
            )
            && !field.data.is_empty()
            && let Ok(nested) = core_uobject::property::FPropertyTag::fields(
                &mut ue_core::archive::FArchive::new(field.data),
                &package.names,
                package.summary.property_version(),
            )
        {
            print_fields(package, &nested, depth + 1)?;
        }
        if depth < 4
            && field.types.first().is_some_and(|t| t == "ArrayProperty")
            && field.types.get(1).is_some_and(|t| t == "StructProperty")
            && field.types.get(2).is_some_and(|t| t == "WeightedBlendable")
            && let Ok(rows) = field.structures(
                &package.names,
                package.summary.property_version(),
                "WeightedBlendable",
            )
        {
            for (i, row) in rows.iter().enumerate() {
                eprintln!("{pad}  [{i}]");
                print_fields(package, row, depth + 2)?;
            }
        }
    }
    Ok(())
}
