//! Making Ferret the app that "Reveal in Finder" opens, reversibly.
//!
//! macOS reads the `NSFileViewer` default to decide which app shows files. Ferret
//! remembers the previous value and puts it back when the user turns this off. The
//! Desktop and Open/Save dialogs are not affected.

use crate::{MacError, Result};
use std::path::PathBuf;
use std::process::Command;

const KEY: &str = "NSFileViewer";

fn defaults(args: &[&str]) -> Result<Option<String>> {
    let out = Command::new("/usr/bin/defaults")
        .args(args)
        .output()
        .map_err(|e| MacError::System(e.to_string()))?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned()))
}

/// The bundle identifier of the current file viewer; `None` means Finder.
pub fn file_viewer() -> Result<Option<String>> {
    defaults(&["read", "-g", KEY])
}

/// Sets the file viewer. `None` restores Finder.
pub fn set_file_viewer(bundle_id: Option<&str>) -> Result<()> {
    let done = match bundle_id {
        Some(id) => defaults(&["write", "-g", KEY, "-string", id])?,
        None if file_viewer()?.is_none() => return Ok(()),
        None => defaults(&["delete", "-g", KEY])?,
    };
    done.map(|_| ())
        .ok_or_else(|| MacError::System("The setting could not be changed.".into()))
}

/// True when Spotlight still uses ⌘Space. Only reads the setting; Ferret never changes it.
pub fn spotlight_uses_command_space() -> bool {
    let Some(home) = std::env::var_os("HOME") else {
        return true;
    };
    let file = PathBuf::from(home).join("Library/Preferences/com.apple.symbolichotkeys.plist");
    plist::Value::from_file(file).map_or(true, |v| uses_command_space(&v))
}

fn uses_command_space(v: &plist::Value) -> bool {
    // 64 is "Show Spotlight search"; without an entry the factory shortcut applies.
    let Some(entry) = v.as_dictionary().and_then(|d| {
        d.get("AppleSymbolicHotKeys")?
            .as_dictionary()?
            .get("64")?
            .as_dictionary()
    }) else {
        return true;
    };
    let enabled = entry.get("enabled").is_none_or(|e| {
        e.as_boolean()
            .unwrap_or_else(|| e.as_signed_integer() != Some(0))
    });
    let keys: Option<Vec<i64>> = entry
        .get("value")
        .and_then(|v| v.as_dictionary()?.get("parameters")?.as_array())
        .map(|a| {
            a.iter()
                .filter_map(plist::Value::as_signed_integer)
                .collect()
        });
    // Key code 49 is Space, 1 << 20 is Command.
    enabled && keys.is_none_or(|k| k.get(1) == Some(&49) && k.get(2) == Some(&(1 << 20)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_spotlight_shortcut() -> std::result::Result<(), plist::Error> {
        let parse = |enabled: &str, key: u32| {
            plist::Value::from_reader_xml(
                format!(
                    "<plist version=\"1.0\"><dict><key>AppleSymbolicHotKeys</key><dict><key>64</key><dict>
                     <key>enabled</key>{enabled}<key>value</key><dict><key>parameters</key><array>
                     <integer>32</integer><integer>{key}</integer><integer>1048576</integer></array></dict>
                     </dict></dict></dict></plist>"
                )
                .as_bytes(),
            )
        };
        assert!(uses_command_space(&parse("<true/>", 49)?));
        assert!(!uses_command_space(&parse("<false/>", 49)?));
        assert!(!uses_command_space(&parse("<integer>0</integer>", 49)?));
        assert!(!uses_command_space(&parse("<true/>", 50)?));
        assert!(uses_command_space(&plist::Value::Dictionary(
            Default::default()
        )));
        Ok(())
    }
}
