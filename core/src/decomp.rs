//! The decompile pipeline: gore (extract + key recovery) → GDRE Tools (project recovery).

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct DecompReport {
    pub project_dir: String,
    pub raw_dir: String,
    pub key: Option<String>,
    pub files: Option<u64>,
}

fn gore_bin() -> PathBuf {
    super::paths::tools_dir().join("gore")
}
fn gdre_bin() -> PathBuf {
    super::paths::tools_dir().join("gdre_tools.x86_64")
}

pub fn tools_status() -> (bool, bool) {
    (gore_bin().is_file(), gdre_bin().is_file())
}

/// Run a command, streaming every output line to `on_line`.
fn run_streaming(mut cmd: Command, mut on_line: impl FnMut(&str)) -> Result<(), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("failed to spawn {:?}: {e}", cmd.get_program()))?;

    let out = child.stdout.take().map(BufReader::new);
    let err = child.stderr.take();

    // drain stderr on a thread so the pipe never blocks
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let err_thread = if let Some(mut err) = err {
        let tx = tx.clone();
        Some(std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            for line in String::from_utf8_lossy(&buf).lines() {
                let _ = tx.send(line.to_string());
            }
        }))
    } else {
        None
    };
    drop(tx); // our clone of the sender is done; thread's clone keeps it alive

    if let Some(out) = out {
        for line in out.lines() {
            match line {
                Ok(l) => on_line(&l),
                Err(_) => break,
            }
        }
    }

    if let Some(t) = err_thread {
        let _ = t.join();
    }
    while let Ok(l) = rx.recv() {
        on_line(&l);
    }

    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("command exited with {status}"))
    }
}

/// Full decompilation of the game into the launcher's data folder.
/// `on_line` receives progress lines for the UI to display.
pub fn decompile<F>(exe: &str, mut on_line: F) -> Result<DecompReport, String>
where
    F: FnMut(&str),
{
    let data = super::paths::data_dir();
    let raw = data.join("raw");
    let project = data.join("project");

    if !gore_bin().is_file() {
        return Err("gore binary missing from tools/bin".into());
    }
    if !gdre_bin().is_file() {
        return Err("GDRE Tools missing from tools/bin".into());
    }
    std::fs::create_dir_all(&raw).map_err(|e| e.to_string())?;

    let mut key: Option<String> = None;
    let mut files: Option<u64> = None;
    {
        let mut capture = |l: &str| {
            // gore lines look like:  "key              eb74e928..." / "files   7844"
            if l.starts_with("key") {
                if let Some(v) = l.split_whitespace().nth(1) {
                    if v.len() == 64 {
                        key = Some(v.to_string());
                    }
                }
            } else if l.starts_with("files") {
                if let Some(v) = l.split_whitespace().nth(1) {
                    if let Ok(n) = v.parse() {
                        files = Some(n);
                    }
                }
            }
            on_line(l);
        };

        // Step 1: extract + decrypt (gore auto-recovers the key).
        let mut extract_cmd = Command::new(gore_bin());
        extract_cmd.arg("extract").arg(exe).arg("-o").arg(&raw);
        run_streaming(extract_cmd, &mut capture)?;

        // Step 2: project recovery via GDRE.
        let mut recover_cmd = Command::new(gore_bin());
        recover_cmd
            .arg("recover")
            .arg(&raw)
            .arg("-o")
            .arg(&project)
            .env("GORE_GDRE", gdre_bin());
        run_streaming(recover_cmd, &mut capture)?;
    }

    if !project.join("project.godot").exists() {
        return Err("recovery finished but project.godot was not produced".into());
    }

    Ok(DecompReport {
        project_dir: project.to_string_lossy().to_string(),
        raw_dir: raw.to_string_lossy().to_string(),
        key,
        files,
    })
}

#[allow(dead_code)]
pub fn info(exe: &str) -> Result<String, String> {
    let out = Command::new(gore_bin())
        .arg("info")
        .arg(exe)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}
