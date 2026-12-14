use serde_json::Value;
use ue_core::config::FConfigFile;

const SECTION: &str = "EditorLayouts";

pub struct FLayoutSaveRestore {
    name: String,
    tree: Value,
    primary: usize,
}

impl FLayoutSaveRestore {
    /// Decode the primary area of a named native editor layout.
    pub fn load_from_config(config: &FConfigFile, name: &str) -> Result<Self, String> {
        let text = config
            .values(SECTION, name)
            .last()
            .copied()
            .ok_or_else(|| format!("No layout {name}"))?;
        let tree: Value = serde_json::from_str(&text.replace('(', "{").replace(')', "}"))
            .map_err(|e| format!("Decode {name}: {e}"))?;
        if tree["Name"] != name || tree["Type"] != "Layout" {
            return Err(format!("Invalid layout identifier {name}"));
        }
        let primary = tree["PrimaryAreaIndex"]
            .as_u64()
            .ok_or("Missing primary area index")? as usize;
        if tree["Areas"][primary]["Type"] != "Area" {
            return Err(format!("Invalid primary area {primary}"));
        }
        Ok(Self {
            name: name.to_owned(),
            tree,
            primary,
        })
    }

    /// Serialize all areas and leave unrelated editor settings untouched.
    pub fn save_to_config(&self, config: &mut FConfigFile) -> Result<(), String> {
        let text =
            serde_json::to_string(&self.tree).map_err(|e| format!("Encode {}: {e}", self.name))?;
        let encoded = text.replace('{', "(").replace('}', ")");
        config
            .set_string(SECTION, &self.name, &encoded)
            .map_err(|e| format!("Update {}: {e}", self.name))
    }

    /// Read a node by its child indices relative to the primary area.
    fn node(&self, path: &[usize]) -> Result<&Value, String> {
        let mut node = &self.tree["Areas"][self.primary];
        for &index in path {
            node = node["Nodes"]
                .get(index)
                .ok_or_else(|| format!("Missing layout node {path:?}"))?;
        }
        Ok(node)
    }

    /// Access only existing nodes, avoiding accidental creation of new splitters.
    fn node_mut(&mut self, path: &[usize]) -> Result<&mut Value, String> {
        let mut node = &mut self.tree["Areas"][self.primary];
        for &index in path {
            node = node
                .get_mut("Nodes")
                .and_then(|v| v.get_mut(index))
                .ok_or_else(|| format!("Missing mutable layout node {path:?}"))?;
        }
        Ok(node)
    }

    /// Reject unexpected splitter orientations before interpreting child indices.
    pub fn check_split(&self, path: &[usize], orientation: &str) -> Result<(), String> {
        let node = self
            .node(path)
            .map_err(|e| format!("Check splitter: {e}"))?;
        let kind = if path.is_empty() { "Area" } else { "Splitter" };
        if node["Type"] != kind || node["Orientation"] != orientation {
            return Err(format!("Expected {kind} {orientation} at {path:?}"));
        }
        Ok(())
    }

    /// Normalize the coefficients of two visible children while leaving hidden siblings intact.
    pub fn ratio(&self, parent: &[usize], pair: [usize; 2]) -> Result<f32, String> {
        let children = &self
            .node(parent)
            .map_err(|e| format!("Read splitter: {e}"))?["Nodes"];
        let weight = |i: usize| {
            children[i]["SizeCoefficient"]
                .as_f64()
                .filter(|x| *x > 0.)
                .ok_or_else(|| format!("Invalid weight {parent:?}/{i}"))
        };
        let a = weight(pair[0]).map_err(|e| format!("First child: {e}"))?;
        let b = weight(pair[1]).map_err(|e| format!("Second child: {e}"))?;
        let value = (a / (a + b)) as f32;
        if value > 0. && value < 1. {
            Ok(value)
        } else {
            Err("Invalid split ratio".into())
        }
    }

    /// Preserve the total coefficient assigned to a pair when a handle moves.
    pub fn set_ratio(
        &mut self,
        parent: &[usize],
        pair: [usize; 2],
        ratio: f32,
    ) -> Result<(), String> {
        if !(ratio > 0. && ratio < 1.) || pair[0] == pair[1] {
            return Err("Invalid splitter update".into());
        }
        let current = self
            .ratio(parent, pair)
            .map_err(|e| format!("Read previous ratio: {e}"))?;
        if current == ratio {
            return Ok(());
        }
        let nodes = &mut self
            .node_mut(parent)
            .map_err(|e| format!("Modify splitter: {e}"))?["Nodes"];
        let total = pair
            .iter()
            .filter_map(|&i| nodes[i]["SizeCoefficient"].as_f64())
            .sum::<f64>();
        let first = total * f64::from(ratio);
        nodes[pair[0]]["SizeCoefficient"] = Value::from(first);
        nodes[pair[1]]["SizeCoefficient"] = Value::from(total - first);
        Ok(())
    }

