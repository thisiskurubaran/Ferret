//! What the index needs from macOS: the history of file changes, and how to save energy.

use dispatch2::{DispatchQueue, DispatchQueueAttr};
use ferret_core::platform::{Change, Host, Moment};
use objc2_core_foundation::{CFArray, CFString, CFUUID};
use objc2_core_services::{
    ConstFSEventStreamRef, FSEventStreamContext, FSEventStreamCreate, FSEventStreamEventFlags,
    FSEventStreamEventId, FSEventStreamInvalidate, FSEventStreamRelease,
    FSEventStreamSetDispatchQueue, FSEventStreamStart, FSEventStreamStop,
    FSEventsCopyUUIDForDevice, FSEventsGetCurrentEventId, kFSEventStreamCreateFlagNoDefer,
    kFSEventStreamEventFlagEventIdsWrapped, kFSEventStreamEventFlagHistoryDone,
    kFSEventStreamEventFlagKernelDropped, kFSEventStreamEventFlagMount,
    kFSEventStreamEventFlagMustScanSubDirs, kFSEventStreamEventFlagUnmount,
    kFSEventStreamEventFlagUserDropped,
};
use objc2_foundation::NSProcessInfo;
use objc2_io_kit::{IOPSCopyPowerSourcesInfo, IOPSGetProvidingPowerSourceType};
use std::collections::HashSet;
use std::ffi::{CStr, OsStr, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Reading the history takes well under a second; without an answer in this time a full
/// scan is the better choice.
const PATIENCE: Duration = Duration::from_secs(20);

/// The Mac the index runs on.
pub struct MacHost;

impl Host for MacHost {
    fn moment(&self, roots: &[PathBuf]) -> Option<Moment> {
        let disk = std::fs::metadata("/System/Volumes/Data").ok()?.dev();
        // Other disks may have been changed by another computer, and changes are reported
        // under real paths, not under links.
        let known = !roots.is_empty()
            && roots.iter().all(|r| {
                std::fs::metadata(r).is_ok_and(|m| m.dev() == disk)
                    && r.canonicalize().is_ok_and(|real| real == *r)
            });
        if !known {
            return None;
        }
        // SAFETY: any number is allowed; unknown disks have no history.
        let id = unsafe { FSEventsCopyUUIDForDevice(disk as libc::dev_t) }?;
        let history = CFUUID::new_string(None, Some(&id))?.to_string();
        // SAFETY: takes no arguments and only reads a counter.
        let event = unsafe { FSEventsGetCurrentEventId() };
        Some(Moment { event, history })
    }

    fn changed_since(&self, roots: &[PathBuf], then: &Moment) -> Option<Vec<Change>> {
        let now = self.moment(roots)?;
        if now.history != then.history || now.event < then.event {
            return None;
        }
        history(roots, then.event)
    }

    fn saves_energy(&self) -> bool {
        // SAFETY: the snapshot is what the function expects and lives until it returns.
        let source = IOPSCopyPowerSourcesInfo()
            .and_then(|s| unsafe { IOPSGetProvidingPowerSourceType(Some(&s)) });
        source.is_some_and(|s| s.to_string() == "Battery Power")
            || NSProcessInfo::processInfo().isLowPowerModeEnabled()
    }

    fn yield_thread(&self, least: bool) {
        let class = if least {
            libc::qos_class_t::QOS_CLASS_BACKGROUND
        } else {
            libc::qos_class_t::QOS_CLASS_UTILITY
        };
        // SAFETY: changes only the calling thread, and both classes are valid.
        unsafe { libc::pthread_set_qos_class_self_np(class, 0) };
    }
}

enum News {
    Changed(Change),
    /// Changes were lost.
    Gap,
    Done,
}

/// Folders below `roots` with changes after `event`, or `None` when there are gaps.
fn history(roots: &[PathBuf], event: u64) -> Option<Vec<Change>> {
    let paths: Vec<_> = roots
        .iter()
        .map(|r| Some(CFString::from_str(r.to_str()?)))
        .collect::<Option<_>>()?;
    let paths = CFArray::from_retained_objects(&paths);
    let (tx, rx) = channel::<News>();
    // Lives until the stream is released below.
    let tx = Box::new(tx);
    let mut context = FSEventStreamContext {
        version: 0,
        info: (&raw const *tx).cast_mut().cast(),
        retain: None,
        release: None,
        copyDescription: None,
    };
    let queue = DispatchQueue::new("app.ferret.history", DispatchQueueAttr::SERIAL);
    // SAFETY: `paths` holds strings, `context` is valid during the call, which copies it,
    // and `on_events` matches the flags: without the one for CF types, paths are C strings.
    let stream = unsafe {
        FSEventStreamCreate(
            None,
            Some(on_events),
            &raw mut context,
            paths.as_opaque(),
            event,
            0.0,
            kFSEventStreamCreateFlagNoDefer,
        )
    };
    if stream.is_null() {
        return None;
    }
    // SAFETY: the stream is valid and gets its queue before it starts.
    let started = unsafe {
        FSEventStreamSetDispatchQueue(stream, Some(&queue));
        FSEventStreamStart(stream)
    };
    let found = if started { collect(&rx) } else { None };
    // SAFETY: each is called once, in the documented order. Nothing uses the stream after.
    unsafe {
        if started {
            FSEventStreamStop(stream);
        }
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
    }
    // A callback that was already running has ended when this returns; only then may the
    // sender it uses go away.
    queue.exec_sync(|| {});
    drop(tx);
    found
}

fn collect(news: &Receiver<News>) -> Option<Vec<Change>> {
    let end = Instant::now() + PATIENCE;
    let mut changes = HashSet::new();
    loop {
        match news.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(News::Changed(c)) => {
                changes.insert(c);
            }
            Ok(News::Done) => return Some(changes.into_iter().collect()),
            Ok(News::Gap) | Err(_) => return None,
        }
    }
}

