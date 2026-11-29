//! Locating the SNAPTIC demo installation (Steam app 5273300).

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;

pub const APP_ID: &str = "5273300";
pub const APP_MANIFEST: &str = "appmanifest_5273300.acf";
pub const GAME_EXE: &str = "snaptic.exe";

#[derive(Debug, Clone, Serialize)]
pub struct GameInfo {
    pub exe_path: String,
    pub build_id: Option<String>,
    /// How we found it: "steam" | "steam-portable" | "manual"
    pub source: String,
}

/// Standard Steam roots on this machine type.
fn steam_roots() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home"));
    [
        home.join(".steam/steam"),
        home.join(".local/share/Steam"),
        // Flatpak Steam
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.steam/steam"),
        // Windows-ish default paths (harmless on Linux)
        PathBuf::from("C:/Program Files (x86)/Steam"),
    ]
    .to_vec()
}

/// All Steam libraries: every root plus every `"path"` found in its libraryfolders.vdf.
pub fn steam_libraries() -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        if !root.is_dir() {
            continue;
        }
        if !libs.contains(&root) {
            libs.push(root.clone());
        }
        let vdf = root.join("steamapps/libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf) {
            for p in vdf_paths(&text) {
                let path = PathBuf::from(&p);
                if path.is_dir() && !libs.contains(&path) {
                    libs.push(path);
                }
            }
        }
    }
    for p in home_libraries() {
        if !libs.contains(&p) {
            libs.push(p);
        }
    }
    libs
}

/// Parse `appmanifest_5273300.acf` (Valve's quoted format) for a key.
/// `buildid` and `installdir` are what we care about.
pub fn acf_get(text: &str, key: &str) -> Option<String> {
    let quoted: Vec<&str> = text.split('"').collect();
    let mut i = 0;
    while i + 2 < quoted.len() {
        if quoted[i] == key {
            // next non-empty quoted token after the separator
            if let Some(v) = quoted[i + 2..].iter().find(|s| !s.is_empty()) {
                return Some(v.to_string());
            }
        }
        i += 1;
    }
    None
}

/// Extract every `"path"	"X"` value from a libraryfolders.vdf.
fn vdf_paths(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find("\"path\"") {
        let after = &rest[pos + 6..];
        // the value is the text between the next pair of quotes
        if let Some(q1) = after.find('"') {
            if let Some(rel) = after[q1 + 1..].find('"') {
                let value = after[q1 + 1..q1 + 1 + rel].replace("\\\\", "\\");
                if !value.is_empty() && !out.contains(&value) {
                    out.push(value);
                }
            }
        }
        rest = after;
    }
    out
}

/// Manual/portable installs: shallow-scan $HOME (two levels) for folders that
/// contain a `steamapps` dir — covers layouts like ~/games that real Steam
/// doesn't know about.
fn home_libraries() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut libs = Vec::new();
    let Ok(entries) = fs::read_dir(&home) else {
        return libs;
    };
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_dir() || e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.join("steamapps").is_dir() && !libs.contains(&p) {
            libs.push(p.clone());
        }
        // depth two
        if let Ok(subs) = fs::read_dir(&p) {
            for s in subs.flatten() {
                let sp = s.path();
                if sp.is_dir() && sp.join("steamapps").is_dir() && !libs.contains(&sp) {
                    libs.push(sp);
                }
            }
        }
    }
    libs
}

/// A valid SNAPTIC demo exe: large and ends with Godot's embedded PCK trailer magic.
pub fn verify_snaptic_exe(path: &Path) -> bool {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    if !meta.is_file() || meta.len() < 100_000_000 {
        return false;
    }
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut tail = [0u8; 4];
    if f.seek(SeekFrom::End(-4)).is_err() {
        return false;
    }
    f.read_exact(&mut tail).is_ok() && &tail == b"GDPC"
}

fn game_from(exe: PathBuf, build_id: Option<String>, source: &str) -> GameInfo {
    GameInfo {
        exe_path: exe.to_string_lossy().to_string(),
        build_id,
        source: source.to_string(),
    }
}

/// Verify a user-picked exe path.
pub fn inspect_manual(path: &str) -> Option<GameInfo> {
    let p = PathBuf::from(path);
    if verify_snaptic_exe(&p) {
        // try to read the build id from a sibling manifest, if any
        let build = p
            .parent()
            .and_then(|d| fs::read_to_string(d.join("steamapps").join(APP_MANIFEST)).ok())
            .and_then(|t| acf_get(&t, "buildid"));
        Some(game_from(p, build, "manual"))
    } else {
        None
    }
}

/// Auto-detect: scan Steam libraries for the SNAPTIC demo.
/// Handles both the standard `steamapps/common/<installdir>` layout and
/// "portable" layouts where the exe sits in the library root (like this machine).
pub fn find_game() -> Option<GameInfo> {
    for lib in steam_libraries() {
        let manifest = lib.join("steamapps").join(APP_MANIFEST);
        if let Ok(text) = fs::read_to_string(&manifest) {
            let build = acf_get(&text, "buildid");
            // Standard layout
            if let Some(dir) = acf_get(&text, "installdir") {
                let exe = lib.join("steamapps/common").join(&dir).join(GAME_EXE);
                if verify_snaptic_exe(&exe) {
                    return Some(game_from(exe, build, "steam"));
                }
            }
            // Portable layout: exe at the library root
            let exe = lib.join(GAME_EXE);
            if verify_snaptic_exe(&exe) {
                return Some(game_from(exe, build, "steam-portable"));
            }
        }
    }
    // Last resort: cwd (running from inside the game folder)
    let exe = std::env::current_dir().unwrap_or_default().join(GAME_EXE);
    if verify_snaptic_exe(&exe) {
        return Some(game_from(exe, None, "steam-portable"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acf_parses_keys() {
        let acf = "\"appid\"\t\t\"5273300\"\n\t\"installdir\"\t\t\"SNAPTIC Demo\"\n\t\"buildid\"\t\t\"26094718\"";
        assert_eq!(acf_get(acf, "appid").as_deref(), Some("5273300"));
        assert_eq!(acf_get(acf, "installdir").as_deref(), Some("SNAPTIC Demo"));
        assert_eq!(acf_get(acf, "buildid").as_deref(), Some("26094718"));
        assert_eq!(acf_get(acf, "missing"), None);
    }

    #[test]
    fn vdf_paths_found() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/mnt/games\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"/home/cohen/games\"\n\t}\n}";
        assert_eq!(vdf_paths(vdf), vec!["/mnt/games", "/home/cohen/games"]);
    }

    /// This machine's install must be auto-detected.
    #[test]
    fn finds_local_install() {
        let g = find_game().expect("SNAPTIC demo should be detected on this machine");
        assert!(verify_snaptic_exe(Path::new(&g.exe_path)));
        assert_eq!(g.build_id.as_deref(), Some("26094718"));
        eprintln!("detected: {g:?}");
    }
}
