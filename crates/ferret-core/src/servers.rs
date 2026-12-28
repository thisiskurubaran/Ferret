//! Addresses of file servers.

use crate::{CoreError, Result};

/// Turns what a person typed, such as `nas.local/photos`, into an `smb://` address.
/// Passwords are refused: macOS asks for them and keeps them in the keychain.
pub fn address(typed: &str) -> Result<String> {
    let bad = |m: &str| Err(CoreError::Invalid(m.into()));
    let typed = typed.trim();
    let rest = match typed.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("smb") => rest,
        Some(_) => return bad("Ferret connects to SMB servers. Start the address with smb://"),
        None => typed,
    };
    let rest = rest.trim_end_matches('/');
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (user, server) = host
        .rsplit_once('@')
        .map_or((None, host), |(u, s)| (Some(u), s));
    if user.is_some_and(|u| u.contains(':')) {
        return bad("Leave the password out. macOS asks for it and keeps it in your keychain.");
    }
    let plain = |s: &str| {
        !s.chars()
            .any(|c| c.is_control() || matches!(c, '?' | '#' | '\\' | '"' | '<' | '>'))
    };
    if server.is_empty() || server.contains(char::is_whitespace) || !plain(rest) {
        return bad("Enter an address such as smb://server/share.");
    }
    if path.split('/').any(|p| p == "..") {
        return bad("The address cannot contain “..”.");
    }
    let mut out = String::from("smb://");
    out.push_str(host);
    if !path.is_empty() {
        out.push('/');
        // Already encoded addresses stay as they are.
        out.push_str(&path.replace(' ', "%20"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_addresses_and_refuses_passwords() {
        for (typed, clean) in [
            ("nas.local/photos", "smb://nas.local/photos"),
            (" SMB://nas/My Files/ ", "smb://nas/My%20Files"),
            ("smb://anna@10.0.0.2", "smb://anna@10.0.0.2"),
        ] {
            assert_eq!(address(typed).ok().as_deref(), Some(clean), "{typed}");
        }
        for bad in [
            "",
            "smb://",
            "ftp://nas",
            "file:///etc",
            "smb://anna:secret@nas",
            "my nas/share",
            "smb://nas/../x",
            "smb://nas/a?b",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
