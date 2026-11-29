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

### Bazzite / Steam Deck / other immutable distros

- Use the **AppImage** from Releases (the `.deb` is Debian-only; the `.rpm`
  exists but layering it via `rpm-ostree` requires a reboot).
- If the AppImage won't start, the host is missing webkit2gtk — fix once with:
  `rpm-ostree install webkit2gtk4.1` then reboot, or run it inside a
  Distrobox (`distrobox create` → `distrobox enter` → run from there).
- Game not launching modded? If there's no `wine` in PATH (Proton-only setups),
  launch via Steam instead with launch options:
  `WINEDLLOVERRIDES="winmm=n,b" %command%`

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
- [x] Frontend Y2K desktop shell
- [ ] GUI compile — blocked on `libwebkit2gtk-4.1-dev` (needs sudo apt)
- [ ] Launch under Wine (wine not installed on this machine yet)
- [ ] Bundlers: NSIS / deb / AppImage (M5)
