//! Checksums, to compare a download with what its maker published.

use crate::error::IoContext;
use crate::task::Ctl;
use crate::{CoreError, Result, files};
use serde::Serialize;
use sha2::{Digest, Sha256, Sha512};
use std::io::Read;
use std::path::Path;
use ts_rs::TS;

/// Checksums of one file, in lower-case hexadecimal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Checksums {
    /// SHA-256, the most common one.
    pub sha256: String,
    /// SHA-512.
    pub sha512: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads the whole file and returns its checksums.
pub fn of(path: &Path, ctl: &Ctl) -> Result<Checksums> {
    let meta = std::fs::metadata(path).at(path)?;
    if !meta.is_file() {
        return Err(CoreError::Invalid("Only files have a checksum.".into()));
    }
    if files::is_dataless(&meta) {
        return Err(CoreError::Invalid(
            "Download this file from iCloud first.".into(),
        ));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut file = std::fs::File::open(path).at(path)?;
    let (mut short, mut long) = (Sha256::new(), Sha512::new());
    let mut buf = vec![0; 1 << 20];
    let mut done = 0;
    loop {
        ctl.check()?;
        let n = file.read(&mut buf).at(path)?;
        if n == 0 {
            break;
        }
        // Both read the same piece, so doing it side by side takes only as long as one.
        rayon::join(|| short.update(&buf[..n]), || long.update(&buf[..n]));
        done += n as u64;
        ctl.report(done, meta.len(), name.as_ref());
    }
    Ok(Checksums {
        sha256: hex(&short.finalize()),
        sha512: hex(&long.finalize()),
    })
}
