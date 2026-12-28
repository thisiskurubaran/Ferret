//! The sandbox holds against misbehaving plugins.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::store::Store;
use ferret_plugins::{HostServices, PluginError, PluginManager};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Services;
impl HostServices for Services {
    fn search(&self, query: &str, _: usize) -> ferret_core::Result<Vec<PathBuf>> {
        Ok(vec![format!("/found/{query}").into()])
    }
    fn clipboard_text(&self) -> Option<String> {
        Some("secret".into())
    }
}

fn manager(dir: &Path) -> PluginManager {
    PluginManager::new(
        dir.join("plugins"),
        dir.canonicalize().unwrap(),
        Arc::new(Store::in_memory().unwrap()),
        Arc::new(Services),
    )
    .unwrap()
}

/// A plugin whose `ferret_run` is `body`. Memory is handed out from 4096 upwards.
fn plugin(dir: &Path, body: &str, permissions: &str) -> PathBuf {
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    let wat = format!(
        r#"(module
          (import "ferret" "call" (func $call (param i32 i32) (result i64)))
          (memory (export "memory") 1)
          (global $next (mut i32) (i32.const 4096))
          (func (export "ferret_alloc") (param $n i32) (result i32)
            (local $p i32)
            (local.set $p (global.get $next))
            (global.set $next (i32.add (global.get $next) (local.get $n)))
            (local.get $p))
          {body})"#
    );
    fs::write(src.join("plugin.wasm"), wat::parse_str(wat).unwrap()).unwrap();
    fs::write(
        src.join("plugin.toml"),
        format!("id='org.test.x'\nname='X'\nversion='1'\napi=1\ndescription='d'\n[[command]]\nname='go'\ntitle='Go'\nkeyword='go'\n{permissions}"),
    )
    .unwrap();
    src
}

/// Calls the host with `request` and shows the raw answer as a title.
fn asks(request: &str) -> String {
    // The answer JSON is embedded in a string, so only its quotes matter; instead the
    // plugin returns fixed output chosen by the third byte: {"ok" or {"error".
    let r = request.replace('"', "\\22");
    let ok = r#"{\22items\22:[{\22title\22:\22allowed\22}]}"#;
    let no = r#"{\22items\22:[{\22title\22:\22refused\22}]}"#;
    let len = |s: &str| s.replace("\\22", "\"").len();
    format!(
        r#"(data (i32.const 0) "{r}") (data (i32.const 1024) "{ok}") (data (i32.const 2048) "{no}")
        (func (export "ferret_run") (param i32 i32) (result i64)
          (local $a i64)
          (local.set $a (call $call (i32.const 0) (i32.const {})))
          (if (result i64) (i32.eq (i32.load8_u (i32.add (i32.wrap_i64 (i64.shr_u (local.get $a) (i64.const 32))) (i32.const 2))) (i32.const 111))
            (then (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const {})))
            (else (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const {})))))"#,
        len(&r),
        len(ok),
        len(no)
    )
}

fn outcome(dir: &Path, body: &str, permissions: &str) -> Result<String, PluginError> {
    let m = manager(dir);
    m.install(&plugin(dir, body, permissions))?;
    m.approve("org.test.x", true)?;
    Ok(m.run("org.test.x", "go", "")?.items[0].title.clone())
}

#[test]
fn nothing_is_allowed_without_permission() {
    for call in [
        r#"{"fn":"search","query":"a"}"#,
        r#"{"fn":"clipboard_text"}"#,
        r#"{"fn":"read_text","path":"/etc/hosts"}"#,
        r#"{"fn":"delete","path":"/"}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            outcome(dir.path(), &asks(call), "").unwrap(),
            "refused",
            "{call}"
        );
    }
}

