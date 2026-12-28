//! Window snapping through the Accessibility API.

use crate::{MacError, Result};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::ptr::NonNull;
use ts_rs::TS;

/// Where to put the active window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Snap {
    /// Left half.
    Left,
    /// Right half.
    Right,
    /// Top half.
    Top,
    /// Bottom half.
    Bottom,
    /// Top left quarter.
    TopLeft,
    /// Top right quarter.
    TopRight,
    /// Bottom left quarter.
    BottomLeft,
    /// Bottom right quarter.
    BottomRight,
    /// Whole screen without the menu bar and Dock.
    Full,
    /// Centered at its current size.
    Center,
}

/// The target frame inside `area`. Coordinates start at the top left.
pub fn frame_for(snap: Snap, area: CGRect, current: CGSize) -> CGRect {
    let (x, y) = (area.origin.x, area.origin.y);
    let (w, h) = (area.size.width, area.size.height);
    let (hw, hh) = ((w / 2.0).floor(), (h / 2.0).floor());
    let (dx, dy, fw, fh) = match snap {
        Snap::Left => (0.0, 0.0, hw, h),
        Snap::Right => (hw, 0.0, w - hw, h),
        Snap::Top => (0.0, 0.0, w, hh),
        Snap::Bottom => (0.0, hh, w, h - hh),
        Snap::TopLeft => (0.0, 0.0, hw, hh),
        Snap::TopRight => (hw, 0.0, w - hw, hh),
        Snap::BottomLeft => (0.0, hh, hw, h - hh),
        Snap::BottomRight => (hw, hh, w - hw, h - hh),
        Snap::Full => (0.0, 0.0, w, h),
        Snap::Center => {
            let (cw, ch) = (current.width.min(w), current.height.min(h));
            (((w - cw) / 2.0).floor(), ((h - ch) / 2.0).floor(), cw, ch)
        }
    };
    CGRect::new(CGPoint::new(x + dx, y + dy), CGSize::new(fw, fh))
}

fn check(e: AXError) -> Result<()> {
    if e == AXError::Success {
        Ok(())
    } else {
        Err(MacError::System(
            "The active window cannot be moved.".into(),
        ))
    }
}

fn attribute(element: &AXUIElement, name: &'static str) -> Result<CFRetained<CFType>> {
    let mut out: *const CFType = std::ptr::null();
    // SAFETY: `out` is a valid out-pointer for the duration of the call.
    check(unsafe {
        element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut out))
    })?;
    let ptr = NonNull::new(out.cast_mut())
        .ok_or_else(|| MacError::System("There is no active window.".into()))?;
    // SAFETY: "copy" calls return an owned reference, which is released exactly once here.
    Ok(unsafe { CFRetained::from_raw(ptr) })
}

fn read<T: Default>(window: &AXUIElement, name: &'static str, kind: AXValueType) -> Result<T> {
    let bad = || MacError::System("The active window did not report its size.".into());
    let value = attribute(window, name)?
        .downcast::<AXValue>()
        .map_err(|_| bad())?;
    let mut out = T::default();
    // SAFETY: callers pair `T` with the matching `kind` (CGPoint or CGSize), and the
    // function returns false without writing when the types differ.
    let ok = unsafe { value.value(kind, NonNull::from(&mut out).cast::<c_void>()) };
    ok.then_some(out).ok_or_else(bad)
}

fn write<T>(
    window: &AXUIElement,
    name: &'static str,
    kind: AXValueType,
    mut value: T,
) -> Result<()> {
    // SAFETY: `value` is a CGPoint or CGSize matching `kind`; its bytes are copied.
    let boxed = unsafe { AXValue::new(kind, NonNull::from(&mut value).cast::<c_void>()) }
        .ok_or_else(|| MacError::System("The window frame is not valid.".into()))?;
    // SAFETY: position and size attributes take an AXValue.
    check(unsafe { window.set_attribute_value(&CFString::from_static_str(name), &boxed) })
}

/// Usable areas of all screens, with the origin at the top left of the main screen.
fn areas(mtm: MainThreadMarker) -> Vec<(CGRect, CGRect)> {
    let screens = NSScreen::screens(mtm);
    let height = screens.firstObject().map_or(0.0, |s| s.frame().size.height);
    let flip = |r: CGRect| {
        CGRect::new(
            CGPoint::new(r.origin.x, height - r.origin.y - r.size.height),
            r.size,
        )
    };
    screens
        .iter()
        .map(|s| (flip(s.frame()), flip(s.visibleFrame())))
        .collect()
}

/// Moves the active window of the frontmost app. Needs Accessibility access and the
/// main thread.
pub fn snap(snap: Snap) -> Result<()> {
    let mtm = MainThreadMarker::new().ok_or(MacError::NotMainThread)?;
    if !crate::accessibility::is_trusted() {
        return Err(MacError::AccessibilityDenied);
    }
    let app = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .ok_or_else(|| MacError::System("There is no active app.".into()))?;
    // SAFETY: any process identifier is accepted; a stale one makes later calls fail.
    let element = unsafe { AXUIElement::new_application(app.processIdentifier()) };
    let window = attribute(&element, "AXFocusedWindow")?
        .downcast::<AXUIElement>()
        .map_err(|_| MacError::System("There is no active window.".into()))?;
    let origin: CGPoint = read(&window, "AXPosition", AXValueType::CGPoint)?;
    let size: CGSize = read(&window, "AXSize", AXValueType::CGSize)?;
    let (cx, cy) = (origin.x + size.width / 2.0, origin.y + size.height / 2.0);
    let areas = areas(mtm);
    let inside = |r: &CGRect| {
        cx >= r.origin.x
            && cx < r.origin.x + r.size.width
            && cy >= r.origin.y
            && cy < r.origin.y + r.size.height
    };
    let area = areas
        .iter()
        .find(|(full, _)| inside(full))
        .or(areas.first())
        .map(|(_, usable)| *usable)
        .ok_or_else(|| MacError::System("There is no screen.".into()))?;
    let to = frame_for(snap, area, size);
    // Size first so the window fits, then position, then size again because apps limit
    // the size by the old position.
    write(&window, "AXSize", AXValueType::CGSize, to.size)?;
    write(&window, "AXPosition", AXValueType::CGPoint, to.origin)?;
    write(&window, "AXSize", AXValueType::CGSize, to.size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_tile_without_gaps() {
        let area = CGRect::new(CGPoint::new(100.0, 25.0), CGSize::new(1001.0, 701.0));
        let f = |s| frame_for(s, area, CGSize::new(400.0, 300.0));
        let (l, r) = (f(Snap::Left), f(Snap::Right));
        assert_eq!(l.origin.x + l.size.width, r.origin.x);
        assert_eq!(l.size.width + r.size.width, 1001.0);
        let (t, b) = (f(Snap::TopRight), f(Snap::BottomRight));
        assert_eq!(t.origin.y + t.size.height, b.origin.y);
        assert_eq!(t.size.height + b.size.height, 701.0);
        assert_eq!(f(Snap::Full), area);
        assert_eq!(f(Snap::Center).origin, CGPoint::new(400.0, 225.0));
    }
}
