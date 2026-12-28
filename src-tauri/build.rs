//! Generates Tauri build data.

use std::path::Path;
use std::{env, fs, io};

/// Puts the description of the actions for Shortcuts where `tauri.conf.json` expects it.
fn shortcuts(to: &Path) -> io::Result<()> {
    println!("cargo::rerun-if-env-changed=DEP_FERRETINTENTS_SHORTCUTS");
    let to = to.join("Metadata.appintents");
    fs::create_dir_all(&to)?;
    let from = env::var_os("DEP_FERRETINTENTS_SHORTCUTS")
        .map(|d| Path::new(&d).join("Metadata.appintents"));
    for name in ["extract.actionsdata", "version.json"] {
        match &from {
            Some(from) => fs::write(to.join(name), fs::read(from.join(name))?)?,
            None if to.join(name).exists() => fs::remove_file(to.join(name))?,
            None => {}
        }
    }
    Ok(())
}

fn main() {
    // Tauri needs the folder to exist; `cargo test` and `clippy` run before the interface is built.
    if let Err(e) = std::fs::create_dir_all("../ui/dist") {
        println!("cargo::warning=ui/dist could not be created: {e}");
    }
    if let Err(e) = shortcuts(Path::new("gen/shortcuts")) {
        println!("cargo::warning=Apple Shortcuts are left out: {e}");
    }
    tauri_build::build();
}
