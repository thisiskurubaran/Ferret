//! Trash and metadata copying for the operations engine.

use ferret_core::error::IoContext;
use ferret_core::ops::Conversion;
use ferret_core::platform::{CloudState, Platform};
use ferret_core::task::Ctl;
use ferret_core::{CoreError, Result};
use objc2_foundation::NSFileManager;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Changes only the owner, never follows links, and leaves asking for the password to macOS.
/// Paths are arguments, so that nothing in a name can become part of the command.
const TAKE_OWNERSHIP: &str = r#"on run argv
    set cmd to "/usr/sbin/chown -h -R -P -- " & quoted form of (item 1 of argv)
    repeat with i from 3 to count of argv
        set cmd to cmd & " " & quoted form of (item i of argv)
    end repeat
    do shell script cmd with prompt (item 2 of argv) with administrator privileges
end run"#;

/// The real macOS file system services.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacPlatform;

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| CoreError::Invalid("The path contains a zero byte.".into()))
}

impl Platform for MacPlatform {
    fn trash(&self, path: &Path) -> Result<PathBuf> {
        // Gives missing files and denied folders their precise error first.
        std::fs::symlink_metadata(path).at(path)?;
        let mut landed = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&crate::url(path), Some(&mut landed))
            .map_err(|e| match e.code() {
                // NSFileWriteNoPermissionError and NSFileReadNoPermissionError
                513 | 257 => CoreError::Permission { path: path.into() },
                _ => CoreError::Invalid(e.localizedDescription().to_string()),
            })?;
        landed.as_deref().and_then(crate::path_of).ok_or_else(|| {
            CoreError::Invalid("macOS did not say where the item went in the Trash.".into())
        })
    }

    fn trash_folders(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return out;
        };
        out.push(home.join(".Trash"));
        out.push(home.join("Library/Mobile Documents/com~apple~CloudDocs/.Trash"));
        // Other disks have one folder for each user, named by number.
        let Ok(user) = std::fs::metadata(&home).map(|m| m.uid().to_string()) else {
            return out;
        };
        out.extend(
            crate::workspace::volumes()
                .into_iter()
                .filter(|v| v.path != Path::new("/"))
                .map(|v| v.path.join(".Trashes").join(&user)),
        );
        out
    }

    fn take_ownership(&self, paths: &[PathBuf]) -> Result<()> {
        // A relative path could look like an option.
        if paths.iter().any(|p| !p.is_absolute()) {
            return Err(CoreError::Invalid("Paths must be absolute.".into()));
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let user = std::fs::metadata(&home).at(&home)?.uid().to_string();
        let out = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", TAKE_OWNERSHIP, &user])
            .arg("Ferret needs permission to remove items that belong to the system.")
            .args(paths)
            .output()
            .at("/usr/bin/osascript")?;
        if out.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        // -128 is AppleScript's number for “User canceled”.
        Err(CoreError::Invalid(if said.contains("(-128)") {
            "It belongs to the system, and the administrator's password was not given. It stays where it is.".into()
        } else {
            format!("macOS did not allow it: {}", said.trim())
        }))
    }

    fn cloud_state(&self, path: &Path) -> Result<CloudState> {
        let meta = std::fs::symlink_metadata(path).at(path)?;
        Ok(crate::workspace::cloud_state(
            path,
            ferret_core::files::is_dataless(&meta),
        ))
    }

    fn evict(&self, path: &Path) -> Result<()> {
        NSFileManager::defaultManager()
            .evictUbiquitousItemAtURL_error(&crate::url(path))
            .map_err(|e| crate::ns_error(&e).into())
    }

    fn download(&self, path: &Path) -> Result<()> {
        Ok(crate::workspace::download_from_icloud(path)?)
    }

    fn convert(&self, sources: &[PathBuf], to: &Conversion, out: &Path, ctl: &Ctl) -> Result<()> {
        crate::convert::convert(sources, to, out, ctl)
    }

    fn pdf_pages(&self, path: &Path) -> Result<u32> {
        crate::convert::pages(path)
    }

    fn make_alias(&self, original: &Path, out: &Path) -> Result<()> {
        Ok(crate::alias::make(original, out)?)
    }

    fn copy_metadata(&self, src: &Path, dst: &Path) -> Result<()> {
        let (from, to) = (c_path(src)?, c_path(dst)?);
        // SAFETY: both pointers are valid NUL-terminated strings that outlive the call,
        // and a null state is documented as allowed.
        let rc = unsafe {
            libc::copyfile(
                from.as_ptr(),
                to.as_ptr(),
                std::ptr::null_mut(),
                libc::COPYFILE_METADATA | libc::COPYFILE_NOFOLLOW,
            )
        };
        if rc == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        // FAT and some network volumes cannot store all metadata; the data is intact.
        if matches!(
            e.raw_os_error(),
            Some(libc::ENOTSUP | libc::EPERM | libc::EINVAL)
        ) {
            return Ok(());
        }
        Err(CoreError::io(dst, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same command without the password, which is not needed to stay the owner.
    #[test]
    fn names_cannot_change_the_command() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let name = "it's $(touch hacked) \"x\"; touch hacked `touch hacked`\\ -R";
        let item = dir.path().join(name);
        std::fs::create_dir(&item)?;
        std::os::unix::fs::symlink("/nowhere", item.join("link"))?;
        let script = TAKE_OWNERSHIP.replace(" with administrator privileges", "");
        assert_ne!(script, TAKE_OWNERSHIP);
        let user = std::fs::metadata(dir.path())?.uid().to_string();
        let out = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script, &user, "why"])
            .args([&item, &item.join("link")])
            .current_dir(dir.path())
            .output()?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}
