use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use std::{collections::BTreeMap, path::Path};

pub struct UWidgetBlueprintGeneratedClass {
    pub(super) root: super::panel::UCanvasPanel,
    pub(super) data: FGeneratedClassData,
    pub(super) variables: BTreeMap<String, i32>,
    pub(super) text: BTreeMap<i32, String>,
}

impl UWidgetBlueprintGeneratedClass {
    /// Load the generated WidgetTree separately from the designer's editable copy.
    pub fn load(content: &Path, source: &FPackage, index: i32) -> Result<Self, String> {
        let name = source
            .object(index)
            .map_err(|e| format!("Widget class: {e}"))?;
        let path = source
            .imported_package(index)
            .map_err(|e| format!("Widget package: {e}"))?
            .ok_or("Null widget class")?;
        let file = ue_core::paths::FPaths::game_asset(content, path)
            .map_err(|e| format!("Widget path {path}: {e}"))?;
        let bytes =
            std::fs::read(&file).map_err(|e| format!("Read widget {}: {e}", file.display()))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Widget {path}: {e}"))?;
        let row = package
            .exports
            .iter()
            .position(|item| {
                item.name == name
                    && package.object(item.class) == Ok("WidgetBlueprintGeneratedClass")
            })
            .ok_or_else(|| format!("No generated widget {name}"))?;
        let tags = FPropertyTag::read(&bytes, &package, &package.exports[row])
            .map_err(|e| format!("Widget class fields: {e}"))?;
        let tree = tags
            .iter()
            .find(|t| t.name == "WidgetTree")
            .ok_or("Missing widget tree")?
            .object_index()
            .map_err(|e| format!("Widget tree: {e}"))?;
        if tree <= 0 || package.object(tree).is_err() {
            return Err(format!("Invalid widget tree {tree}"));
        }
        let mut variables = BTreeMap::new();
        let mut text = BTreeMap::new();
        for (slot, widget) in package
            .exports
            .iter()
            .enumerate()
            .filter(|(_, item)| item.outer == tree)
        {
            let id = (slot + 1) as i32;
            variables.insert(widget.name.clone(), id);
            if package.object(widget.class) == Ok("TextBlock") {
                text.insert(id, String::new());
            }
        }
        let root = super::panel::UCanvasPanel::read(content, &package, &bytes, tree)
            .map_err(|e| format!("Widget layout {path}: {e}"))?;
        let data = FGeneratedClassData {
            package_name: path.into(),
            package,
            bytes,
            owner: (row + 1) as i32,
        };
        Ok(Self {
            root,
            data,
            variables,
            text,
        })
    }
}
