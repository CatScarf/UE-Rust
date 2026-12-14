#[path = "PackageReader.rs"]
mod reader;
use core_uobject::package::FPackage;
pub use reader::{FAssetDataTagMap, FPackageReader};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct FAssetData {
    pub path: PathBuf,
    pub package_name: String,
    pub name: String,
    pub class: String,
    pub records: Vec<FAssetDataTagMap>,
    pub thumbnail: Option<std::sync::Arc<ue_core::thumbnail::FObjectThumbnail>>,
    pub names: usize,
    pub imports: usize,
    pub exports: usize,
}

impl FAssetData {
    /// Read package metadata directly and verify all local export spans.
    pub fn read(path: &Path) -> Result<Self, String> {
        let (bytes, length) =
            FPackageReader::header(path).map_err(|e| format!("Package metadata: {e}"))?;
        let package = FPackage::read(&bytes)
            .map_err(|e| format!("Failed to parse {}: {e}", path.display()))?;
        let sidecar = path.with_extension("uexp");
        let limit = match fs::metadata(&sidecar) {
            Ok(m) => package.summary.header as u64 + m.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => length,
            Err(e) => return Err(format!("Failed to check {}: {e}", sidecar.display())),
        };
        for e in &package.exports {
            if e.size > 0
                && (e.offset < package.summary.header as u64
                    || e.offset.checked_add(e.size).is_none_or(|end| end > limit))
            {
                return Err(format!(
                    "{} export {} range {}+{} outside payload of {limit} bytes",
                    path.display(),
                    e.name,
                    e.offset,
                    e.size
                ));
            }
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Invalid package filename {}", path.display()))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset && e.name == stem)
            .or_else(|| package.exports.iter().find(|e| e.asset))
            .or_else(|| package.exports.iter().find(|e| e.name == stem));
        let class = match asset.map(|a| a.class) {
            Some(n) if n < 0 => package
                .imports
                .get(n.unsigned_abs() as usize - 1)
                .map(|row| row.name.clone()),
            Some(n) if n > 0 => package
                .exports
                .get(n as usize - 1)
                .map(|row| row.name.clone()),
            _ => None,
        };
        let name = asset.map_or_else(|| stem.to_owned(), |a| a.name.clone());
        let records = FPackageReader::records(&bytes, &package.summary)
            .map_err(|e| format!("{} registry failed: {e}", path.display()))?;
        let thumbnail = ue_core::thumbnail::FObjectThumbnail::find(
            &bytes[..package.summary.header],
            package.summary.thumbnails,
            &name,
        )
        .map_err(|e| format!("{} thumbnail index failed: {e}", path.display()))?
        .map(std::sync::Arc::new);
        Ok(Self {
            path: path.to_owned(),
            package_name: package.summary.name,
            name,
            thumbnail,
            records,
            class: class.unwrap_or_else(|| "Package".into()),
            names: package.names.0.len(),
            imports: package.imports.len(),
            exports: package.exports.len(),
        })
    }
}

#[derive(Default)]
pub struct FAssetRegistry {
    pub assets: Vec<FAssetData>,
    pub errors: Vec<String>,
}

impl FAssetRegistry {
    /// Resolve a legacy package under the explicit project content mount.
    pub fn game_package(content: &Path, path: &Path) -> Result<String, String> {
        core_uobject::package_name::FPackageName::from_mount("Game", content, path)
            .map_err(|e| format!("Game package: {e}"))
    }

    /// Recover absent summary names only when the caller supplies the project mount.
    pub fn scan_game(content: &Path) -> Result<Self, String> {
        let mut registry =
            Self::scan(content).map_err(|e| format!("Game content scan failed: {e}"))?;
        for asset in &mut registry.assets {
            if asset.package_name.is_empty() || asset.package_name == "None" {
                asset.package_name = Self::game_package(content, &asset.path)
                    .map_err(|e| format!("Legacy package resolution failed: {e}"))?;
            }
        }
        Ok(registry)
    }

    /// Discover native loose packages without following links outside the content tree.
    pub fn scan(content: &Path) -> Result<Self, String> {
        let mut paths = Vec::new();
        let mut dirs = vec![content.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for item in
                fs::read_dir(&dir).map_err(|e| format!("Failed to scan {}: {e}", dir.display()))?
            {
                let entry = item.map_err(|e| format!("Bad entry under {}: {e}", dir.display()))?;
                let kind = entry
                    .file_type()
                    .map_err(|e| format!("Failed to inspect {}: {e}", entry.path().display()))?;
                let path = entry.path();
                if kind.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if !kind.is_file()
                    || !path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                        s.eq_ignore_ascii_case("uasset") || s.eq_ignore_ascii_case("umap")
                    })
                {
                    continue;
                }
                paths.push(path);
            }
        }
        paths.sort_unstable();
        Self::gather(&paths).map_err(|e| format!("Gather {}: {e}", content.display()))
    }

    /// Publish deterministic registry rows while allowing independent package reads to overlap.
    fn gather(paths: &[PathBuf]) -> Result<Self, String> {
        let concurrency = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        let workers = concurrency.min(paths.len().div_ceil(64)).max(1);
        if workers == 1 {
            return Ok(Self::read_batch(paths));
        }
        std::thread::scope(|scope| {
            let mut jobs = Vec::new();
            for chunk in paths.chunks(paths.len().div_ceil(workers)) {
                let job = std::thread::Builder::new()
                    .name("AssetDataGatherer".into())
                    .spawn_scoped(scope, move || Self::read_batch(chunk))
                    .map_err(|e| format!("Start asset gatherer: {e}"))?;
                jobs.push(job);
            }
            let mut registry = Self::default();
            for job in jobs {
                let batch = job.join().map_err(|_| "Asset gatherer panicked")?;
                registry.assets.extend(batch.assets);
                registry.errors.extend(batch.errors);
            }
            Ok(registry)
        })
    }

    /// Retain each invalid package diagnostic alongside the successfully indexed assets.
    fn read_batch(paths: &[PathBuf]) -> Self {
        let mut result = Self::default();
        for path in paths {
            match FAssetData::read(path) {
                Ok(asset) => result.assets.push(asset),
                Err(error) => result.errors.push(error),
            }
        }
        result
    }
}
