//! Compiles the actions for Apple's Shortcuts app. App Intents exist only in Swift.
//!
//! macOS finds the actions through a description next to the app. Only the full Xcode can
//! write it, so a build with just the Command Line Tools works but has no Shortcuts.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const SOURCE: &str = "swift/Intents.swift";
const MODULE: &str = "FerretIntents";
const MACOS: &str = "14.0";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    println!("cargo::rerun-if-changed={SOURCE}");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=DEVELOPER_DIR");
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let source = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join(SOURCE);
    let arch = match env::var("CARGO_CFG_TARGET_ARCH")?.as_str() {
        "aarch64" => "arm64".to_owned(),
        other => other.to_owned(),
    };
    let target = format!("{arch}-apple-macos{MACOS}");
    let sdk = run("xcrun", &["--sdk", "macosx", "--show-sdk-path"])?;
    let swiftc = PathBuf::from(run("xcrun", &["-f", "swiftc"])?);

    let protocols = out.join("protocols.json");
    fs::write(
        &protocols,
        r#"["AppIntent","AppEntity","AppEnum","AppShortcutsProvider"]"#,
    )?;
    let values = out.join("Intents.swiftconstvalues");
    let library = out.join(format!("lib{MODULE}.a"));
    let mut swift = Command::new(&swiftc);
    swift
        .args(["-swift-version", "5", "-O", "-wmo", "-parse-as-library"])
        .args(["-emit-library", "-static", "-module-name", MODULE])
        .args(["-target", &target, "-sdk", &sdk])
        .arg("-module-cache-path")
        .arg(out.join("modules"))
        .args(["-Xfrontend", "-const-gather-protocols-file", "-Xfrontend"])
        .arg(&protocols)
        .arg("-emit-const-values-path")
        .arg(&values)
        .arg("-o")
        .arg(&library)
        .arg(&source);
    finish(&mut swift)?;

    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static={MODULE}");
    // The Swift libraries are part of macOS; the linker needs these to find them.
    println!("cargo::rustc-link-search=native={sdk}/usr/lib/swift");
    if let Some(usr) = swiftc.parent().and_then(Path::parent) {
        let compatibility = usr.join("lib/swift/macosx");
        println!(
            "cargo::rustc-link-search=native={}",
            compatibility.display()
        );
    }

    match describe(&out, &source, &values, &sdk, &target) {
        Ok(folder) => println!("cargo::metadata=shortcuts={}", folder.display()),
        Err(e) => println!("cargo::warning=Built without Apple Shortcuts, which need Xcode: {e}"),
    }
    Ok(())
}

/// Writes `Metadata.appintents` and returns the folder that holds it.
fn describe(out: &Path, source: &Path, values: &Path, sdk: &str, target: &str) -> Result<PathBuf> {
    let tool = PathBuf::from(run("xcrun", &["-f", "appintentsmetadataprocessor"])?);
    let toolchain = tool
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "xctoolchain"))
        .ok_or("the Xcode toolchain was not found")?;
    let version = run("xcodebuild", &["-version"])?;
    let build = version.split_whitespace().last().unwrap_or_default();
    let list = |name: &str, path: &Path| -> Result<PathBuf> {
        let file = out.join(name);
        fs::write(&file, path.to_string_lossy().as_bytes())?;
        Ok(file)
    };
    let folder = out.join("shortcuts");
    let mut describe = Command::new(&tool);
    describe
        .arg("--output")
        .arg(&folder)
        .arg("--toolchain-dir")
        .arg(toolchain)
        .args(["--module-name", MODULE, "--sdk-root", sdk])
        .args(["--xcode-version", build, "--platform-family", "macOS"])
        .args(["--deployment-target", MACOS, "--target-triple", target])
        .arg("--source-file-list")
        .arg(list("sources.list", source)?)
        .arg("--swift-const-vals-list")
        .arg(list("values.list", values)?)
        .arg("--force");
    finish(&mut describe)?;
    if folder
        .join("Metadata.appintents/extract.actionsdata")
        .exists()
    {
        Ok(folder)
    } else {
        Err("no description was written".into())
    }
}

fn run(program: &str, args: &[&str]) -> Result<String> {
    finish(Command::new(program).args(args))
}

fn finish(command: &mut Command) -> Result<String> {
    let done = command.output()?;
    if done.status.success() {
        return Ok(String::from_utf8(done.stdout)?.trim().to_owned());
    }
    let why = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    Err(format!("{}: {why}", command.get_program().to_string_lossy()).into())
}
