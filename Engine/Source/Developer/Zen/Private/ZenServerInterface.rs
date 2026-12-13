use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ue_core::{compact_binary::FCbFieldView, config::FConfigFile};

#[derive(Debug)]
pub struct FZenServiceInstance {
    port: u16,
    directory: PathBuf,
}

impl FZenServiceInstance {
    /// Resolve the local cache endpoint without starting a second service.
    pub fn local(project: &Path) -> Result<Self, String> {
        let mut files = Vec::new();
        if let Some(engine) = std::env::var_os("UE_ENGINE_DIR") {
            files.push(PathBuf::from(engine).join("Config/BaseEngine.ini"));
        }
        if let Some(dir) = project.parent() {
            files.push(dir.join("Config/DefaultEngine.ini"));
            files.push(dir.join("Saved/Config/WindowsEditor/Engine.ini"));
        }
        let mut config = Vec::new();
        for file in files {
            if let Some(layer) = FConfigFile::optional(&file)
                .map_err(|e| format!("Read Zen settings {}: {e}", file.display()))?
            {
                config.push(layer);
            }
        }
        if !config
            .iter()
            .rev()
            .find_map(|c| c.get_bool("Zen", "AutoLaunch"))
            .unwrap_or(true)
        {
            return Err("No local auto-launch endpoint configured".into());
        }
        let value = |key: &str| {
            config
                .iter()
                .rev()
                .find_map(|c| c.values("Zen.AutoLaunch", key).last().copied())
        };
        let port = value("DesiredPort")
            .unwrap_or("8558")
            .parse::<u16>()
            .map_err(|e| format!("Zen desired port: {e}"))?;
        let override_name =
            value("LocalDataCachePathEnvOverride").unwrap_or("UE-LocalDataCachePath");
        let directory = if let Some(path) =
            std::env::var_os(override_name).filter(|v| !v.is_empty() && v != "None")
        {
            PathBuf::from(path).join("Zen")
        } else {
            let path =
                value("DataPath").unwrap_or("%ENGINEVERSIONAGNOSTICINSTALLEDUSERDIR%Zen/Data");
            if let Some(rest) = path.strip_prefix("%ENGINEVERSIONAGNOSTICINSTALLEDUSERDIR%") {
                let local = std::env::var_os("LOCALAPPDATA")
                    .ok_or("Missing local application directory")?;
                PathBuf::from(local)
                    .join("UnrealEngine/Common")
                    .join(rest.trim_start_matches(['/', '\\']))
            } else {
                PathBuf::from(path)
            }
        };
        if !directory.is_absolute() || port == 0 {
            return Err("Invalid local Zen directory or port".into());
        }
        Ok(Self { port, directory })
    }

    /// Compare the status object's served directory with the selected local store.
    pub fn verify_directory(bytes: &[u8], expected: &Path) -> Result<(), String> {
        let root = FCbFieldView::read(bytes).map_err(|e| format!("Zen status object: {e}"))?;
        let actual = root
            .get("dataDir")
            .map_err(|e| format!("Zen dataDir lookup: {e}"))?
            .and_then(FCbFieldView::as_str)
            .filter(|s| !s.is_empty())
            .ok_or("No Zen dataDir string")?;
        let normalize = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_lowercase();
        if normalize(actual) != normalize(&expected.to_string_lossy()) {
            return Err(format!(
                "Zen directory mismatch: {actual} vs {}",
                expected.display()
            ));
        }
        Ok(())
    }

    /// Check readiness and reject unrelated listeners on the configured loopback port.
    fn probe(&self) -> Result<(), String> {
        let mut failure = String::new();
        for ip in [
            std::net::Ipv6Addr::LOCALHOST.into(),
            std::net::Ipv4Addr::LOCALHOST.into(),
        ] {
            let addr = SocketAddr::new(ip, self.port);
            if let Err(e) = Self::get(addr, "/health/ready", "text/plain") {
                failure = format!("Readiness at {addr}: {e}");
                continue;
            }
            let body = Self::get(addr, "/status/status", "application/x-ue-cb")
                .map_err(|e| format!("Status at {addr}: {e}"))?;
            return Self::verify_directory(&body, &self.directory)
                .map_err(|e| format!("Confirm service at {addr}: {e}"));
        }
        Err(failure)
    }

