//! Opening files, apps, volumes and iCloud items.

use crate::{MacError, Result, ns_error, path_of, url};
use ferret_core::platform::CloudState;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{
    NSArray, NSError, NSFileManager, NSNumber, NSString, NSURL,
    NSURLUbiquitousItemHasUnresolvedConflictsKey, NSURLUbiquitousItemIsUploadedKey,
    NSURLVolumeAvailableCapacityKey, NSURLVolumeIsEjectableKey, NSURLVolumeIsLocalKey,
    NSURLVolumeIsRemovableKey, NSURLVolumeLocalizedNameKey, NSURLVolumeTotalCapacityKey,
    NSVolumeEnumerationOptions,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use ts_rs::TS;

/// An installed app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AppRef {
    /// Bundle path.
    pub path: PathBuf,
    /// Display name.
    pub name: String,
}

/// A mounted volume.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Volume {
    /// Mount point.
    pub path: PathBuf,
    /// Name.
    pub name: String,
    /// Size in bytes.
    pub total: u64,
    /// Free bytes.
    pub free: u64,
    /// Can be ejected.
    pub ejectable: bool,
    /// On another computer.
    pub network: bool,
}

/// The app in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontApp {
    /// Name.
    pub name: String,
    /// Bundle identifier.
    pub bundle_id: String,
    /// Process identifier.
    pub pid: i32,
}

/// Brings an app back to the front.
pub fn activate(pid: i32) {
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

fn app_ref(path: PathBuf) -> AppRef {
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    AppRef { path, name }
}

/// Opens an item with its default app.
pub fn open(path: &Path) -> Result<()> {
    std::fs::symlink_metadata(path)
        .map_err(|e| MacError::System(format!("“{}”: {e}", path.display())))?;
    if NSWorkspace::sharedWorkspace().openURL(&url(path)) {
        Ok(())
    } else {
        Err(MacError::System(format!(
            "No app could open “{}”.",
            path.display()
        )))
    }
}

/// Opens a System Settings page or a web link that Ferret itself defines.
pub fn open_link(link: &str) -> Result<()> {
    let allowed = link.starts_with("x-apple.systempreferences:") || link.starts_with("https://");
    let target = NSURL::URLWithString(&NSString::from_str(link))
        .filter(|_| allowed)
        .ok_or_else(|| MacError::System("This link is not allowed.".into()))?;
    if NSWorkspace::sharedWorkspace().openURL(&target) {
        Ok(())
    } else {
        Err(MacError::System("The link could not be opened.".into()))
    }
}

/// Opens items with a chosen app.
pub fn open_with(paths: &[PathBuf], app: &Path) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let urls: Vec<_> = paths.iter().map(|p| url(p)).collect();
    let done = block2::RcBlock::new(move |_: *mut NSRunningApplication, err: *mut NSError| {
        // SAFETY: AppKit passes a valid error or null, and `retain` accepts both.
        let err = unsafe { Retained::retain(err) };
        let _ = tx.send(err.map_or(Ok(()), |e| Err(ns_error(&e))));
    });
    NSWorkspace::sharedWorkspace().openURLs_withApplicationAtURL_configuration_completionHandler(
        &NSArray::from_retained_slice(&urls),
        &url(app),
        &NSWorkspaceOpenConfiguration::configuration(),
        Some(&done),
    );
    // A slow launch is not an error.
    rx.recv_timeout(Duration::from_secs(5)).unwrap_or(Ok(()))
}

/// Apps that can open an item, the default first.
pub fn apps_for(path: &Path) -> Vec<AppRef> {
    let ws = NSWorkspace::sharedWorkspace();
    let target = url(path);
    let mut out: Vec<PathBuf> = ws
        .URLForApplicationToOpenURL(&target)
        .iter()
        .filter_map(|u| path_of(u))
        .collect();
    for app in ws
        .URLsForApplicationsToOpenURL(&target)
        .iter()
        .filter_map(|u| path_of(&u))
    {
        if !out.contains(&app) {
            out.push(app);
        }
    }
    out.into_iter().map(app_ref).collect()
}

