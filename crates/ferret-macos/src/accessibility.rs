//! Accessibility permission and sending the paste shortcut.

use crate::{MacError, Result};
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};

/// True when the user allowed Accessibility access.
pub fn is_trusted() -> bool {
    // SAFETY: the function takes no arguments and has no preconditions.
    unsafe { AXIsProcessTrusted() }
}

/// Shows the system's permission prompt when access is missing. Call only when the
/// user turns on a feature that needs it.
pub fn request() -> bool {
    // SAFETY: the key is a constant CFString; the dictionary has the documented
    // CFString-to-CFBoolean shape.
    unsafe {
        let options =
            CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()))
    }
}

/// Presses ⌘V in the active app.
pub fn paste() -> Result<()> {
    const KEY_V: u16 = 9;
    if !is_trusted() {
        return Err(MacError::AccessibilityDenied);
    }
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(None, KEY_V, down)
            .ok_or_else(|| MacError::System("The paste shortcut could not be sent.".into()))?;
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
    Ok(())
}
