//! snaptic-core — headless engine for the SNAPTIC Modloader.
//!
//! Everything the launcher does that isn't UI: finding the game,
//! decompiling it, reading the mod repo manifest, installing mods,
//! and launching the game (vanilla or modded via GDPatch).

pub mod detect;
pub mod decomp;
pub mod launch;
pub mod mods;
pub mod paths;
pub mod repo;
pub mod toolsdl;

pub use detect::GameInfo;
