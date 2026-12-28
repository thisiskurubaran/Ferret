//! Opening Ferret at login, through the public ServiceManagement API.

use crate::{MacError, Result};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use serde::Serialize;
use ts_rs::TS;

/// State of "open at login".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LoginState {
    /// On.
    Enabled,
    /// Off.
    Disabled,
    /// The user must allow it in System Settings.
    NeedsApproval,
    /// Not available, for example when not run from an app bundle.
    Unavailable,
}

/// Current state.
pub fn state() -> LoginState {
    // SAFETY: these calls have no preconditions.
    let status = unsafe { SMAppService::mainAppService().status() };
    match status {
        SMAppServiceStatus::Enabled => LoginState::Enabled,
        SMAppServiceStatus::RequiresApproval => LoginState::NeedsApproval,
        SMAppServiceStatus::NotRegistered => LoginState::Disabled,
        // An app that was never registered also reports "not found".
        _ if in_bundle() => LoginState::Disabled,
        _ => LoginState::Unavailable,
    }
}

fn in_bundle() -> bool {
    std::env::current_exe().is_ok_and(|p| {
        p.ancestors()
            .any(|a| a.extension().is_some_and(|e| e == "app"))
    })
}

/// Turns it on or off.
pub fn set(enabled: bool) -> Result<LoginState> {
    if !in_bundle() {
        return Err(MacError::System(
            "Opening at login works only in the installed app.".into(),
        ));
    }
    // SAFETY: these calls have no preconditions.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        if enabled {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    result.map_err(|e| crate::ns_error(&e))?;
    Ok(state())
}

/// Opens System Settings at Login Items.
pub fn open_settings() {
    // SAFETY: this call has no preconditions.
    unsafe { SMAppService::openSystemSettingsLoginItems() }
}