    /// Read the native tab strip visibility from a persisted docking stack.
    pub fn hide_tab_well(&self, path: &[usize]) -> Result<bool, String> {
        self.node(path)
            .map_err(|e| format!("Read tab strip: {e}"))?["HideTabWell"]
            .as_bool()
            .ok_or_else(|| format!("Missing HideTabWell at {path:?}"))
    }

    /// Update just the native visibility flag, retaining tab and extension metadata.
    pub fn set_hide_tab_well(&mut self, path: &[usize], hidden: bool) -> Result<(), String> {
        let stack = self
            .node_mut(path)
            .map_err(|e| format!("Find tab strip: {e}"))?;
        if stack["Type"] != "Stack" {
            return Err(format!("Expected stack at {path:?}"));
        }
        stack["HideTabWell"] = Value::from(hidden);
        Ok(())
    }

    /// Read the supported tab order and visibility from one docking stack.
    pub fn tabs(&self, path: &[usize], ids: &[&str]) -> Result<Vec<(usize, bool, bool)>, String> {
        let stack = self.node(path).map_err(|e| format!("Read tabs: {e}"))?;
        if stack["Type"] != "Stack" {
            return Err(format!("Expected tab stack at {path:?}"));
        }
        let items = stack["Tabs"]
            .as_array()
            .ok_or_else(|| format!("Missing tab list {path:?}"))?;
        let mut tabs = Vec::new();
        for tab in items {
            if let Some(index) = ids.iter().position(|id| tab["TabId"] == *id) {
                let open = match tab["TabState"].as_str() {
                    Some("OpenedTab") => true,
                    Some("ClosedTab") => false,
                    _ => return Err(format!("Unsupported tab state for {}", ids[index])),
                };
                tabs.push((index, open, open && stack["ForegroundTab"] == ids[index]));
            }
        }
        Ok(tabs)
    }

    /// Relocate known entries while preserving native tab metadata and other plugins.
    pub fn update_tabs(
        &mut self,
        paths: &[&[usize]],
        ids: &[&str],
        order: &[Vec<(usize, bool, bool)>],
    ) -> Result<(), String> {
        if paths.len() != order.len() {
            return Err("Stack count mismatch".into());
        }
        let mut records = vec![None; ids.len()];
        for path in paths {
            let stack = self.node(path).map_err(|e| format!("Collect tabs: {e}"))?;
            for tab in stack["Tabs"].as_array().ok_or("Missing stack tabs")? {
                if let Some(i) = ids.iter().position(|id| tab["TabId"] == *id)
                    && records[i].replace(tab.clone()).is_some()
                {
                    return Err(format!("Duplicate tab {}", ids[i]));
                }
            }
        }
        for (index, id) in ids.iter().enumerate() {
            if records[index].is_none()
                && order
                    .iter()
                    .flatten()
                    .any(|(slot, open, _)| *slot == index && *open)
            {
                records[index] = Some(serde_json::json!({"TabId":id,"TabState":"ClosedTab"}));
            }
        }
        let mut replacements = Vec::new();
        for (path, rows) in paths.iter().zip(order) {
            let mut stack = self
                .node(path)
                .map_err(|e| format!("Copy stack: {e}"))?
                .clone();
            if ids.iter().any(|id| stack["ForegroundTab"] == *id) {
                stack["ForegroundTab"] = Value::from("None");
            }
            let mut known = Vec::new();
            for &(index, open, active) in rows {
                let mut tab = records
                    .get_mut(index)
                    .and_then(Option::take)
                    .ok_or_else(|| format!("Missing or repeated tab {index}"))?;
                tab["TabState"] = Value::from(if open { "OpenedTab" } else { "ClosedTab" });
                if active && open {
                    stack["ForegroundTab"] = Value::from(ids[index]);
                }
                known.push(tab);
            }
            let tabs = stack["Tabs"].as_array_mut().ok_or("Invalid stack tabs")?;
            let tracked = |tab: &Value| ids.iter().any(|id| tab["TabId"] == *id);
            let start = tabs.iter().position(tracked).unwrap_or(tabs.len());
            tabs.retain(|t| !tracked(t));
            tabs.splice(start..start, known);
            replacements.push(stack);
        }
        if records.iter().any(Option::is_some) {
            return Err("Incomplete tab layout".into());
        }
        for (path, stack) in paths.iter().zip(replacements) {
            *self
                .node_mut(path)
                .map_err(|e| format!("Apply stack: {e}"))? = stack;
        }
        Ok(())
    }
}
