//! Mod installation: download, hash-verify, unzip into the launcher's mod staging area,
//! enable/disable, remove.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::repo::{self, ModEntry};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledMod {
    pub id: String,
    pub version: String,
    pub enabled: bool,
}

/// The launcher's staging roots inside the data dir:
///   gdpatch/mods/           ← enabled mods (copied to the game at launch)
///   gdpatch/mods-disabled/   ← disabled mods
fn staging_root(enabled: bool) -> PathBuf {
    let d = crate::paths::data_dir().join("gdpatch");
    if enabled {
        d.join("mods")
    } else {
        d.join("mods-disabled")
    }
}

fn registry_path() -> PathBuf {
    crate::paths::data_dir().join("installed.json")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Registry {
    mods: Vec<InstalledMod>,
}

fn load_registry() -> Registry {
    fs::read_to_string(registry_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_registry(r: &Registry) -> Result<(), String> {
    let p = registry_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(p, serde_json::to_string_pretty(r).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

/// Recursively copy a directory tree.
pub fn copy_tree(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Sanitize zip entry paths: refuse absolute paths and `..` traversal.
fn safe_zip_path(root: &Path, name: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            p => out.push(p),
        }
    }
    Some(out)
}

pub fn list_installed() -> Vec<InstalledMod> {
    load_registry()
        .mods
        .into_iter()
        .filter(|m| staging_root(m.enabled).join(&m.id).is_dir())
        .collect()
}

/// Download + verify + install a repo mod into the staging area.
pub fn install(index_url: &str, entry: &ModEntry) -> Result<InstalledMod, String> {
    let src = repo::resolve_file(index_url, &entry.file);
    let bytes = repo::fetch_file(&src).map_err(|e| format!("downloading {}: {e}", entry.id))?;

    // sha256 gate — the whole trust model
    use sha2::Digest;
    let digest = hex::encode(sha2::Sha256::digest(&bytes));
    if !digest.eq_ignore_ascii_case(&entry.sha256) {
        return Err(format!(
            "sha256 mismatch for {}: expected {}, got {digest} — refusing to install",
            entry.id, entry.sha256
        ));
    }

    let target = staging_root(true).join(&entry.id);
    if target.exists() {
        fs::remove_dir_all(&target).map_err(|e| e.to_string())?; // upgrade = replace
    }
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;

    let reader = std::io::Cursor::new(&bytes);
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| format!("bad zip: {e}"))?;

    // The spec: exactly one top-level folder named = mod id. Tolerate and normalize:
    //  - single root folder with any name → its contents move into <id>/
    //  - no root folder → all contents move into <id>/
    let names: Vec<String> = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().map(|f| f.name().to_string()))
        .collect();
    // The spec: one top-level folder named = mod id. Tolerate and normalize:
    // a single shared root folder (any name) is stripped; its contents move into <id>/.
    let strip_prefix = {
        let roots: std::collections::BTreeSet<String> = names
            .iter()
            .filter_map(|n| n.split_once('/').map(|(r, _)| r.to_string()))
            .collect();
        let all_have_root = !names.is_empty() && names.iter().all(|n| n.contains('/'));
        if all_have_root && roots.len() == 1 {
            let prefix = format!("{}/", roots.into_iter().next().unwrap());
            let real_prefix = names.iter().all(|n| n.starts_with(&prefix));
            real_prefix.then_some(prefix)
        } else {
            None
        }
    };

    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().to_string();
        if name.ends_with('/') {
            continue;
        }
        let name = strip_prefix
            .as_ref()
            .map(|p| name.strip_prefix(p.as_str()).unwrap_or(&name).to_string())
            .unwrap_or(name);
        let Some(dest) = safe_zip_path(&target, &name) else {
            return Err(format!("zip contains unsafe path: {}", f.name()));
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
    }

    // sanity: GDPatch requires gdpatch_mod.toml
    if !target.join("gdpatch_mod.toml").is_file() {
        let _ = fs::remove_dir_all(&target);
        return Err(format!(
            "{}: zip has no gdpatch_mod.toml at its root — not a GDPatch mod",
            entry.id
        ));
    }

    let installed = InstalledMod {
        id: entry.id.clone(),
        version: entry.version.clone(),
        enabled: true,
    };
    let mut reg = load_registry();
    reg.mods.retain(|m| m.id != entry.id);
    reg.mods.push(installed.clone());
    save_registry(&reg)?;
    Ok(installed)
}

/// Toggle a mod by moving it between the enabled and disabled staging roots.
pub fn set_enabled(id: &str, enabled: bool) -> Result<(), String> {
    let mut reg = load_registry();
    let Some(m) = reg.mods.iter_mut().find(|m| m.id == id) else {
        return Err(format!("mod {id} is not installed"));
    };
    let from = staging_root(!enabled).join(id);
    let to = staging_root(enabled).join(id);
    if from.is_dir() {
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::rename(&from, &to).map_err(|e| e.to_string())?;
    } else if !to.is_dir() {
        return Err(format!("mod {id} has no files in staging"));
    }
    m.enabled = enabled;
    save_registry(&reg)
}

/// Remove a mod entirely.
pub fn remove(id: &str) -> Result<(), String> {
    let mut reg = load_registry();
    for enabled in [true, false] {
        let p = staging_root(enabled).join(id);
        if p.is_dir() {
            fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
        }
    }
    reg.mods.retain(|m| m.id != id);
    save_registry(&reg)
}

/// Enabled mod folders ready to be staged into the game directory.
pub fn enabled_mods() -> Vec<PathBuf> {
    list_installed()
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| staging_root(true).join(m.id))
        .collect()
}
