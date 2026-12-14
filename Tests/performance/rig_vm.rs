use rig_vm::URigVM;
use std::path::Path;

/// Bind the native mannequin graph and inspect its dispatch table without constructing an editor graph.
pub fn run(project: &Path) -> Result<(), String> {
    let path = project
        .parent()
        .ok_or("Project directory")?
        .join("Content/Characters/Mannequins/Rigs/CR_Mannequin_FootIK.uasset");
    if !path
        .try_exists()
        .map_err(|e| format!("Foot rig lookup: {e}"))?
    {
        return Ok(());
    }
    let data = std::fs::read(&path).map_err(|e| format!("Read mannequin rig: {e}"))?;
    let start = std::time::Instant::now();
    let pkg = core_uobject::package::FPackage::read(&data)
        .map_err(|e| format!("Foot rig package: {e}"))?;
    let rig = URigVM::load(&data, &pkg).map_err(|e| format!("Native foot rig: {e}"))?;
    if !rig.code.entries.contains_key("Forwards Solve")
        || rig.work.paths.is_empty()
        || !rig
            .functions
            .iter()
            .any(|f| f.starts_with("FRigUnit_PBIK::"))
        || rig
            .literal
            .registers
            .iter()
            .all(|r| r.type_name != "PBIKEffector" || r.value.is_none())
    {
        return Err("Missing foot IK entry, paths or effectors".into());
    }
    let mut instance = rig_vm::FRigVMMemory::new(&rig, &pkg, Vec::new())
        .map_err(|e| format!("Default rig memory: {e}"))?;
    let path = rig
        .work
        .paths
        .iter()
        .position(|p| p.segment == "0.Transform.Translation.Z")
        .ok_or("Missing foot adjustment")?;
    let address = rig_vm::FRigVMOperand {
        memory: rig_vm::ERigVMMemoryType::Work,
        index: u16::try_from(rig.work.paths[path].register)
            .map_err(|e| format!("Adjustment register: {e}"))?,
        path: Some(u16::try_from(path).map_err(|e| format!("Adjustment path: {e}"))?),
    };
    let original = instance
        .get(address)
        .map_err(|e| format!("Original adjustment: {e}"))?
        .clone();
    instance
        .set(address, rig_vm::FRigVMValue::Float(1.25))
        .map_err(|e| format!("Write component: {e}"))?;
    let fresh = rig_vm::FRigVMMemory::new(&rig, &pkg, Vec::new())
        .map_err(|e| format!("Second rig: {e}"))?;
    if instance.get(address)? != &rig_vm::FRigVMValue::Double(1.25)
        || fresh.get(address)? != &original
    {
        return Err("Invalid instance-local adjustment".into());
    }
    eprintln!(
        "RigVM instructions={} registers={}/{} branches={} paths={} load={:?}",
        rig.code.instructions.len(),
        rig.literal.registers.len(),
        rig.work.registers.len(),
        rig.code.branches.len(),
        rig.work.paths.len(),
        start.elapsed()
    );
    Ok(())
}
