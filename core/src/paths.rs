//! Data/config layout and tool discovery.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    pub game_path: Option<String>,
    pub game_build: Option<String>,
    pub repo_url: Option<String>,
}

/// Where the launcher keeps everything it owns.
/// Order: $SNAPTIC_MODLOADER_DATA → dev `data/` next to the source → OS local data dir.
pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SNAPTIC_MODLOADER_DATA") {
        return PathBuf::from(p);
    }
    #[cfg(debug_assertions)]
    {
        let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
        if dev.is_dir() {
            return dev;
        }
    }
    match dirs::data_local_dir() {
        Some(mut d) => {
            d.push("snaptic-modloader");
            d
        }
        None => PathBuf::from("data"),
    }
}

/// Bundled tools (gore, GDRE, gdpatch_loader.dll).
/// Order: $SNAPTIC_MODLOADER_TOOLS → dev `tools/bin` next to the source →
/// the launcher's data dir (writable: AppImage/NSIS installs are read-only).
pub fn tools_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SNAPTIC_MODLOADER_TOOLS") {
        return PathBuf::from(p);
    }
    #[cfg(debug_assertions)]
    {
        let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/bin");
        if dev.is_dir() {
            return dev;
        }
    }
    data_dir().join("tools")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn load_config() -> Config {
    match fs::read_to_string(config_path()) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => Config::default(),
    }
}

pub fn save_config(cfg: &Config) -> Result<(), String> {
    let p = config_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let s = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(p, s).map_err(|e| e.to_string())
}

/// The mod repo this launcher ships with — a raw file, not the HTML page.
pub const DEFAULT_REPO_URL: &str =
    "https://raw.githubusercontent.com/MrTheDerpier/SNAPTIC-modloader-mods/main/index.json";

/// The pre-0.1.3 placeholder; silently migrated to the real default.
const LEGACY_PLACEHOLDER: &str = "https://example.com/SNAPTIC-modloader-mods/index.json";

/// Effective repo: user-set URL → (dev builds only) a local checkout → the
/// shipped GitHub raw default. Release builds need zero configuration.
pub fn effective_repo_url(cfg: &Config) -> String {
    if let Some(u) = cfg.repo_url.as_deref() {
        let u = u.trim();
        if !u.is_empty() && u != LEGACY_PLACEHOLDER {
            return u.to_string();
        }
    }
    #[cfg(debug_assertions)]
    {
        let local = Path::new("/home/cohen/games/SNAPTIC-modloader-mods/index.json");
        if local.exists() {
            return format!("file://{}", local.display());
        }
    }
    DEFAULT_REPO_URL.to_string()
}

/// `true` if the game has already been decompiled into the launcher's data dir.
pub fn is_decompiled() -> bool {
    data_dir()
        .join("project")
        .join("project.godot")
        .exists()
}
