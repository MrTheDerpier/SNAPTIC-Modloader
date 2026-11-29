# AGENTS.md — for AI agents working on the SNAPTIC Modloader

## What this is

A Tauri 2 + Rust desktop launcher ("Modrinth for SNAPTIC") for the SNAPTIC demo
(Steam app 5273300, Godot 4.7.1, Windows-only self-contained exe with an
AES-encrypted PCK embedded inside). It finds the game, decompiles it into its own
data folder, installs GDPatch mods from a manifest repo, and launches vanilla or
modded — with a hard guarantee that the game folder returns to pristine state.

## Ground rules — do not break these

1. **Never commit or push `data/`** — it contains the decompiled game (the game's
   IP). Same for `tools/bin/` (large RE binaries; fetched by `tools/fetch-tools.sh`).
   Both are gitignored; keep them that way.
2. **Never write into the game install folder** except GDPatch staging
   (`winmm.dll` + `GDPatch/mods/`), which must always be fully removable
   (`restore_vanilla`).
3. **Vanilla launch touches zero game files.** Preserve this guarantee.
4. **Every mod zip is sha256-verified** against the repo manifest before install.
   No hash → no install.
5. Editing the recovered game project? Use **Godot 4.7.1** — the exact engine the
   demo ships. Don't bump versions speculatively.

## Layout

```
core/            snaptic-core — the headless engine (no GUI deps, fully testable)
  detect.rs        Steam detection: libraryfolders.vdf + home scan (portable layouts)
  decomp.rs        gore extract → GDRE recover pipeline, streams output lines
  repo.rs          mod repo client (schema 1); http(s) and file:// sources
  mods.rs          install (sha256 gate → unzip → staging), enable/disable, remove
  launch.rs        vanilla/modded launch; runner = system wine OR any Proton (GE included)
  toolsdl.rs       self-provisioning: downloads gore/GDRE/GDPatch loader on first boot
src-tauri/       Tauri 2 shell — commands wrap core; threads emit events
                  capabilities/default.json grants window + dialog permissions (REQUIRED)
src/             static frontend — NO Node anywhere. Direct port of the game's chrome
tools/bin/       dev-only (gitignored); release builds self-download into data/tools
data/            gitignored launcher state: project/, raw/, gdpatch/, config.json
```

## Build & test

```sh
sh tools/fetch-tools.sh                      # first clone: populate tools/bin
cargo test -p snaptic-core                   # unit tests (detection, repo, formats)
cargo run -p snaptic-core --example smoke    # end-to-end headless pipeline check
cargo run -p snaptic-modloader               # the GUI (needs webkit2gtk on Linux)
cargo tauri build                            # bundles (needs: cargo install tauri-cli)
```

Linux GUI deps: `libwebkit2gtk-4.1-dev build-essential pkg-config libxdo-dev
libssl-dev libayatana-appindicator3-dev librsvg2-dev`.

## Conventions

- Keep `core` GUI-free; all Tauri code stays in `src-tauri`.
- **Tauri v2 permissions**: window actions (minimize/maximize/close/startDragging)
  and the file dialog only work if granted in `src-tauri/capabilities/default.json`
  (`core:window:allow-*`, `dialog:allow-open`). Without them the JS calls are
  silently denied — v0.1.1 shipped with dead window buttons because of exactly this.
- Frontend is plain HTML/CSS/JS on `window.__TAURI__` globals (`withGlobalTauri`).
  No bundler, no npm — keep it that way.
- Long-running work goes on `std::thread` and reports progress by emitting
  events (`decompile-log`, `decompile-done`, `modlog`, `mod-installed`,
  `tools-log`, `launch-log`, `launch-done`); commands return quickly.
  **`launch-log` streams the game's own console** (piped stdout/stderr under
  Wine/Proton) — GDPatch and mod `[anon_color]` prints/errors land in the
  launcher's Output window live. Keep that pipe; it is the only way users can
  see why a mod didn't load.
- The launcher ships with the GitHub raw `index.json` of
  MrTheDerpier/SNAPTIC-modloader-mods as its **default repo** (see
  `paths::DEFAULT_REPO_URL`); debug builds prefer a local checkout.
- UI errors surface as `warn` banners via `get_status`; Rust errors are
  `Result<_, String>` with user-readable messages.

