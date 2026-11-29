//! Launching the game — vanilla (zero files touched) or modded (GDPatch staged in,
//! cleaned up after the game exits). The game folder always returns to pristine state.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::mods;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StagedManifest {
    /// Paths we created inside the game dir (removed on cleanup).
    created: Vec<String>,
}

fn game_dir(exe: &str) -> PathBuf {
    Path::new(exe)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
}

fn staged_manifest_path(exe: &str) -> PathBuf {
    game_dir(exe).join("GDPatch/.snaptic-staged.json")
}

fn gdpatch_loader_dll() -> PathBuf {
    crate::paths::tools_dir().join("gdpatch_loader.dll")
}

/// Is a GDPatch staging of ours currently present in the game dir?
pub fn is_staged(exe: &str) -> bool {
    staged_manifest_path(exe).is_file()
}

/// Stage GDPatch + enabled mods into the game dir. Records exactly what we create
/// so cleanup only ever removes our own artifacts.
pub fn stage_modded(exe: &str) -> Result<(), String> {
    if is_staged(exe) {
        return Ok(()); // already staged this session
    }
    let loader = gdpatch_loader_dll();
    if !loader.is_file() {
        return Err(
            "gdpatch_loader.dll not found in tools/bin — download it from GDPatch releases".into(),
        );
    }
    let dir = game_dir(exe);

    let mut created: Vec<String> = Vec::new();
    let mut guard = Vec::new();

    // 1. winmm.dll (the GDPatch hook)
    let winmm = dir.join("winmm.dll");
    if !winmm.exists() {
        fs::copy(&loader, &winmm).map_err(|e| format!("staging winmm.dll: {e}"))?;
        created.push("winmm.dll".into());
        guard.push(winmm);
    } else {
        return Err("game folder already has a winmm.dll that this modloader did not create — refusing to overwrite".into());
    }

    // 2. GDPatch/mods/<id> for every enabled mod
    let mods_dir = dir.join("GDPatch/mods");
    let mods_dir_new = !dir.join("GDPatch").exists();
    fs::create_dir_all(&mods_dir).map_err(|e| format!("staging GDPatch dir: {e}"))?;
    if mods_dir_new {
        created.push("GDPatch".into());
    }
    let staged_mods = mods::enabled_mods();
    if staged_mods.is_empty() {
        cleanup_paths(exe, &guard);
        return Err("no enabled mods — enable one first, or use vanilla launch".into());
    }
    for m in staged_mods {
        let id = m.file_name().unwrap_or_default().to_string_lossy().to_string();
        let dest = mods_dir.join(&id);
        mods::copy_tree(&m, &dest).map_err(|e| format!("staging mod {id}: {e}"))?;
        created.push(format!("GDPatch/mods/{id}"));
    }

    // persist what we created so cleanup survives a launcher restart
    let manifest = StagedManifest { created };
    let mp = staged_manifest_path(exe);
    fs::create_dir_all(mp.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&mp, serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn cleanup_paths(exe: &str, extra: &[PathBuf]) {
    let dir = game_dir(exe);
    let manifest = fs::read_to_string(staged_manifest_path(exe))
        .ok()
        .and_then(|s| serde_json::from_str::<StagedManifest>(&s).ok());
    if let Some(m) = manifest {
        for p in m.created.iter().rev() {
            let full = dir.join(p);
            if full.is_dir() {
                let _ = fs::remove_dir_all(&full);
            } else if full.is_file() {
                let _ = fs::remove_file(&full);
            }
        }
    }
    for p in extra {
        if p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
    let _ = fs::remove_file(staged_manifest_path(exe));
}

/// Remove anything we staged. Safe to call at any time ("Restore vanilla").
pub fn restore_vanilla(exe: &str) -> Result<(), String> {
    cleanup_paths(exe, &[]);
    Ok(())
}

pub fn wine_available() -> bool {
    Command::new("wine")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchResult {
    pub pid: u32,
    pub runner: String,
    pub modded: bool,
}

/// Launch the game. Blocks until the game exits, then cleans up any staging.
/// Run it on a background thread; `on_line` gets the runner description.
pub fn launch_and_watch(
    exe: &str,
    modded: bool,
    on_line: &mut dyn FnMut(&str),
) -> Result<LaunchResult, String> {
    let exe_path = PathBuf::from(exe);
    if !exe_path.is_file() {
        return Err(format!("game exe not found: {exe}"));
    }

    let (runner, mut cmd) = if cfg!(target_os = "windows") {
        (String::from("direct"), Command::new(exe))
    } else {
        if !wine_available() {
            return Err("Wine is not installed — needed to run this Windows build on Linux (or launch via Steam Proton with the GDPatch launch option)".into());
        }
        let mut c = Command::new("wine");
        c.arg(exe_path.canonicalize().unwrap_or(exe_path));
        (String::from("wine"), c)
    };

    if modded {
        stage_modded(exe)?;
        if !cfg!(target_os = "windows") {
            cmd.env("WINEDLLOVERRIDES", "winmm=n,b");
        }
    }

    on_line(&format!("launching via {runner} ({}), modded={modded}", exe));

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start game: {e}"))?;
    let pid = child.id();
    let _ = child.wait(); // the game owns the process until exit
    if modded {
        restore_vanilla(exe)?;
        on_line("game exited — restored vanilla game folder");
    } else {
        on_line("game exited");
    }
    Ok(LaunchResult { pid, runner, modded })
}
