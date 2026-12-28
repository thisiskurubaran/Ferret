//! Launch agents and daemons that are visible as files. Items added through newer
//! macOS APIs have no public list; the interface links to System Settings for them.

use serde::Serialize;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Something that starts by itself.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LoginItem {
    /// Label.
    pub label: String,
    /// Program that runs.
    pub program: String,
    /// Definition file.
    pub path: PathBuf,
    /// Runs for all users.
    pub system_wide: bool,
    /// Starts at login or boot, instead of on demand.
    pub at_load: bool,
    /// Turned off in its file.
    pub disabled: bool,
    /// The program no longer exists.
    pub missing_program: bool,
}

/// Lists agents in `home` and, for the real system, in `/Library`.
pub fn list(home: &Path, system: &Path) -> Vec<LoginItem> {
    let mut out = Vec::new();
    for (dir, system_wide) in [
        (home.join("Library/LaunchAgents"), false),
        (system.join("Library/LaunchAgents"), true),
        (system.join("Library/LaunchDaemons"), true),
    ] {
        let Ok(items) = std::fs::read_dir(dir) else {
            continue;
        };
        out.extend(items.flatten().filter_map(|i| read(&i.path(), system_wide)));
    }
    out.sort_by_key(|i| (i.system_wide, i.label.to_lowercase()));
    out
}

fn read(path: &Path, system_wide: bool) -> Option<LoginItem> {
    if path.extension()? != "plist" {
        return None;
    }
    let value = plist::Value::from_file(path).ok()?;
    let d = value.as_dictionary()?;
    let program = d
        .get("Program")
        .or_else(|| d.get("ProgramArguments")?.as_array()?.first())
        .and_then(|v| v.as_string())
        .unwrap_or_default()
        .to_owned();
    let flag = |k: &str| d.get(k).and_then(|v| v.as_boolean()).unwrap_or(false);
    // KeepAlive may also be a dictionary of conditions.
    let keep = d
        .get("KeepAlive")
        .is_some_and(|v| v.as_boolean().unwrap_or(true));
    Some(LoginItem {
        label: d
            .get("Label")
            .and_then(|v| v.as_string())
            .unwrap_or_default()
            .to_owned(),
        missing_program: program.starts_with('/') && !Path::new(&program).exists(),
        program,
        path: path.to_path_buf(),
        system_wide,
        at_load: flag("RunAtLoad") || keep,
        disabled: flag("Disabled"),
    })
}
