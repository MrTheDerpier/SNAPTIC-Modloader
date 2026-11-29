//! Mod repo access: fetch + validate the `index.json` manifest and resolve mod files.
//!
//! Supported index locations: `https://…/index.json` (any static host / git raw)
//! or `file:///…/index.json` / bare local paths (for the bundled skeleton repo).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RepoMeta {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub maintainer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GameDef {
    #[serde(default)]
    pub builds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Dep {
    pub id: String,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModEntry {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub builds: Option<Vec<String>>,
    pub file: String,
    pub sha256: String,
    #[serde(default)]
    pub dependencies: Vec<Dep>,
    #[serde(default)]
    pub released: Option<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
}

fn default_version() -> String {
    "0.0.0".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoIndex {
    pub schema: u32,
    #[serde(default)]
    pub repo: RepoMeta,
    #[serde(default)]
    pub games: std::collections::HashMap<String, GameDef>,
    #[serde(default)]
    pub mods: Vec<ModEntry>,
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Fetch and validate the manifest.
pub fn fetch_index(url: &str) -> Result<RepoIndex, String> {
    let text = if url.starts_with("http://") || url.starts_with("https://") {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        client
            .get(url)
            .send()
            .map_err(|e| format!("request failed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("server responded: {e}"))?
            .text()
            .map_err(|e| e.to_string())?
    } else {
        let path = url.strip_prefix("file://").unwrap_or(url);
        fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?
    };

    let index: RepoIndex = serde_json::from_str(&text).map_err(|e| format!("invalid index.json: {e}"))?;
    if index.schema != 1 {
        return Err(format!("unsupported schema {} (expected 1)", index.schema));
    }
    for m in &index.mods {
        if m.id.is_empty() || m.id.contains(' ') {
            return Err(format!("bad mod id: {:?}", m.id));
        }
        if m.file.is_empty() {
            return Err(format!("mod {} has no file", m.id));
        }
        if !is_hex64(&m.sha256) {
            return Err(format!("mod {} has a bad sha256", m.id));
        }
    }
    Ok(index)
}

/// Turn the manifest's relative `file` path into an absolute source (URL or local path).
pub fn resolve_file(index_url: &str, file: &str) -> String {
    if file.starts_with("http://") || file.starts_with("https://") {
        return file.to_string();
    }
    if index_url.starts_with("http://") || index_url.starts_with("https://") {
        // dirname of the index URL
        let base = match index_url.rfind('/') {
            Some(i) => &index_url[..i],
            None => index_url,
        };
        return format!("{base}/{file}");
    }
    let idx = index_url.strip_prefix("file://").unwrap_or(index_url);
    let dir = Path::new(idx).parent().unwrap_or_else(|| Path::new("."));
    let joined: PathBuf = dir.join(file);
    joined.to_string_lossy().to_string()
}

/// Fetch a mod zip's bytes from its resolved location.
pub fn fetch_file(src: &str) -> Result<Vec<u8>, String> {
    if src.starts_with("http://") || src.starts_with("https://") {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get(src)
            .send()
            .map_err(|e| format!("download failed: {e}"))?;
        let resp = resp.error_for_status().map_err(|e| format!("server responded: {e}"))?;
        resp.bytes()
            .map_err(|e| e.to_string())
            .map(|b| b.to_vec())
    } else {
        fs::read(src.strip_prefix("file://").unwrap_or(src))
            .map_err(|e| format!("cannot read {src}: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_files() {
        assert_eq!(
            resolve_file("https://x.test/SNAPTIC-modloader-mods/index.json", "mods/a/a-1.0.0.zip"),
            "https://x.test/SNAPTIC-modloader-mods/mods/a/a-1.0.0.zip"
        );
        assert!(resolve_file("file:///home/cohen/games/SNAPTIC-modloader-mods/index.json", "mods/a/a.zip")
            .ends_with("SNAPTIC-modloader-mods/mods/a/a.zip"));
    }

    #[test]
    fn rejects_bad_schema() {
        let json = r#"{"schema": 99, "mods": []}"#;
        let tmp = std::env::temp_dir().join("snaptic_test_index.json");
        std::fs::write(&tmp, json).unwrap();
        assert!(fetch_index(&format!("file://{}", tmp.display())).is_err());
    }
}
