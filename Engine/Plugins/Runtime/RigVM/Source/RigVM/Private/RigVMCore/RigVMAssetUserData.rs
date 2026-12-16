use crate::FRigVMValue;
use crate::rig_vm_type_utils as type_utils;
use std::collections::BTreeMap;

/// Single namespaced user-data entry matching UE 6 UNameSpacedUserData::FUserData.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMUserData {
    pub path: String,
    pub cpp_type: String,
    pub value: FRigVMValue,
    pub is_array_element: bool,
}

impl FRigVMUserData {
    /// Construct a user-data entry bound to a dotted path and runtime value.
    pub fn new(path: impl Into<String>, cpp_type: impl Into<String>, value: FRigVMValue) -> Self {
        Self {
            path: path.into(),
            cpp_type: cpp_type.into(),
            value,
            is_array_element: false,
        }
    }

    /// Return true when the path is non-empty.
    pub fn is_valid(&self) -> bool {
        !self.path.is_empty()
    }

    /// Return the leaf segment name after the final '.' separator.
    pub fn get_name(&self) -> &str {
        self.path
            .rsplit_once('.')
            .map_or(self.path.as_str(), |(_, r)| r)
    }

    /// Return true when the C++ type is a TArray.
    pub fn is_array(&self) -> bool {
        type_utils::is_array_type(&self.cpp_type)
    }

    /// Return true when the C++ type is a TObjectPtr.
    pub fn is_uobject(&self) -> bool {
        type_utils::is_uobject_type(&self.cpp_type)
    }

    /// Join two dotted user-data path segments.
    pub fn join(left: &str, right: &str) -> String {
        format!("{left}.{right}")
    }

    /// Split a user-data path at its first '.' separator.
    pub fn split_at_start(path: &str) -> Option<(&str, &str)> {
        path.split_once('.')
    }

    /// Split a user-data path at its last '.' separator.
    pub fn split_at_end(path: &str) -> Option<(&str, &str)> {
        path.rsplit_once('.')
    }
}

/// Namespaced asset user data matching UE 6 UNameSpacedUserData.
#[derive(Debug, Default, Clone)]
pub struct UNameSpacedUserData {
    pub name_space: String,
    entries: BTreeMap<String, FRigVMUserData>,
}

impl UNameSpacedUserData {
    /// Construct an empty namespaced user-data container.
    pub fn new(name_space: impl Into<String>) -> Self {
        Self {
            name_space: name_space.into(),
            entries: BTreeMap::new(),
        }
    }

    /// Insert or update a user-data value at the given relative path.
    pub fn set_user_data(
        &mut self,
        path: impl Into<String>,
        cpp_type: impl Into<String>,
        value: FRigVMValue,
    ) {
        let key = path.into();
        self.entries
            .insert(key.clone(), FRigVMUserData::new(key, cpp_type, value));
    }

    /// Return true when an entry exists at path.
    pub fn contains_user_data(&self, path: &str) -> bool {
        self.entries.contains_key(path)
    }

    /// Retrieve a user-data entry by exact dotted path.
    pub fn get_user_data(&self, path: &str) -> Result<&FRigVMUserData, String> {
        self.entries
            .get(path)
            .ok_or_else(|| format!("UserData path '{path}' could not be found."))
    }

    /// Retrieve the immediate parent user-data entry for a dotted child path.
    pub fn get_parent_user_data(&self, path: &str) -> Option<&FRigVMUserData> {
        let (left, _) = FRigVMUserData::split_at_end(path)?;
        self.entries.get(left)
    }

    /// List direct child entries under an optional parent path.
    pub fn get_user_data_array(&self, parent_path: &str) -> Vec<&FRigVMUserData> {
        if parent_path.is_empty() {
            self.entries
                .values()
                .filter(|e| !e.path.contains('.'))
                .collect()
        } else {
            let prefix = format!("{parent_path}.");
            self.entries
                .values()
                .filter(|e| {
                    e.path
                        .strip_prefix(&prefix)
                        .is_some_and(|rest| !rest.contains('.'))
                })
                .collect()
        }
    }

    /// Clear all stored entries.
    pub fn invalidate_cache(&mut self) {
        self.entries.clear();
    }
}

/// Data-asset-backed namespaced user data matching UE 6 UDataAssetLink.
#[derive(Debug, Default, Clone)]
pub struct UDataAssetLink {
    pub base: UNameSpacedUserData,
    pub data_asset_path: String,
}

impl UDataAssetLink {
    /// Construct a data-asset link under a namespace and asset path.
    pub fn new(name_space: impl Into<String>, data_asset_path: impl Into<String>) -> Self {
        Self {
            base: UNameSpacedUserData::new(name_space),
            data_asset_path: data_asset_path.into(),
        }
    }

    /// Update the linked data asset path and clear cached entries when it changes.
    pub fn set_data_asset(&mut self, data_asset_path: impl Into<String>) {
        let new_path = data_asset_path.into();
        if self.data_asset_path != new_path {
            self.data_asset_path = new_path;
            self.base.invalidate_cache();
        }
    }

    /// Look up user data, returning UE 6's null-asset error when no data asset is bound.
    pub fn get_user_data(&self, path: &str) -> Result<&FRigVMUserData, String> {
        if self.data_asset_path.is_empty() {
            return Err(format!(
                "User data path '{path}' could not be found (DataAsset not provided)"
            ));
        }
        self.base.get_user_data(path)
    }
}