unsafe extern "C-unwind" fn on_events(
    _: ConstFSEventStreamRef,
    info: *mut c_void,
    count: usize,
    paths: NonNull<c_void>,
    flags: NonNull<FSEventStreamEventFlags>,
    _: NonNull<FSEventStreamEventId>,
) {
    // SAFETY: `info` is the sender in `history`, which outlives every callback. Callbacks
    // come one at a time from a serial queue, and no other thread uses the sender.
    let tx = unsafe { &*info.cast::<Sender<News>>() };
    // SAFETY: the system passes `count` C strings and `count` flags.
    let (paths, flags) = unsafe {
        (
            std::slice::from_raw_parts(paths.cast::<*const c_char>().as_ptr(), count),
            std::slice::from_raw_parts(flags.as_ptr(), count),
        )
    };
    const GAP: u32 = kFSEventStreamEventFlagUserDropped
        | kFSEventStreamEventFlagKernelDropped
        | kFSEventStreamEventFlagEventIdsWrapped;
    const BELOW: u32 = kFSEventStreamEventFlagMustScanSubDirs
        | kFSEventStreamEventFlagMount
        | kFSEventStreamEventFlagUnmount;
    for (path, flags) in paths.iter().zip(flags) {
        // SAFETY: each is a valid C string during the callback.
        let path = unsafe { CStr::from_ptr(*path) };
        let path = Path::new(OsStr::from_bytes(path.to_bytes()));
        // Folders arrive with a slash at the end; this leaves it out.
        let folder: PathBuf = path.components().collect();
        let _ = tx.send(if flags & kFSEventStreamEventFlagHistoryDone != 0 {
            News::Done
        } else if flags & GAP != 0 {
            News::Gap
        } else {
            News::Changed(Change {
                folder,
                below: flags & BELOW != 0,
            })
        });
    }
}