/// Shows items in Finder, or in the app that replaced it as file viewer.
pub fn reveal(paths: &[PathBuf]) {
    let urls: Vec<_> = paths.iter().map(|p| url(p)).collect();
    NSWorkspace::sharedWorkspace()
        .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
}

/// The active app.
pub fn frontmost() -> Option<FrontApp> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(FrontApp {
        name: app
            .localizedName()
            .map(|s| s.to_string())
            .unwrap_or_default(),
        bundle_id: app
            .bundleIdentifier()
            .map(|s| s.to_string())
            .unwrap_or_default(),
        pid: app.processIdentifier(),
    })
}

fn resource(u: &NSURL, key: &'static NSString) -> Option<Retained<AnyObject>> {
    let mut value = None;
    // SAFETY: `value` is a valid out-parameter and the key is a system constant.
    unsafe { u.getResourceValue_forKey_error(&mut value, key) }.ok()?;
    value
}

fn number(u: &NSURL, key: &'static NSString) -> u64 {
    resource(u, key)
        .and_then(|v| v.downcast::<NSNumber>().ok())
        .map_or(0, |n| n.as_u64())
}

/// Mounted volumes a person would recognise.
pub fn volumes() -> Vec<Volume> {
    autoreleasepool(|_| {
        // SAFETY: these are constant strings provided by Foundation.
        let (name, total, free, local, removable, ejectable) = unsafe {
            (
                NSURLVolumeLocalizedNameKey,
                NSURLVolumeTotalCapacityKey,
                NSURLVolumeAvailableCapacityKey,
                NSURLVolumeIsLocalKey,
                NSURLVolumeIsRemovableKey,
                NSURLVolumeIsEjectableKey,
            )
        };
        NSFileManager::defaultManager()
            .mountedVolumeURLsIncludingResourceValuesForKeys_options(
                None,
                NSVolumeEnumerationOptions::SkipHiddenVolumes,
            )
            .iter()
            .flatten()
            .filter_map(|u| {
                let path = path_of(&u)?;
                let network = number(&u, local) == 0;
                Some(Volume {
                    name: resource(&u, name)
                        .and_then(|v| v.downcast::<NSString>().ok())
                        .map_or_else(|| path.display().to_string(), |s| s.to_string()),
                    total: number(&u, total),
                    free: number(&u, free),
                    ejectable: path != Path::new("/")
                        && (network || number(&u, removable) + number(&u, ejectable) > 0),
                    network,
                    path,
                })
            })
            .collect()
    })
}

/// Unmounts and ejects a volume.
pub fn eject(path: &Path) -> Result<()> {
    NSWorkspace::sharedWorkspace()
        .unmountAndEjectDeviceAtURL_error(&url(path))
        .map_err(|e| ns_error(&e))
}

/// Starts downloading an iCloud item.
pub fn download_from_icloud(path: &Path) -> Result<()> {
    NSFileManager::defaultManager()
        .startDownloadingUbiquitousItemAtURL_error(&url(path))
        .map_err(|e| ns_error(&e))
}

/// Says whether a file is in iCloud, and completely so. Never downloads it.
pub(crate) fn cloud_state(path: &Path, dataless: bool) -> CloudState {
    let u = url(path);
    if !NSFileManager::defaultManager().isUbiquitousItemAtURL(&u) {
        return CloudState::Local;
    }
    if dataless {
        return CloudState::OnlyInCloud;
    }
    // SAFETY: these are constant strings provided by Foundation.
    let (uploaded, conflicts) = unsafe {
        (
            NSURLUbiquitousItemIsUploadedKey,
            NSURLUbiquitousItemHasUnresolvedConflictsKey,
        )
    };
    if number(&u, uploaded) == 1 && number(&u, conflicts) == 0 {
        CloudState::Both
    } else {
        CloudState::NotUploaded
    }
}

/// Terminals that open a folder they are given.
const TERMINALS: [&str; 4] = [
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "dev.warp.Warp-Stable",
];

/// Installed terminal apps, Apple's first.
pub fn terminals() -> Vec<AppRef> {
    let ws = NSWorkspace::sharedWorkspace();
    TERMINALS
        .iter()
        .filter_map(|id| ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(id)))
        .filter_map(|u| path_of(&u))
        .map(app_ref)
        .collect()
}
