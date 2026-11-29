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

#[derive(Debug, Clone, Serialize)]
pub struct Runner {
    /// "direct" | "wine" | "proton"
    pub kind: String,
    /// The wine binary to invoke (empty for direct).
    pub exe: String,
    /// Display name, e.g. "wine-9.0" or "GE-Proton9-27".
    pub name: String,
}

/// Where Proton builds live (Valve + GE custom installs).
fn proton_roots() -> Vec<std::path::PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    [
        home.join(".steam/steam/steamapps/common"),
        home.join(".local/share/Steam/steamapps/common"),
        home.join(".steam/steam/compatibilitytools.d"),
        home.join(".local/share/Steam/compatibilitytools.d"),
    ]
    .to_vec()
}

/// Find a runner for the Windows build: system wine first, then any
/// installed Proton (GE-Proton, Proton Experimental, …), newest first.
pub fn find_runner() -> Option<Runner> {
    if cfg!(target_os = "windows") {
        return Some(Runner {
            kind: "direct".into(),
            exe: String::new(),
            name: "direct".into(),
        });
    }
    // system wine
    if let Ok(out) = Command::new("wine").arg("--version").output() {
        if out.status.success() {
            return Some(Runner {
                kind: "wine".into(),
                exe: "wine".into(),
                name: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            });
        }
    }
    // Proton: every <root>/<tool-name>/files/bin/wine
    let mut candidates: Vec<(String, std::path::PathBuf)> = Vec::new();
    for root in proton_roots() {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for e in entries.flatten() {
            let wine = e.path().join("files/bin/wine");
            if wine.is_file() {
                let name = e.file_name().to_string_lossy().to_string();
                candidates.push((name, wine));
            }
        }
    }
    // newest-looking first: GE-Proton* and higher version strings sort late
    candidates.sort_by(|a, b| b.0.to_lowercase().cmp(&a.0.to_lowercase()));
    let (name, wine) = candidates.into_iter().next()?;
    Some(Runner {
        kind: "proton".into(),
        exe: wine.to_string_lossy().to_string(),
        name,
    })
}

/// A dedicated wine prefix for launcher-driven game runs.
fn wine_prefix() -> std::path::PathBuf {
    let p = crate::paths::data_dir().join("wineprefix");
    let _ = fs::create_dir_all(&p);
    p
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchResult {
    pub pid: u32,
    pub runner: String,
    pub modded: bool,
}

/// Launch the game. Blocks until the game exits, then cleans up any staging.
/// The game's console (stdout/stderr, incl. Wine/GDScript/GDPatch output) is
/// streamed to `on_line` live, so mod errors are visible in the launcher.
pub fn launch_and_watch(
    exe: &str,
    modded: bool,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<LaunchResult, String> {
    use std::io::BufRead;
    use std::sync::mpsc;

    let exe_path = PathBuf::from(exe);
    if !exe_path.is_file() {
        return Err(format!("game exe not found: {exe}"));
    }

    let (runner_kind, mut cmd) = if cfg!(target_os = "windows") {
        (String::from("direct"), Command::new(exe_path))
    } else {
        let Some(runner) = find_runner() else {
            return Err(
                "no wine or Proton found on this system — install wine, or launch via \
                 Steam with the GDPatch launch option: WINEDLLOVERRIDES=\"winmm=n,b\" %command%"
                    .into(),
            );
        };
        let mut c = Command::new(&runner.exe);
        c.arg(exe_path.canonicalize().unwrap_or(exe_path))
            .env("WINEPREFIX", wine_prefix());
        (runner.name, c)
    };

    if modded {
        stage_modded(exe)?;
        if !cfg!(target_os = "windows") {
            cmd.env("WINEDLLOVERRIDES", "winmm=n,b");
        }
    }

    on_line(&format!("launching via {runner_kind}, modded={modded}"));

    // pipe the game console so mod/GDPatch output is visible in the launcher
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start game: {e}"))?;
    let pid = child.id();

    let (tx, rx) = mpsc::channel::<String>();
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        }));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || {
            for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        }));
    }
    drop(tx); // readers keep their clones; the channel closes when they finish

    // live-stream the console while the game runs
    while let Ok(line) = rx.recv() {
        on_line(&line);
    }
    for t in readers {
        let _ = t.join();
    }

    let _ = child.wait();
    if modded {
        restore_vanilla(exe)?;
        on_line("game exited — restored vanilla game folder");
    } else {
        on_line("game exited");
    }
    Ok(LaunchResult { pid, runner: runner_kind, modded })
}
