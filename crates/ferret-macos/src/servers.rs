//! Connecting to file servers. macOS asks for the name and password and keeps them in the
//! keychain; Ferret never sees them.

use crate::{MacError, Result};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::ffi::{CStr, c_int, c_void};
use std::path::PathBuf;

#[link(name = "NetFS", kind = "framework")]
unsafe extern "C" {
    fn NetFSMountURLSync(
        url: *const c_void,
        mountpath: *const c_void,
        user: *const c_void,
        password: *const c_void,
        open_options: *const c_void,
        mount_options: *const c_void,
        mountpoints: *mut *mut NSArray<NSString>,
    ) -> c_int;
}

/// Where a share is mounted already, by comparing the server part of its address.
fn mounted(address: &str) -> Option<PathBuf> {
    let place = |s: &str| {
        let rest = s.split_once("//").map_or(s, |(_, r)| r);
        let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
        rest.trim_end_matches('/').to_lowercase()
    };
    let wanted = place(address);
    crate::workspace::volumes()
        .into_iter()
        .filter(|v| v.network)
        .find(|v| {
            let Ok(path) = std::ffi::CString::new(v.path.to_string_lossy().as_bytes()) else {
                return false;
            };
            let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
            // SAFETY: the path is NUL-terminated and `info` has room for the answer.
            if unsafe { libc::statfs(path.as_ptr(), info.as_mut_ptr()) } != 0 {
                return false;
            }
            // SAFETY: the call succeeded, so `info` is filled and the name is a C string.
            let from = unsafe {
                let info = info.assume_init_ref();
                CStr::from_ptr(info.f_mntfromname.as_ptr())
            };
            place(&from.to_string_lossy()) == wanted
        })
        .map(|v| v.path)
}

/// Mounts a share such as `smb://server/share` and returns its folder. macOS shows its own
/// sign-in window when needed. Blocks until then, so call it from a worker thread.
pub fn connect(address: &str) -> Result<PathBuf> {
    if !address.starts_with("smb://") {
        return Err(MacError::System("This address is not allowed.".into()));
    }
    if let Some(path) = mounted(address) {
        return Ok(path);
    }
    autoreleasepool(|_| {
        let url = NSURL::URLWithString(&NSString::from_str(address))
            .ok_or_else(|| MacError::System("This address is not valid.".into()))?;
        let mut points: *mut NSArray<NSString> = std::ptr::null_mut();
        let none = std::ptr::null();
        // SAFETY: NSURL is a CFURL, null means the default for every other argument, and
        // `points` is a valid out-parameter.
        let code = unsafe {
            NetFSMountURLSync(
                Retained::as_ptr(&url).cast(),
                none,
                none,
                none,
                none,
                none,
                &mut points,
            )
        };
        // SAFETY: the array is null or one the caller owns, as the "Copy" rule of the call says.
        let points = unsafe { Retained::from_raw(points) };
        let path = points
            .and_then(|p| p.firstObject())
            .map(|p| PathBuf::from(p.to_string()));
        match (code, path) {
            (0 | libc::EEXIST, Some(p)) => Ok(p),
            (0 | libc::EEXIST, None) => mounted(address).ok_or_else(|| {
                MacError::System("The server is connected, but its folder was not found.".into())
            }),
            (code, _) => Err(MacError::System(reason(code))),
        }
    })
}

fn reason(code: c_int) -> String {
    match code {
        libc::ECANCELED | -128 => "Connecting was cancelled.".into(),
        libc::ENOENT => "The server has no share with this name.".into(),
        libc::EAUTH | libc::EACCES | libc::EPERM => {
            "The server did not accept the name or password.".into()
        }
        libc::EHOSTUNREACH
        | libc::EHOSTDOWN
        | libc::ENETUNREACH
        | libc::ETIMEDOUT
        | libc::ECONNREFUSED
        | libc::ENOTCONN
        | -6003 => "The server could not be reached. Check the address and your network.".into(),
        code => format!("The server could not be connected (error {code})."),
    }
}