## Visual design — direct port of the game's chrome

The UI is a faithful port of the in-game window system, built from the
decompiled project (kept in `data/project`, do not commit its assets wholesale —
the chrome set below is the sanctioned extract):

- `features/windows/_shared/window_control.tscn` — window anatomy. **Decoding
  the textures proved the "borders" are four corner ornaments only**
  (`window_border_outer.png` has a fully transparent middle; the 512×512
  `window_mockup.png` is transparent except corner marks), and v0.1.3's field
  test confirmed the composition: the window is a **TRANSPARENT ~17px rim**
  (the title bar floats over the scene — no background strip), the navy
  **#3A3A5D** is the **inset content slab** (16px sides / 28px top), and the
  in-game shadow panel is `visible=false` — we ship a hard +8/+8 shadow on
  the slab anyway (user preference). Render corners as four positioned
  background images over TRANSPARENT window backgrounds — **never
  `border-image`** (degenerate slices render as opaque blocks) and never
  paint the whole window with one fill. **No text outlines** (removed on
  request). Title bar: 28px, icon + white Arimo title, image buttons hugging
  the top edge (Min 20×18, Max 16×18, X 43×18). Inner frame =
  `window_border_inner.png` glyphs at the slab corners.
- `ui/windows_screen/windows_screen.tscn` — 48px taskbar, translucent
  `menu_button.png` strip @ 49% alpha (cropped to `taskbar_strip.png`),
  right-aligned 48×48 icon buttons with corner ornaments + dim-on-hover
- `ui/_shared/themes/window_theme.tres` — Arimo font, periwinkle `#9696FF`
  text with 1px `#D8D8D8` outline, content panels `#282828`

Chrome assets live in `src/assets/chrome/`; change them only to track a new
game build's art.

## Mod repo contract

Manifest: `index.json`, schema 1 — see `../SNAPTIC-modloader-mods/README.md`.
Mod zip = one top-level folder named = mod id (snake_case, permanent), containing
a GDPatch mod: `gdpatch_mod.toml` (required), optional `patcher.lua` and
`data/` or `data.pck`. Mods pin to game builds (demo: `26094718`).

## Release

Pushing a tag (`v*`) triggers `.github/workflows/release.yml` — a 3-OS matrix
(ubuntu-22.04, windows-latest, macos-latest) that attaches AppImage/deb/rpm,
NSIS setup `.exe`, and a universal `.dmg` to the GitHub release. **Never tag
until `cargo tauri build` passes locally — bundling is a separate step from
`cargo build`** (v0.1.0 failed on all three bundlers over icons even though
the Rust build was green: Windows `tauri-build` requires `icons/icon.ico`,
macOS needs `icons/icon.icns`; keep the full icon set in `src-tauri/icons/`
in sync). Bundles land in the **workspace-root `target/`**, not `src-tauri/target`.
**Bump `version` in `src-tauri/tauri.conf.json` before tagging** — installer
filenames come from the config, not the tag (v0.1.1 shipped artifacts labeled
0.1.0 until the assets were renamed by hand).

## SNAPTIC facts (verified against the real demo)

- Steam app 5273300, current build **26094718** (Patch #1, Oct 21 2026).
- `snaptic.exe` = PE32+ x86-64, Godot **4.7.1**, embedded PCK format **v4**
  at offset 78,019,072, directory **encrypted** (AES-256-CFB, 7,844 files).
  The PCK trailer magic `GDPC` sits in the last 4 bytes of the exe — that's
  how detection verifies a candidate.
- The encryption key is embedded in the exe; gore recovers it automatically
  in <1s. KeyDot false-positives on this game — use gore.
- `theora_mosh.dll` = dev's private Windows-only GDExtension (datamosh effect).
  The recovered project runs on Linux without it; the DLL loads under Wine.
- Tooling: gore (github.com/figurophobia/gore, MIT) · GDRE Tools
  (github.com/GDRETools/gdsdecomp) · GDPatch loader (gdpatch.dev; on Wine set
  `WINEDLLOVERRIDES="winmm=n,b"`).
- When modding the recovered project in `data/project`: GDPatch's Lua patcher
  targets the compiled `.gdc` scripts; decompiled `.gd` there is reference
  material, not 1:1 with runtime patch output (formatting may differ).
