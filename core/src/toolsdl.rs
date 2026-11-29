//! Self-provisioning: download the RE/mod-loader tools the launcher needs
//! (gore, GDRE Tools via `gore setup`, gdpatch_loader.dll) into tools_dir.
//! Nothing is committed with release builds — the app installs its own tooling
//! the first time it runs.

use std::fs;
use std::path::Path;

use crate::paths;

/// What the launcher currently has on disk.
#[derive(Debug, Clone, serde::Serialize, Default)]
pub struct ToolsStatus {
    pub gore: bool,
    pub gdre: bool,
    pub gdpatch: bool,
    pub tools_dir: String,
}

pub fn status() -> ToolsStatus {
    let (gore, gdre) = crate::decomp::tools_status();
    ToolsStatus {
        gore,
        gdre,
        gdpatch: paths::tools_dir().join("gdpatch_loader.dll").is_file(),
        tools_dir: paths::tools_dir().to_string_lossy().to_string(),
    }
}

fn download(src: &str, dest: &Path, on_line: &mut dyn FnMut(&str)) -> Result<(), String> {
    on_line(&format!("downloading {src} …"));
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(src)
        .send()
        .map_err(|e| format!("download failed: {e}"))?;
    let resp = resp.error_for_status().map_err(|e| format!("server responded: {e}"))?;
    let bytes = resp
        .bytes()
        .map_err(|e| e.to_string())?
        .to_vec();
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(dest, &bytes).map_err(|e| e.to_string())?;
    on_line(&format!("saved {} ({} KiB)", dest.display(), bytes.len() / 1024));
    Ok(())
}

fn extract_zip(src: &Path, dest: &Path, on_line: &mut dyn FnMut(&str)) -> Result<(), String> {
    let f = fs::File::open(src).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("bad zip: {e}"))?;
    zip.extract(dest).map_err(|e| e.to_string())?;
    on_line(&format!("extracted {} → {}", src.display(), dest.display()));
    Ok(())
}

fn extract_targz(src: &Path, dest: &Path, on_line: &mut dyn FnMut(&str)) -> Result<(), String> {
    use flate2::read::GzDecoder;
    on_line(&format!("extracting {} …", src.display()));
    let f = fs::File::open(src).map_err(|e| e.to_string())?;
    let gz = GzDecoder::new(f);
    let mut archive = tar::Archive::new(gz);
    archive.unpack(dest).map_err(|e| format!("tar extract: {e}"))?;
    Ok(())
}

fn gore_asset_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows-x86_64.zip"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macos-arm64.tar.gz"
        } else {
            "macos-x86_64.tar.gz"
        }
    } else {
        "linux-x86_64.tar.gz"
    }
}

fn copy_gdre_into_tools(on_line: &mut dyn FnMut(&str)) -> Result<(), String> {
    // `gore setup` installs GDRE Tools to ~/.local/share/gore and keeps its
    // companion .pck/.so next to it — mirror fetch-tools.sh.
    let src_dir = dirs::home_dir()
        .map(|h| h.join(".local/share/gore"))
        .ok_or("cannot resolve home dir")?;
    let dst = paths::tools_dir();
    for name in [
        "gdre_tools.x86_64",
        "gdre_tools.pck",
        "libGodotMonoDecompNativeAOT.so",
    ] {
        let from = src_dir.join(name);
        if from.is_file() {
            fs::copy(&from, dst.join(name)).map_err(|e| format!("copying {name}: {e}"))?;
        }
    }
    if !dst.join("gdre_tools.x86_64").is_file() {
        return Err("GDRE Tools not found after gore setup".into());
    }
    on_line("GDRE Tools installed");
    Ok(())
}

/// Ensure every tool is present, downloading what is missing.
/// `on_line` receives progress text for the UI.
pub fn ensure_tools(mut on_line: impl FnMut(&str)) -> Result<ToolsStatus, String> {
    let tools = paths::tools_dir();
    fs::create_dir_all(&tools).map_err(|e| e.to_string())?;
    let tmp = paths::data_dir().join("downloads");
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;

    let st = status();

    if !st.gore {
        let asset = gore_asset_name();
        let url = format!("https://github.com/figurophobia/gore/releases/latest/download/{asset}");
        let archive = tmp.join(asset);
        download(&url, &archive, &mut on_line)?;
        if asset.ends_with(".zip") {
            extract_zip(&archive, &tools, &mut on_line)?;
        } else {
            extract_targz(&archive, &tools, &mut on_line)?;
        }
        let gore = tools.join("gore");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if gore.is_file() {
                fs::set_permissions(&gore, fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
        }
        let _ = gore;
        if !gore.is_file() {
            return Err("gore did not land in tools dir after extraction".into());
        }
    } else {
        on_line("gore already present");
    }

    if !st.gdre {
        // gore setup downloads GDRE Tools itself and tells us where it put them
        let gore = tools.join("gore");
        let out = std::process::Command::new(&gore)
            .arg("setup")
            .output()
            .map_err(|e| format!("running gore setup: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            on_line(line);
        }
        if !out.status.success() {
            return Err(format!("gore setup failed: {}", String::from_utf8_lossy(&out.stderr)));
        }
        copy_gdre_into_tools(&mut on_line)?;
    } else {
        on_line("GDRE Tools already present");
    }

    if !st.gdpatch {
        let url = "https://github.com/GDPatch/GDPatch/releases/latest/download/gdpatch_loader.dll";
        let dest = tools.join("gdpatch_loader.dll");
        download(url, &dest, &mut on_line)?;
    } else {
        on_line("gdpatch_loader.dll already present");
    }

    on_line("all tools ready");
    Ok(status())
}
