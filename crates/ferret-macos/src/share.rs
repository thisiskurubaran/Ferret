//! The share menu of macOS, and AirDrop.

use crate::{MacError, Result};
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSSharingService, NSSharingServiceNameSendViaAirDrop, NSSharingServicePicker,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSURL};
use std::cell::RefCell;
use std::path::PathBuf;

thread_local! {
    /// The menu is gone when nobody keeps its picker.
    static PICKER: RefCell<Option<Retained<NSSharingServicePicker>>> =
        const { RefCell::new(None) };
}

fn items(paths: &[PathBuf]) -> Retained<NSArray<NSURL>> {
    let urls: Vec<_> = paths.iter().map(|p| crate::url(p)).collect();
    NSArray::from_retained_slice(&urls)
}

/// Opens the share menu for `paths` in the front window. `x` and `y` count from its top left.
/// Nothing is sent before the user chooses a way in the menu.
pub fn show(paths: &[PathBuf], x: f64, y: f64) -> Result<()> {
    let mtm = MainThreadMarker::new().ok_or(MacError::NotMainThread)?;
    let view = NSApplication::sharedApplication(mtm)
        .keyWindow()
        .and_then(|w| w.contentView())
        .ok_or_else(|| MacError::System("There is no window to share from.".into()))?;
    let y = if view.isFlipped() {
        y
    } else {
        view.bounds().size.height - y
    };
    let list = items(paths);
    // SAFETY: the array holds file URLs, which can be shared.
    let picker = unsafe {
        NSSharingServicePicker::initWithItems(
            NSSharingServicePicker::alloc(),
            list.cast_unchecked(),
        )
    };
    let at = NSRect::new(NSPoint::new(x, y), NSSize::new(1.0, 1.0));
    let edge = if view.isFlipped() {
        NSRectEdge::MaxY
    } else {
        NSRectEdge::MinY
    };
    picker.showRelativeToRect_ofView_preferredEdge(at, &view, edge);
    PICKER.set(Some(picker));
    Ok(())
}

/// Opens the AirDrop window for `paths`. The user chooses there who gets them.
pub fn air_drop(paths: &[PathBuf]) -> Result<()> {
    MainThreadMarker::new().ok_or(MacError::NotMainThread)?;
    let off = || MacError::System("AirDrop is not available for these items.".into());
    // SAFETY: the name is a constant of AppKit.
    let name = unsafe { NSSharingServiceNameSendViaAirDrop };
    let service = NSSharingService::sharingServiceNamed(name).ok_or_else(off)?;
    let list = items(paths);
    // SAFETY: the array holds file URLs, which AirDrop accepts.
    unsafe {
        if !service.canPerformWithItems(Some(list.cast_unchecked())) {
            return Err(off());
        }
        service.performWithItems(list.cast_unchecked());
    }
    Ok(())
}
