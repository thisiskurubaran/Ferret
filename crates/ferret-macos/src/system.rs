//! System Settings pages offered in the launcher.

use serde::Serialize;
use ts_rs::TS;

/// A System Settings page.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(export)]
pub struct SettingsPane {
    /// Name.
    pub name: &'static str,
    /// Other words people search for.
    pub keywords: &'static str,
    /// Link that opens it.
    pub url: &'static str,
}

macro_rules! panes {
    ($($name:literal, $words:literal, $id:literal;)*) => {
        /// Known pages.
        pub const SETTINGS_PANES: &[SettingsPane] = &[$(SettingsPane {
            name: $name, keywords: $words, url: concat!("x-apple.systempreferences:", $id),
        }),*];
    };
}

panes! {
    "Wi-Fi", "wireless internet", "com.apple.wifi-settings-extension";
    "Bluetooth", "wireless devices", "com.apple.BluetoothSettings";
    "Network", "vpn ethernet dns firewall", "com.apple.Network-Settings.extension";
    "Notifications", "alerts", "com.apple.Notifications-Settings.extension";
    "Sound", "volume audio output input", "com.apple.Sound-Settings.extension";
    "Focus", "do not disturb", "com.apple.Focus-Settings.extension";
    "Screen Time", "limits", "com.apple.Screen-Time-Settings.extension";
    "General", "about", "com.apple.systempreferences.GeneralSettings";
    "Software Update", "macos upgrade", "com.apple.Software-Update-Settings.extension";
    "Storage", "disk space", "com.apple.settings.Storage";
    "Login Items", "startup extensions", "com.apple.LoginItems-Settings.extension";
    "Sharing", "airdrop screen file remote", "com.apple.Sharing-Settings.extension";
    "Time Machine", "backup", "com.apple.Time-Machine-Settings.extension";
    "Appearance", "dark light accent", "com.apple.Appearance-Settings.extension";
    "Accessibility", "voiceover zoom", "com.apple.Accessibility-Settings.extension";
    "Desktop & Dock", "stage manager hot corners widgets", "com.apple.Desktop-Settings.extension";
    "Displays", "monitor resolution night shift", "com.apple.Displays-Settings.extension";
    "Wallpaper", "background", "com.apple.Wallpaper-Settings.extension";
    "Battery", "power energy", "com.apple.Battery-Settings.extension";
    "Lock Screen", "screen saver password", "com.apple.Lock-Screen-Settings.extension";
    "Users & Groups", "accounts", "com.apple.Users-Groups-Settings.extension";
    "Internet Accounts", "mail calendar", "com.apple.Internet-Accounts-Settings.extension";
    "Keyboard", "shortcuts input dictation", "com.apple.Keyboard-Settings.extension";
    "Keyboard Shortcuts", "spotlight hotkey", "com.apple.Keyboard-Settings.extension?Shortcuts";
    "Trackpad", "gestures scroll", "com.apple.Trackpad-Settings.extension";
    "Mouse", "pointer scroll", "com.apple.Mouse-Settings.extension";
    "Printers & Scanners", "print", "com.apple.Print-Scan-Settings.extension";
    "Privacy & Security", "permissions filevault gatekeeper", "com.apple.settings.PrivacySecurity.extension";
    "Full Disk Access", "privacy permission files", "com.apple.settings.PrivacySecurity.extension?Privacy_AllFiles";
    "Accessibility Access", "privacy permission control", "com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility";
}

/// Installed memory in bytes.
pub fn memory() -> u64 {
    objc2_foundation::NSProcessInfo::processInfo().physicalMemory()
}
