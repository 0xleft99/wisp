//! Process / engine environment. Lightpanda is in-process: there is no
//! official Windows native engine, and we cannot attach to a running Chrome.

use std::env;
use std::fmt;
use std::path::PathBuf;

/// How this crate was compiled against the engine.
///
/// `auto` (crate default) becomes one of these after `build.rs` looks for an
/// installed kernel. Several app crates on one server should resolve `System`
/// so only the first install compiles the ~90MB `.so`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineMode {
    /// Rust + kernel together: `build.rs` builds or downloads `liblightpanda`
    /// and copies it next to the binary.
    Bundled,
    /// Rust only: link the `liblightpanda` already on this server
    /// (`LIGHTPANDA_LIB_DIR`, pkg-config, or the usual `/usr/lib` paths).
    System,
}

impl EngineMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::System => "system",
        }
    }

    pub fn from_build() -> Self {
        match option_env!("WISP_ENGINE_MODE").unwrap_or("bundled") {
            "system" => Self::System,
            _ => Self::Bundled,
        }
    }
}

impl fmt::Display for EngineMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeInfo {
    pub os: &'static str,
    pub arch: &'static str,
    pub wsl: bool,
    pub engine: &'static str,
    pub version: &'static str,
    pub engine_mode: EngineMode,
}

impl RuntimeInfo {
    pub fn linux_ok(&self) -> bool {
        self.os == "linux" || self.wsl
    }
}

/// Host the crate was compiled for, plus a WSL hint.
pub fn runtime() -> RuntimeInfo {
    RuntimeInfo {
        os: env::consts::OS,
        arch: env::consts::ARCH,
        wsl: is_wsl(),
        engine: "lightpanda",
        version: env!("CARGO_PKG_VERSION"),
        engine_mode: EngineMode::from_build(),
    }
}

pub fn is_wsl() -> bool {
    if env::var_os("WSL_DISTRO_NAME").is_some() || env::var_os("WSL_INTEROP").is_some() {
        return true;
    }
    if let Ok(s) = std::fs::read_to_string("/proc/version") {
        let low = s.to_ascii_lowercase();
        return low.contains("microsoft") || low.contains("wsl");
    }
    false
}

/// `{dir}/session.json` used by `BrowserBuilder::user_data`.
pub fn session_file(dir: impl Into<PathBuf>) -> PathBuf {
    dir.into().join("session.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_host() {
        let info = runtime();
        assert_eq!(info.engine, "lightpanda");
        assert!(!info.os.is_empty());
        assert!(!info.arch.is_empty());
        match option_env!("WISP_ENGINE_MODE") {
            Some("system") => assert_eq!(info.engine_mode, EngineMode::System),
            _ => assert_eq!(info.engine_mode, EngineMode::Bundled),
        }
    }

    #[test]
    fn engine_mode_names() {
        assert_eq!(EngineMode::Bundled.as_str(), "bundled");
        assert_eq!(EngineMode::System.as_str(), "system");
    }
}