#[test]
fn permissions_open_only_what_they_name() {
    let search = "[[permission]]\nkind='search'\nreason='r'\n";
    let files = "[[permission]]\nkind='read_files'\nfolders=['~/ok']\nreason='r'\n";
    for (call, permission, want) in [
        (r#"{"fn":"search","query":"a"}"#, search, "allowed"),
        (r#"{"fn":"clipboard_text"}"#, search, "refused"),
        (
            r#"{"fn":"read_text","path":"~/ok/a.txt"}"#,
            files,
            "allowed",
        ),
        (r#"{"fn":"list_folder","path":"~/ok"}"#, files, "allowed"),
        (
            r#"{"fn":"read_text","path":"~/private.txt"}"#,
            files,
            "refused",
        ),
        (
            r#"{"fn":"read_text","path":"~/ok/../private.txt"}"#,
            files,
            "refused",
        ),
        (r#"{"fn":"read_text","path":"~/ok/link"}"#, files, "refused"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("ok")).unwrap();
        fs::write(dir.path().join("ok/a.txt"), "a").unwrap();
        fs::write(dir.path().join("private.txt"), "p").unwrap();
        std::os::unix::fs::symlink(dir.path().join("private.txt"), dir.path().join("ok/link"))
            .unwrap();
        assert_eq!(
            outcome(dir.path(), &asks(call), permission).unwrap(),
            want,
            "{call}"
        );
    }
}

#[test]
fn approval_is_required_again_after_any_change() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let src = plugin(dir.path(), &asks(r#"{"fn":"x"}"#), "");
    m.install(&src).unwrap();
    assert!(matches!(
        m.run("org.test.x", "go", ""),
        Err(PluginError::NotApproved(_))
    ));
    m.approve("org.test.x", true).unwrap();
    assert!(m.run("org.test.x", "go", "").is_ok());
    let toml = fs::read_to_string(src.join("plugin.toml")).unwrap();
    fs::write(
        src.join("plugin.toml"),
        format!("{toml}[[permission]]\nkind='search'\nreason='more'\n"),
    )
    .unwrap();
    m.install(&src).unwrap();
    assert!(!m.list().unwrap()[0].approved);
    assert!(matches!(
        m.run("org.test.x", "go", ""),
        Err(PluginError::NotApproved(_))
    ));
    m.uninstall("org.test.x").unwrap();
    assert!(m.list().unwrap().is_empty());
    assert!(m.uninstall("../src").is_err() && src.exists());
}

#[test]
fn runaway_plugins_are_stopped() {
    let sig = "(func (export \"ferret_run\") (param i32 i32) (result i64)";
    let start = Instant::now();
    for (body, why) in [
        (
            format!("{sig} (loop (br 0)) (i64.const 0))"),
            "five seconds",
        ),
        (format!("{sig} (i64.const 0xFFFFFFFF00000010))"), "outside"),
        (format!("{sig} unreachable)"), "unreachable"),
        // Growing past the limit fails, which this plugin turns into a trap.
        (
            format!(
                "{sig} (if (i32.eq (memory.grow (i32.const 2000)) (i32.const -1)) (then unreachable)) (i64.const 0))"
            ),
            "unreachable",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let e = outcome(dir.path(), &body, "").unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn bad_manifests_are_rejected() {
    let base = "id='org.test.x'\nname='X'\nversion='1'\napi=1\ndescription='d'\n[[command]]\nname='go'\ntitle='Go'\nkeyword='go'\n";
    assert!(ferret_plugins::Manifest::parse(base).is_ok());
    for (from, to) in [
        ("org.test.x", "../evil"),
        ("api=1", "api=2"),
        ("api=1", "api=1\nwasm='../x.wasm'"),
        ("keyword='go'", "keyword='two words'"),
        (
            "keyword='go'",
            "keyword='go'\n[[permission]]\nkind='search'\nreason=''",
        ),
        (
            "keyword='go'",
            "keyword='go'\n[[permission]]\nkind='read_files'\nfolders=['/']\nreason='all'",
        ),
        (
            "keyword='go'",
            "keyword='go'\n[[permission]]\nkind='network'\nreason='x'",
        ),
    ] {
        assert!(
            ferret_plugins::Manifest::parse(&base.replace(from, to)).is_err(),
            "{to}"
        );
    }
}
