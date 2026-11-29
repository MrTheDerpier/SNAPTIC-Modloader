//! Headless smoke test: exercises the whole core pipeline without the GUI
//! and without writing anything into the game folder.
//!
//! Run: cargo run -p snaptic-core --example smoke

use snaptic_core as core;

fn main() {
    println!("== SNAPTIC Modloader smoke test ==");
    println!("data dir : {}", core::paths::data_dir().display());
    println!("tools dir: {}", core::paths::tools_dir().display());

    // 1. detect the game
    let Some(g) = core::detect::find_game() else {
        println!("[FAIL] game not found");
        std::process::exit(1);
    };
    println!("[ok] game   : {} (build {:?}, via {})", g.exe_path, g.build_id, g.source);
    assert!(core::detect::verify_snaptic_exe(std::path::Path::new(&g.exe_path)));

    // 2. fetch the mod repo
    let cfg = core::paths::load_config();
    let url = core::paths::effective_repo_url(&cfg);
    let index = core::repo::fetch_index(&url).expect("repo fetch failed");
    println!("[ok] repo   : {} ({} mod(s))", url, index.mods.len());

    // 3. install the sanity-check mod
    let entry = index
        .mods
        .iter()
        .find(|m| m.id == "snaptic_modloader_hello")
        .expect("hello mod missing from index");
    let inst = core::mods::install(&url, entry).expect("install failed");
    println!("[ok] install: {} v{} (enabled={})", inst.id, inst.version, inst.enabled);

    // 4. toggle enable/disable
    core::mods::set_enabled(&inst.id, false).expect("disable failed");
    let installed = core::mods::list_installed();
    let off = installed.iter().find(|m| m.id == inst.id).expect("registry lost the mod");
    assert!(!off.enabled);
    core::mods::set_enabled(&inst.id, true).expect("enable failed");
    println!("[ok] toggle : enable/disable round-trip works");

    // 5. decompile state
    println!(
        "[ok] project: decompiled copy present = {}",
        core::paths::is_decompiled()
    );

    // 6. tools
    let tools = core::toolsdl::status();
    println!(
        "[ok] tools  : gore={} gdre={} gdpatch_loader={} ({})",
        tools.gore, tools.gdre, tools.gdpatch, tools.tools_dir
    );

    // 7. runner (wine / proton / direct)
    match core::launch::find_runner() {
        Some(r) => println!("[ok] runner : {} ({})", r.name, r.kind),
        None => println!("[..] runner : none found (wine/proton absent)"),
    }

    println!("== all green ==");
}
