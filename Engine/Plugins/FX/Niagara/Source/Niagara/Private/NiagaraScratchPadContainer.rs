/// Embedded scratch-pad script entry owned by `UNiagaraScratchPadContainer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScratchPadScriptEntry {
    pub script_id: u64,
    pub name: String,
    pub outer_container_id: u64,
    pub conditional_post_loaded: bool,
}

/// Container holding scratch-pad scripts matching UE `UNiagaraScratchPadContainer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraScratchPadContainer {
    pub container_id: u64,
    pub scripts: Vec<FNiagaraScratchPadScriptEntry>,
}

impl UNiagaraScratchPadContainer {
    /// Enforce script outer consistency on load matching `PostLoad`.
    pub fn post_load(&mut self) {
        self.check_consistency();
    }

    /// Ensure every contained script has `self.container_id` as its outer (`CheckConsistency`).
    pub fn check_consistency(&mut self) {
        for script in &mut self.scripts {
            if script.outer_container_id != self.container_id {
                script.conditional_post_loaded = true;
                script.outer_container_id = self.container_id;
            }
        }
    }

    /// Replace contained scripts and enforce outer consistency (`SetScripts`).
    pub fn set_scripts(&mut self, in_scripts: Vec<FNiagaraScratchPadScriptEntry>) {
        self.scripts = in_scripts;
        self.check_consistency();
    }

    /// Append scripts from a slice and enforce outer consistency (`AppendScripts`).
    pub fn append_scripts(&mut self, in_scripts: Vec<FNiagaraScratchPadScriptEntry>) {
        self.scripts.extend(in_scripts);
        self.check_consistency();
    }

    /// Transfer scripts from another container, making names unique and draining source (`AppendScripts`).
    pub fn append_from_container(&mut self, other: &mut Self) {
        for mut script in other.scripts.drain(..) {
            let base = script.name.clone();
            let mut candidate = base.clone();
            let mut suffix = 1u32;
            while self.scripts.iter().any(|s| s.name == candidate) {
                candidate = format!("{base}_{suffix}");
                suffix += 1;
            }
            script.name = candidate;
            script.outer_container_id = self.container_id;
            self.scripts.push(script);
        }
    }

    /// Return index of script with `script_id` or `None` (`FindIndexForScript`).
    pub fn find_index_for_script(&self, script_id: u64) -> Option<usize> {
        self.scripts.iter().position(|s| s.script_id == script_id)
    }

    /// Return script at `index` if valid (`FindScriptAtIndex`).
    pub fn find_script_at_index(&self, index: usize) -> Option<&FNiagaraScratchPadScriptEntry> {
        self.scripts.get(index)
    }
}
