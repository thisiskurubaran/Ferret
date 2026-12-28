//! Finding an app's leftovers in the user's Library.

use crate::{CleanError, Result};
use ferret_core::files::tree_size;
use ferret_core::task::Ctl;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// An installed app.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstalledApp {
    /// Bundle path.
    pub path: PathBuf,
    /// Name.
    pub name: String,
    /// Bundle identifier.
    pub bundle_id: String,
    /// Version.
    pub version: String,
}

/// A file or folder that belongs to an app.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Leftover {
    /// Path.
    pub path: PathBuf,
    /// Bytes.
    pub bytes: u64,
    /// Why it is thought to belong to the app.
    pub reason: String,
    /// True when it matches the unique identifier, so the match is certain. Matches by
    /// name alone are not selected by default.
    pub certain: bool,
}

/// Reads an app bundle. Returns `None` when it is not one.
pub fn read_app(path: &Path) -> Option<InstalledApp> {
    let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let info = info.as_dictionary()?;
    let text = |key: &str| {
        info.get(key)
            .and_then(|v| v.as_string())
            .unwrap_or_default()
            .to_owned()
    };
    Some(InstalledApp {
        name: path.file_stem()?.to_string_lossy().into_owned(),
        bundle_id: text("CFBundleIdentifier"),
        version: text("CFBundleShortVersionString"),
        path: path.to_path_buf(),
    })
}

/// Lower-case names and bundle identifiers of the apps that are open.
pub fn running_apps() -> HashSet<String> {
    let system =
        sysinfo::System::new_with_specifics(sysinfo::RefreshKind::nothing().with_processes(
            sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
        ));
    let Ok(system) = system else {
        return HashSet::new();
    };
    let bundles: HashSet<&Path> = system
        .processes()
        .values()
        .filter_map(|p| p.exe())
        .flat_map(Path::ancestors)
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .collect();
    bundles
        .into_iter()
        .filter_map(read_app)
        .flat_map(|a| [a.name.to_lowercase(), a.bundle_id.to_lowercase()])
        .filter(|s| !s.is_empty())
        .collect()
}

/// Apps in the given folders and one level below, by name.
pub fn installed_apps(folders: &[PathBuf]) -> Vec<InstalledApp> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, u8)> = folders.iter().map(|f| (f.clone(), 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(items) = std::fs::read_dir(dir) else {
            continue;
        };
        for path in items.flatten().map(|i| i.path()) {
            if path.extension().is_some_and(|e| e == "app") {
                out.extend(read_app(&path));
            } else if depth == 0 && path.is_dir() && !path.is_symlink() {
                stack.push((path, 1));
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

const PLACES: [&str; 14] = [
    "Application Support",
    "Caches",
    "Preferences",
    "Preferences/ByHost",
    "Containers",
    "Group Containers",
    "Saved Application State",
    "Logs",
    "HTTPStorages",
    "WebKit",
    "Cookies",
    "LaunchAgents",
    "Application Scripts",
    "Autosave Information",
];

/// True when `name` is the identifier itself or starts with it at a word boundary.
/// `com.acme.app` matches `com.acme.app.plist` but not `com.acme.apple`.
fn matches_id(name: &str, id: &str) -> bool {
    let (name, id) = (name.to_lowercase(), id.to_lowercase());
    name.strip_prefix(&id).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-', '_']))
        // Group containers start with "group." or a team identifier.
        || name.split_once('.').is_some_and(|(team, rest)| {
            (team == "group" || team.len() == 10)
                && rest.strip_prefix(&id).is_some_and(|r| r.is_empty() || r.starts_with('.'))
        })
}

/// Finds what an app left in `home`/Library. `others` are the other installed apps;
/// data of an app whose identifier extends this one is not offered.
pub fn leftovers(
    app: &InstalledApp,
    others: &[InstalledApp],
    home: &Path,
    ctl: &Ctl,
) -> Result<Vec<Leftover>> {
    refuse_system(app)?;
    let id = app.bundle_id.as_str();
    // Two parts at least, so "com" or an empty identifier cannot match everything.
    let id_ok = id.split('.').filter(|p| !p.is_empty()).count() >= 2;
    let longer: Vec<&str> = others
        .iter()
        .map(|o| o.bundle_id.as_str())
        .filter(|o| *o != id && matches_id(o, id))
        .collect();
    let shared_name = others
        .iter()
        .any(|o| o.path != app.path && o.name.eq_ignore_ascii_case(&app.name));
    let mut out = Vec::new();
    for place in PLACES {
        ctl.check()?;
        let Ok(items) = std::fs::read_dir(home.join("Library").join(place)) else {
            continue;
        };
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if item.file_type().is_ok_and(|t| t.is_symlink())
                || longer.iter().any(|l| matches_id(&name, l))
            {
                continue;
            }
            let by_id = id_ok && matches_id(&name, id);
            let by_name = matches!(place, "Application Support" | "Caches" | "Logs")
                && app.name.len() >= 3
                && !shared_name
                && name.eq_ignore_ascii_case(&app.name);
            if by_id || by_name {
                out.push(Leftover {
                    bytes: tree_size(&item.path(), ctl)?.0,
                    path: item.path(),
                    reason: if by_id {
                        format!("Matches the app's identifier {id}")
                    } else {
                        "Has the same name as the app; check before removing".into()
                    },
                    certain: by_id,
                });
            }
        }
    }
    out.sort_by(|a, b| b.certain.cmp(&a.certain).then(b.bytes.cmp(&a.bytes)));
    Ok(out)
}

fn refuse_system(app: &InstalledApp) -> Result<()> {
    if app.path.starts_with("/System") || app.bundle_id.starts_with("com.apple.") {
        return Err(CleanError::Refused(format!(
            "“{}” is part of macOS or made by Apple and is managed by the system.",
            app.name
        )));
    }
    Ok(())
}
