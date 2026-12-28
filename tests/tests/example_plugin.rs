//! The shipped example plugin works in the real sandbox.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::store::Store;
use ferret_plugins::{HostServices, PluginManager};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

struct NoServices;
impl HostServices for NoServices {
    fn search(&self, _: &str, _: usize) -> ferret_core::Result<Vec<PathBuf>> {
        panic!("the example does not ask to search")
    }
    fn clipboard_text(&self) -> Option<String> {
        panic!("the example does not ask for the clipboard")
    }
}

#[test]
fn example_plugin_builds_installs_and_runs() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/example");
    let build = Command::new(env!("CARGO"))
        .args(["build", "--release", "--target", "wasm32-unknown-unknown"])
        .current_dir(&source)
        .status()
        .unwrap();
    assert!(
        build.success(),
        "run `just setup` to install the WebAssembly target"
    );

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let package = home.join("package");
    fs::create_dir_all(&package).unwrap();
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::copy(source.join("plugin.toml"), package.join("plugin.toml")).unwrap();
    fs::copy(
        source.join("target/wasm32-unknown-unknown/release/ferret_example_plugin.wasm"),
        package.join("plugin.wasm"),
    )
    .unwrap();
    fs::write(home.join("Documents/essay.txt"), "one two three\nfour").unwrap();
    fs::write(home.join("private.txt"), "secret words").unwrap();

    let store = Arc::new(Store::in_memory().unwrap());
    let m = PluginManager::new(
        home.join("plugins"),
        home.clone(),
        store,
        Arc::new(NoServices),
    )
    .unwrap();
    let id = m.install(&package).unwrap().id;
    assert!(
        m.run(&id, "count", "a b").is_err(),
        "must not run before approval"
    );
    m.approve(&id, true).unwrap();

    let text = |command: &str, input: &str| {
        serde_json::to_string(&m.run(&id, command, input).unwrap()).unwrap()
    };
    assert!(
        text("count", "a b").contains("2 words"),
        "{}",
        text("count", "a b")
    );
    assert!(text("case", "Hello World").contains("HELLO WORLD"));
    let file = home.join("Documents/essay.txt");
    assert!(text("count", file.to_str().unwrap()).contains("4 words"));
    let outside = text("count", home.join("private.txt").to_str().unwrap());
    assert!(!outside.contains("secret"), "{outside}");
}
