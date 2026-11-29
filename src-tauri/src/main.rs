#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use snaptic_core as core;

#[derive(Serialize)]
struct StatusReport {
    data_dir: String,
    game: Option<core::detect::GameInfo>,
    decompiled: bool,
    repo_url: String,
    tools: core::toolsdl::ToolsStatus,
    runner: Option<core::launch::Runner>,
    installed: Vec<core::mods::InstalledMod>,
    staged: bool,
}

#[tauri::command]
fn get_status() -> StatusReport {
    let cfg = core::paths::load_config();
    let game = cfg
        .game_path
        .as_deref()
        .and_then(core::detect::inspect_manual);
    StatusReport {
        data_dir: core::paths::data_dir().to_string_lossy().to_string(),
        decompiled: core::paths::is_decompiled(),
        repo_url: core::paths::effective_repo_url(&cfg),
        game,
        tools: core::toolsdl::status(),
        runner: core::launch::find_runner(),
        installed: core::mods::list_installed(),
        staged: cfg
            .game_path
            .as_deref()
            .map(core::launch::is_staged)
            .unwrap_or(false),
    }
}

/// Download any missing tools (gore, GDRE, GDPatch loader) into the launcher's
/// data dir. The frontend runs this on boot when the status shows gaps.
#[tauri::command]
fn ensure_tools(app: AppHandle) -> Result<(), String> {
    std::thread::spawn(move || {
        let emit = |line: &str| {
            let _ = app.emit("tools-log", line);
        };
        match core::toolsdl::ensure_tools(emit) {
            Ok(st) => {
                let _ = app.emit("tools-ready", st);
            }
            Err(e) => {
                let _ = app.emit("tools-error", e);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn detect_game() -> Option<core::detect::GameInfo> {
    let info = core::detect::find_game();
    if let Some(ref i) = info {
        let mut cfg = core::paths::load_config();
        cfg.game_path = Some(i.exe_path.clone());
        cfg.game_build = i.build_id.clone();
        let _ = core::paths::save_config(&cfg);
    }
    info
}

#[tauri::command]
fn set_game_path(path: String) -> Result<core::detect::GameInfo, String> {
    let Some(info) = core::detect::inspect_manual(&path) else {
        return Err("that file is not the SNAPTIC demo (snaptic.exe with an embedded Godot pack)".into());
    };
    let mut cfg = core::paths::load_config();
    cfg.game_path = Some(info.exe_path.clone());
    cfg.game_build = info.build_id.clone();
    core::paths::save_config(&cfg)?;
    Ok(info)
}

#[tauri::command]
fn decompile(app: AppHandle) -> Result<(), String> {
    let exe = core::paths::load_config()
        .game_path
        .ok_or("no game path set — detect or pick the game first")?;
    std::thread::spawn(move || {
        let emit_app = app.clone();
        let result = core::decomp::decompile(&exe, move |line| {
            let _ = emit_app.emit("decompile-log", line);
        });
        match result {
            Ok(rep) => {
                let _ = app.emit("decompile-done", rep);
            }
            Err(e) => {
                let _ = app.emit("decompile-error", e);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn repo_get() -> Result<serde_json::Value, String> {
    let cfg = core::paths::load_config();
    let url = core::paths::effective_repo_url(&cfg);
    let index = core::repo::fetch_index(&url)?;
    Ok(serde_json::json!({ "url": url, "index": index }))
}

#[tauri::command]
fn repo_set_url(url: String) -> Result<(), String> {
    let mut cfg = core::paths::load_config();
    cfg.repo_url = Some(url);
    core::paths::save_config(&cfg)
}

#[tauri::command]
fn mod_install(app: AppHandle, id: String) -> Result<(), String> {
    std::thread::spawn(move || {
        let cfg = core::paths::load_config();
        let url = core::paths::effective_repo_url(&cfg);
        let result = core::repo::fetch_index(&url).and_then(|idx| {
            let entry = idx
                .mods
                .iter()
                .find(|m| m.id == id)
                .cloned()
                .ok_or_else(|| format!("mod {id} is not in the index"))?;
            let _ = app.emit(
                "modlog",
                format!("downloading {} v{}…", entry.name, entry.version),
            );
            core::mods::install(&url, &entry)
        });
        match result {
            Ok(m) => {
                let _ = app.emit("mod-installed", m);
            }
            Err(e) => {
                let _ = app.emit("mod-error", e);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn mod_toggle(id: String, enabled: bool) -> Result<(), String> {
    core::mods::set_enabled(&id, enabled)
}

#[tauri::command]
fn mod_remove(id: String) -> Result<(), String> {
    core::mods::remove(&id)
}

#[tauri::command]
fn launch(app: AppHandle, modded: bool) -> Result<(), String> {
    let exe = core::paths::load_config()
        .game_path
        .ok_or("no game path set")?;
    std::thread::spawn(move || {
        let emit_app = app.clone();
        let on_line = move |line: &str| {
            let _ = emit_app.emit("launch-log", line);
        };
        let result = core::launch::launch_and_watch(&exe, modded, on_line);
        let payload = match result {
            Ok(r) => serde_json::json!({ "ok": true, "runner": r.runner, "modded": r.modded }),
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
        };
        let _ = app.emit("launch-done", payload);
    });
    Ok(())
}

#[tauri::command]
fn restore_vanilla() -> Result<(), String> {
    if let Some(exe) = core::paths::load_config().game_path {
        core::launch::restore_vanilla(&exe)?;
    }
    Ok(())
}

#[tauri::command]
fn open_project() -> Result<(), String> {
    let dir = core::paths::data_dir().join("project");
    if !dir.is_dir() {
        return Err("project not decompiled yet".into());
    }
    #[cfg(target_os = "windows")]
    let ok = std::process::Command::new("explorer").arg(&dir).spawn().is_ok();
    #[cfg(not(target_os = "windows"))]
    let ok = std::process::Command::new("xdg-open").arg(&dir).spawn().is_ok();
    if ok {
        Ok(())
    } else {
        Err("could not open the file manager".into())
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_status,
            detect_game,
            set_game_path,
            decompile,
            repo_get,
            repo_set_url,
            mod_install,
            mod_toggle,
            mod_remove,
            launch,
            restore_vanilla,
            open_project,
            ensure_tools
        ])
        .run(tauri::generate_context!())
        .expect("error while running SNAPTIC Modloader");
}