    /// Bound a close-delimited local HTTP request by time and memory.
    fn get(addr: SocketAddr, path: &str, accept: &str) -> Result<Vec<u8>, String> {
        let timeout = Duration::from_millis(500);
        let mut stream =
            TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("Connect: {e}"))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|e| format!("Set send timeout: {e}"))?;
        write!(
            stream,
            "GET {path} HTTP/1.0\r\nHost: {addr}\r\nAccept: {accept}\r\nConnection: close\r\n\r\n"
        )
        .map_err(|e| format!("Send request: {e}"))?;
        let mut reply = Vec::new();
        let mut buf = [0; 4096];
        let until = Instant::now() + timeout;
        while reply.len() <= 1024 * 1024 {
            let remaining = until
                .checked_duration_since(Instant::now())
                .ok_or("Zen request timed out")?;
            stream
                .set_read_timeout(Some(remaining))
                .map_err(|e| format!("Set read timeout: {e}"))?;
            let n = stream
                .read(&mut buf)
                .map_err(|e| format!("Read response: {e}"))?;
            if n == 0 {
                let pos = reply
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .ok_or("Incomplete response headers")?;
                let head = std::str::from_utf8(&reply[..pos])
                    .map_err(|e| format!("Response headers: {e}"))?;
                let mut lines = head.lines();
                let status = lines.next().ok_or("Missing HTTP status")?;
                if !status.starts_with("HTTP/1.") || status.split_whitespace().nth(1) != Some("200")
                {
                    return Err(format!("Unexpected status: {status}"));
                }
                for (name, value) in lines.filter_map(|line| line.split_once(':')) {
                    if name.eq_ignore_ascii_case("Transfer-Encoding") {
                        return Err("Unsupported HTTP transfer coding".into());
                    }
                    if name.eq_ignore_ascii_case("Content-Length")
                        && value.trim().parse::<usize>().ok() != Some(reply.len() - pos - 4)
                    {
                        return Err("Incorrect Zen response size".into());
                    }
                }
                return Ok(reply.split_off(pos + 4));
            }
            reply.extend_from_slice(&buf[..n]);
        }
        Err("Oversized Zen response".into())
    }
}

#[derive(Default)]
pub struct FServiceInstanceManager {
    project: Option<PathBuf>,
    worker: Option<std::thread::JoinHandle<Result<(), String>>>,
    next: Option<Instant>,
    previous: Option<Result<(), String>>,
}

impl FServiceInstanceManager {
    /// Bind probes to the lifetime of a single editor project.
    pub fn new(project: Option<PathBuf>) -> Self {
        Self {
            project,
            ..Self::default()
        }
    }

    /// Keep at most one outstanding probe and publish only observed state changes.
    pub fn update(&mut self) -> Option<Result<(), String>> {
        let now = Instant::now();
        if let Some(job) = self.worker.as_ref() {
            if !job.is_finished() {
                return None;
            }
            let result = self
                .worker
                .take()?
                .join()
                .unwrap_or_else(|_| Err("Zen status worker panicked".into()));
            if self.previous.as_ref() != Some(&result) {
                self.previous = Some(result.clone());
                return Some(result);
            }
        }
        if self.next.is_none_or(|when| now >= when) {
            self.next = Some(now + Duration::from_secs(5));
            let path = self.project.clone()?;
            match std::thread::Builder::new()
                .name("ZenStatus".into())
                .spawn(move || {
                    let service = FZenServiceInstance::local(&path)
                        .map_err(|e| format!("Resolve Zen endpoint: {e}"))?;
                    service.probe().map_err(|e| format!("Query local Zen: {e}"))
                }) {
                Ok(job) => self.worker = Some(job),
                Err(e) => {
                    let result = Err(format!("Start Zen worker: {e}"));
                    self.previous = Some(result.clone());
                    return Some(result);
                }
            }
        }
        None
    }
}
