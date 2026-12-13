pub struct FCulture {
    pub name: String,
}

impl FCulture {
    /// Select the script-specific culture used by native localization resources.
    pub fn from_name(name: &str) -> Self {
        let normalized = name.replace('_', "-");
        let mut fields = normalized.split('-');
        let language = fields.next().unwrap_or_default().to_ascii_lowercase();
        let name = if language == "zh" {
            let region = fields.next().unwrap_or_default().to_ascii_lowercase();
            match region.as_str() {
                "hant" | "tw" | "hk" | "mo" => "zh-Hant".to_owned(),
                _ => "zh-Hans".to_owned(),
            }
        } else if !language.is_empty()
            && normalized
                .split('-')
                .all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            normalized
        } else {
            "en".into()
        };
        Self { name }
    }

    /// Query the Windows system culture before consulting the engine mounts.
    #[cfg(windows)]
    pub fn system() -> Result<Self, String> {
        let mut locale = [0u16; 85];
        #[allow(unsafe_code)]
        // SAFETY: The API receives a writable UTF-16 slice and its exact capacity.
        let count =
            unsafe { windows::Win32::Globalization::GetSystemDefaultLocaleName(&mut locale) };
        if count <= 1 {
            return Err(format!(
                "Windows locale query failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let name = String::from_utf16(&locale[..count as usize - 1])
            .map_err(|e| format!("System locale decoding failed: {e}"))?;
        Ok(Self::from_name(&name))
    }

    /// Normalize a locale identifier from the current process environment.
    #[cfg(not(windows))]
    pub fn system() -> Result<Self, String> {
        let locale = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LANG"))
            .map_err(|e| format!("OS locale missing: {e}"))?;
        Ok(Self::from_name(
            locale.split('.').next().unwrap_or_default(),
        ))
    }
}
