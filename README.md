# SNAPTIC Modloader

A Modrinth-style desktop launcher for **SNAPTIC** (demo: Steam app 5273300, Godot 4.7.1).
It finds the game, decompiles it into its own data folder, installs mods from a
manifest-based repo, and launches vanilla or GDPatch-modded — without ever leaving
permanent changes in the game folder.

```
SNAPTIC-Modloader/
├── core/          headless engine (detect, decomp, repo, mods, launch) — no GUI deps
│   └── examples/smoke.rs   end-to-end smoke test
├── src-tauri/     Tauri 2 shell (Rust) — the GUI wrapper
├── src/            static web frontend (Y2K desktop shell, no Node needed)
│   └── assets/     background.jpg, taskbar_logo.jpg (supplied)
├── tools/bin/      gore, GDRE Tools, gdpatch_loader.dll (bundled RE/mod-loader tooling)
└── data/           launcher-owned state (NEVER inside the game folder)
    ├── project/    decompiled game (full Godot project, Godot 4.7.1)
    ├── raw/        raw extracted pack (created on decompile)
    ├── gdpatch/    mod staging: mods/ + mods-disabled/
    └── config.json
```

## Guarantees

- **Vanilla launch** — zero files touched in the game install.
- **Modded launch** — `winmm.dll` (GDPatch) + `GDPatch/mods/` are staged at launch
  and removed when the game exits. A staging manifest tracks exactly what we created;
  "Restore vanilla" removes it at any time. We never overwrite a `winmm.dll` we didn't stage.
- **Decompile** — runs gore (key recovery + extract) and GDRE (project recovery) into
  `data/project/`. Nothing is written to the game folder.
- **Mods** — every zip is sha256-verified against the repo manifest before install.

## Running (dev)

First clone: run `sh tools/fetch-tools.sh` once to populate `tools/bin/`
(gore, GDRE Tools, gdpatch_loader.dll — binaries are not committed).

### Windows

- Download `SNAPTIC-Modloader_<version>_x64-setup.exe` from Releases and run it.
- Needs WebView2 — preinstalled on Windows 10/11; if it's missing, the installer
  downloads it automatically. 64-bit Windows 10+ recommended.

### macOS

- Download the `.dmg`, drag **SNAPTIC Modloader** into Applications.
- **First launch:** the build is unsigned (no Apple Developer ID), so Gatekeeper
  will complain — right-click the app → **Open** → Open. Or clear the quarantine
  flag once: `xattr -d com.apple.quarantine /Applications/SNAPTIC-Modloader.app`.
- **Apple Silicon only in v0.1.0**; universal (Intel + Apple Silicon) builds
  ship from the next release.

### Linux distro cheat sheet

The only host dependency is `webkit2gtk-4.1` (+ GTK3, present everywhere). Pick your flavor:

| Distro family | Best artifact | If it won't start (install webkit) |
|---|---|---|
| **Debian / Ubuntu / Mint / pop!_OS** | `.deb` or AppImage | `sudo apt install libwebkit2gtk-4.1-0` |
| **Arch / CachyOS / EndeavourOS / Manjaro** | AppImage | `sudo pacman -S webkit2gtk-4.1` — AppImages also need `sudo pacman -S fuse2` (not preinstalled on Arch proper) |
| **Fedora / Nobara** (mutable) | `.rpm`: `sudo dnf install ./SNAPTIC-Modloader_*.rpm` | `sudo dnf install webkit2gtk4.1` |
| **Bazzite / Steam Deck / atomic immutable** | **AppImage** | `rpm-ostree install webkit2gtk4.1` + reboot, or run it in a Distrobox |
| **NixOS** | AppImage | `nix-shell -p appimage-run`, then `appimage-run ./SNAPTIC-Modloader_*.AppImage` |
| **openSUSE** | `.rpm` or AppImage | `zypper search webkit2gtk` → install the 4.1 package |

The raw Linux binary in the release is the universal fallback everywhere — put it
anywhere, make it executable, run it (same webkit requirement applies).

Proton-only setups (Steam Deck gaming mode, no `wine` in PATH): the launcher's
modded-launch will tell you to use Steam instead — set the game's launch options
to `WINEDLLOVERRIDES="winmm=n,b" %command%`. Vanilla launch works everywhere.

Needs the Rust toolchain (`rustup`) and, on Linux, the Tauri system deps:

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential pkg-config libxdo-dev \
     libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Then:

```sh
cargo run -p snaptic-modloader            # the GUI
cargo test -p snaptic-core               # core test suite
cargo run -p snaptic-core --example smoke # headless pipeline check
```

First boot: the launcher auto-detects the game (Steam libraries via
`libraryfolders.vdf` + a home-folder scan for portable layouts). If that fails,
the boot screen offers a manual file picker.

## Mod repo

Point the Mods window at any static host serving an `index.json`.
Local default: `../SNAPTIC-modloader-mods` (see its README for the format contract).
The bundled `snaptic_modloader_hello` mod is a pipeline sanity check.

## Status

- [x] Core pipeline (detect/decompile/repo/install/launch) — built and tested
- [x] Frontend — **direct port of the in-game window chrome** (game assets + Arimo)
- [x] GUI compiles (Linux verified end-to-end)
- [x] Bundlers: AppImage/deb/rpm (Linux), NSIS setup (Windows), universal dmg (macOS) via CI
- [x] Self-provisioning tools (gore/GDRE/GDPatch download on first boot)
- [x] Runner detection: system wine → any Proton (GE-Proton) with a dedicated prefix
- [x] Tauri v2 capabilities: window controls + drag + file picker granted
- [ ] Launch under Wine/Proton — testing on the Bazzite machine
- [ ] Auto-updater, profiles UI (M4+ polish)
