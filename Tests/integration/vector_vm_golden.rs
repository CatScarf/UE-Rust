use niagara::vector_vm;
use std::collections::BTreeSet;
use std::path::Path;

const GOLDEN_DIRECTORIES: [&str; 8] = [
    "Chunking",
    "Fused",
    "IDs",
    "Input",
    "Ops",
    "Optimizer",
    "Output",
    "Step13",
];

/// Build the set of opcode names implemented by the VectorVM table.
fn known_opcode_names() -> BTreeSet<&'static str> {
    let mut names = BTreeSet::new();
    for value in 0..=u8::MAX {
        if let Some(op) = vector_vm::op_from_u8(value) {
            names.insert(vector_vm::get_op_name(op));
        }
    }
    names
}

/// Extract the opcode name from one golden bytecode disassembly line.
fn instruction_name(line: &str) -> Option<&str> {
    let (_, code) = line.split_once('|')?;
    let code = code.trim();
    let call = code
        .rsplit_once('=')
        .map(|(_, call)| call.trim())
        .unwrap_or(code);
    let name = call.split_once('(')?.0.trim();
    (!name.is_empty()).then_some(name)
}

/// Verify deterministic VectorVM test value generation.
fn test_value_generation() -> Result<(), String> {
    use niagara::vector_vm::vvm_test_values::{EValueKind, is_int_kind, make_column, make_value};
    assert_eq!(f32::from_bits(make_value(EValueKind::Float, 0, 0)), 0.0);
    assert_eq!(f32::from_bits(make_value(EValueKind::Float, 0, 1)), 1.0);
    assert_eq!(make_column(EValueKind::Int, 0, 3), vec![0u32, 1, u32::MAX]);
    assert!(is_int_kind(EValueKind::Int));
    assert!(is_int_kind(EValueKind::Shift));
    assert!(is_int_kind(EValueKind::Bool));
    assert!(!is_int_kind(EValueKind::Angle));
    Ok(())
}

/// Verify assembler bytecode layout and failure replacement.
fn assembler_round_trip() -> Result<(), String> {
    use niagara::vector_vm::EVectorVMOp;
    use niagara::vector_vm::vvm_assembler::{FAssembler, constant, reg};
    let mut assembler = FAssembler::new();
    assembler
        .op(EVectorVMOp::add, &[reg(1), constant(2)], 3)
        .done();
    let bytes = assembler.get_bytecode();
    assert!(assembler.failures().is_empty());
    assert_eq!(bytes[0], EVectorVMOp::add as u8);
    assert_eq!(bytes[1], 0b10);
    assert_eq!(&bytes[2..4], &[1, 0]);
    assert_eq!(&bytes[4..6], &[8, 0]);
    assert_eq!(&bytes[6..8], &[3, 0]);
    assert_eq!(bytes[8], EVectorVMOp::done as u8);
    let mut invalid = FAssembler::new();
    invalid.op(EVectorVMOp::add, &[reg(1)], 3).done();
    assert!(!invalid.failures().is_empty());
    assert_eq!(invalid.get_bytecode(), &[EVectorVMOp::done as u8]);
    Ok(())
}

/// Verify all bytecode instructions listed in one golden file.
fn check_golden_file(path: &Path, known: &BTreeSet<&str>) -> Result<usize, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Read VectorVM golden {}: {e}", path.display()))?;
    let mut snapshots = 0usize;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        if let Some(name) = instruction_name(line)
            && !known.contains(name)
        {
            return Err(format!(
                "Golden {} uses unknown VectorVM opcode {name}",
                path.display()
            ));
        }
        if trimmed.starts_with("Optimized bytecode") {
            snapshots += 1;
        }
    }
    Ok(snapshots)
}

/// Cross-check all UE6 VectorVM golden directories when their engine root is provided.
pub fn run() -> Result<(), String> {
    assembler_round_trip().map_err(|e| format!("VectorVM assembler: {e}"))?;
    test_value_generation().map_err(|e| format!("VectorVM test values: {e}"))?;
    let Some(engine_dir) = std::env::var_os("UE_ENGINE_DIR") else {
        return Ok(());
    };
    let engine = Path::new(&engine_dir);
    let source = engine.join("Source");
    let golden_root = if source.is_dir() {
        source
    } else {
        engine.join("Engine").join("Source")
    };
    let golden_root = golden_root
        .join("Runtime")
        .join("VectorVM")
        .join("Private")
        .join("Tests")
        .join("Golden");
    if !golden_root.is_dir() {
        return Err(format!(
            "UE_ENGINE_DIR does not contain VectorVM Golden data at {}",
            golden_root.display()
        ));
    }
    let known = known_opcode_names();
    let mut total_snapshots = 0usize;
    let mut total_files = 0usize;
    for directory_name in GOLDEN_DIRECTORIES {
        let directory = golden_root.join(directory_name);
        if !directory.is_dir() {
            return Err(format!(
                "Missing VectorVM golden directory {directory_name}: {}",
                directory.display()
            ));
        }
        let mut files_in_directory = 0usize;
        for entry in std::fs::read_dir(&directory)
            .map_err(|e| format!("Read golden directory {}: {e}", directory.display()))?
        {
            let entry = entry.map_err(|e| format!("Golden entry: {e}"))?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
                continue;
            }
            total_snapshots += check_golden_file(&path, &known)?;
            files_in_directory += 1;
            total_files += 1;
        }
        if files_in_directory == 0 {
            return Err(format!(
                "VectorVM golden directory {directory_name} contains no snapshots"
            ));
        }
    }
    if total_snapshots == 0 || total_files == 0 {
        return Err("No VectorVM golden snapshots were checked".into());
    }
    Ok(())
}
