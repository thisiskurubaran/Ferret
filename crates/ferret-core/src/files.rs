//! Reading directories and file metadata.

use crate::error::IoContext;
use crate::task::{Ctl, on_walkers};
use crate::{CoreError, Result, tags};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs::Metadata;
use std::os::darwin::fs::MetadataExt as DarwinMetadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use ts_rs::TS;

const UF_HIDDEN: u32 = 0x8000;
const SF_DATALESS: u32 = 0x4000_0000;

/// Broad type of a file, used for filters and icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
#[repr(u8)]
pub enum FileKind {
    /// Plain folder.
    Folder = 0,
    /// Application bundle.
    App = 1,
    /// Text, office and similar documents.
    Document = 2,
    /// PDF.
    Pdf = 3,
    /// Picture.
    Image = 4,
    /// Movie.
    Video = 5,
    /// Sound.
    Audio = 6,
    /// Source code and configuration.
    Code = 7,
    /// Compressed archive or disk image.
    Archive = 8,
    /// Anything else.
    Other = 9,
}

impl FileKind {
    /// Rebuilds a kind stored as a number.
    pub fn from_u8(v: u8) -> Self {
        use FileKind::*;
        *[
            Folder, App, Document, Pdf, Image, Video, Audio, Code, Archive,
        ]
        .get(v as usize)
        .unwrap_or(&Other)
    }

    /// Classifies a path by extension.
    pub fn of(path: &Path, is_dir: bool) -> Self {
        let ext = extension(path);
        if is_dir {
            return if ext == "app" {
                Self::App
            } else {
                Self::Folder
            };
        }
        match ext.as_str() {
            "pdf" => Self::Pdf,
            "txt" | "md" | "markdown" | "rtf" | "doc" | "docx" | "odt" | "pages" | "xls"
            | "xlsx" | "ods" | "numbers" | "csv" | "tsv" | "ppt" | "pptx" | "odp" | "key"
            | "epub" | "tex" | "log" | "eml" => Self::Document,
            "jpg" | "jpeg" | "png" | "gif" | "heic" | "heif" | "webp" | "tif" | "tiff" | "bmp"
            | "svg" | "raw" | "dng" | "cr2" | "nef" | "psd" | "ico" | "icns" | "avif" => {
                Self::Image
            }
            "mp4" | "mov" | "m4v" | "mkv" | "avi" | "webm" | "mpg" | "mpeg" => Self::Video,
            "mp3" | "m4a" | "wav" | "aiff" | "aif" | "flac" | "ogg" | "opus" | "aac" => Self::Audio,
            "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "py" | "rb" | "go" | "java"
            | "kt" | "swift" | "c" | "h" | "cc" | "cpp" | "hpp" | "m" | "mm" | "cs" | "php"
            | "sh" | "zsh" | "bash" | "fish" | "pl" | "lua" | "sql" | "html" | "htm" | "css"
            | "scss" | "less" | "json" | "yaml" | "yml" | "toml" | "xml" | "ini" | "conf"
            | "gradle" | "dart" | "vue" | "svelte" | "r" | "ex" | "exs" | "erl" | "hs" | "ml"
            | "scala" | "clj" | "zig" | "nix" | "tf" | "proto" | "graphql" | "ipynb" | "plist" => {
                Self::Code
            }
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "dmg" | "pkg" | "iso" => {
                Self::Archive
            }
            _ => Self::Other,
        }
    }

    /// Kinds that hold a person's own work. Cleanup never pre-selects these.
    pub fn is_personal(self) -> bool {
        matches!(
            self,
            Self::Document | Self::Pdf | Self::Image | Self::Video | Self::Audio
        )
    }
}

/// Lower-cased extension without the dot, or an empty string.
pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// One item in a folder.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Entry {
    /// Absolute path.
    pub path: PathBuf,
    /// Display name.
    pub name: String,
    /// Broad type.
    pub kind: FileKind,
    /// True for folders, including packages.
    pub is_dir: bool,
    /// True when the folder should be opened as a single item (for example an app).
    pub is_package: bool,
    /// True for symbolic links.
    pub is_symlink: bool,
    /// True for aliases made by Finder or Ferret.
    pub is_alias: bool,
    /// True when hidden by a leading dot or by its flag.
    pub hidden: bool,
    /// True when the contents are only in iCloud.
    pub in_cloud_only: bool,
    /// Size in bytes (0 for folders).
    pub size: u64,
    /// Modification time, Unix seconds.
    pub modified: i64,
    /// Creation time, Unix seconds.
    pub created: i64,
    /// Finder tags.
    pub tags: Vec<tags::Tag>,
}

/// Details for Get Info.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FileInfo {
    /// Basic fields.
    pub entry: Entry,
    /// Permission bits, for example `rwxr-xr-x`.
    pub permissions: String,
    /// The same bits as a number.
    pub mode: u32,
    /// True when the user is the owner, who may change the permissions.
    pub owned: bool,
    /// Numeric owner.
    pub uid: u32,
    /// Numeric group.
    pub gid: u32,
    /// Last access, Unix seconds.
    pub accessed: i64,
    /// Target of a symbolic link.
    pub link_target: Option<PathBuf>,
    /// Space used on disk.
    pub allocated: u64,
    /// Pages where a downloaded file came from.
    pub where_from: Vec<String>,
    /// True when this process may write to the item.
    pub writable: bool,
}

/// Converts a system time to Unix seconds.
pub fn unix(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// Current time in Unix seconds.
pub fn now() -> i64 {
    unix(Ok(SystemTime::now()))
}

/// True when the contents are not on this Mac. Reading such a file would download it.
pub fn is_dataless(meta: &Metadata) -> bool {
    meta.st_flags() & SF_DATALESS != 0
}

/// True when a name or its flags mark it hidden.
pub fn is_hidden(path: &Path, meta: &Metadata) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        || meta.st_flags() & UF_HIDDEN != 0
}

/// True for alias files, which lead to their original even after it was moved.
pub fn is_alias(path: &Path, meta: &Metadata) -> bool {
    const FLAG: u8 = 0x80;
    // The flags are in bytes 8 and 9 of what Finder notes about a file.
    meta.is_file()
        && xattr::get(path, "com.apple.FinderInfo")
            .ok()
            .flatten()
            .and_then(|info| info.get(8).copied())
            .is_some_and(|flags| flags & FLAG != 0)
}

/// True for packages in which an app keeps its own files, such as a photo library. What is
/// inside is of no use on its own.
pub fn is_sealed(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "app"
            | "photoslibrary"
            | "photolibrary"
            | "migratedphotolibrary"
            | "aplibrary"
            | "musiclibrary"
            | "tvlibrary"
            | "imovielibrary"
            | "fcpbundle"
            | "theater"
            | "band"
            | "logicx"
            | "sparsebundle"
    )
}

fn is_package_name(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "app"
            | "bundle"
            | "framework"
            | "plugin"
            | "kext"
            | "prefpane"
            | "photoslibrary"
            | "musiclibrary"
            | "tvlibrary"
            | "imovielibrary"
            | "xcodeproj"
            | "xcworkspace"
            | "playground"
            | "rtfd"
            | "pages"
            | "numbers"
            | "key"
            | "band"
            | "logicx"
            | "fcpbundle"
            | "sparsebundle"
            | "xcarchive"
            | "saver"
            | "qlgenerator"
    )
}

impl Entry {
    /// Reads one path without following symbolic links.
    pub fn read(path: &Path) -> Result<Self> {
        let meta = std::fs::symlink_metadata(path).at(path)?;
        Ok(Self::from_meta(path, &meta))
    }

    fn from_meta(path: &Path, meta: &Metadata) -> Self {
        let is_symlink = meta.file_type().is_symlink();
        let is_dir = if is_symlink {
            std::fs::metadata(path).is_ok_and(|m| m.is_dir())
        } else {
            meta.is_dir()
        };
        Self {
            name: path
                .file_name()
                .map_or_else(|| "/".into(), |n| n.to_string_lossy().into_owned()),
            kind: FileKind::of(path, is_dir),
            is_dir,
            is_package: is_dir && is_package_name(path),
            is_symlink,
            is_alias: is_alias(path, meta),
            hidden: is_hidden(path, meta),
            in_cloud_only: is_dataless(meta),
            size: if is_dir { 0 } else { meta.len() },
            modified: unix(meta.modified()),
            created: unix(meta.created()),
            tags: tags::read(path).unwrap_or_default(),
            path: path.to_path_buf(),
        }
    }
}

/// Lists a folder. Items that vanish or cannot be read are left out.
pub fn list_dir(dir: &Path, show_hidden: bool) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir).at(dir)? {
        let item = item.at(dir)?;
        let path = item.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !show_hidden && is_hidden(&path, &meta) {
            continue;
        }
        out.push(Entry::from_meta(&path, &meta));
    }
    Ok(out)
}

/// Reads everything Get Info shows, except folder totals (see [`tree_size`]).
pub fn info(path: &Path) -> Result<FileInfo> {
    let meta = std::fs::symlink_metadata(path).at(path)?;
    let mode = meta.mode();
    let permissions = (0..9)
        .rev()
        .map(|bit| {
            if mode & (1 << bit) != 0 {
                ['x', 'w', 'r'][bit % 3]
            } else {
                '-'
            }
        })
        .collect();
    let where_from = xattr::get(path, "com.apple.metadata:kMDItemWhereFroms")
        .ok()
        .flatten()
        .and_then(|raw| plist::from_bytes::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    Ok(FileInfo {
        entry: Entry::from_meta(path, &meta),
        permissions,
        mode: mode & 0o7777,
        owned: meta.uid() == rustix::process::getuid().as_raw(),
        uid: meta.uid(),
        gid: meta.gid(),
        accessed: unix(meta.accessed()),
        link_target: std::fs::read_link(path).ok(),
        allocated: meta.blocks() * 512,
        where_from,
        writable: rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_ok(),
    })
}

/// Bytes and number of files below `path`, never following symbolic links.
pub fn tree_size(path: &Path, ctl: &Ctl) -> Result<(u64, u64)> {
    fn below(dir: &Path, ctl: &Ctl) -> (u64, u64) {
        let (mut bytes, mut files) = (0, 0);
        let mut folders = Vec::new();
        for item in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if ctl.is_cancelled() {
                return (0, 0);
            }
            let Ok(meta) = item.metadata() else { continue };
            if meta.is_dir() {
                folders.push(item.path());
            } else {
                bytes += meta.len();
                files += 1;
            }
        }
        let inside = folders
            .par_iter()
            .map(|f| below(f, ctl))
            .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        (bytes + inside.0, files + inside.1)
    }
    let meta = std::fs::symlink_metadata(path).at(path)?;
    if !meta.is_dir() {
        return Ok((meta.len(), 1));
    }
    let (bytes, files) = on_walkers(|| below(path, ctl));
    ctl.check()?;
    Ok((bytes, files))
}

/// Splits `name.ext` so a counter can go before the extension.
pub fn split_name(name: &str) -> (&str, &str) {
    for double in [".tar.gz", ".tar.bz2", ".tar.xz"] {
        if name.len() > double.len() && name.to_lowercase().ends_with(double) {
            return name.split_at(name.len() - double.len());
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// Returns `path`, or the first free `name 2.ext`, `name 3.ext`, … next to it.
pub fn unique_path(path: &Path) -> PathBuf {
    unique_path_avoiding(path, |_| false)
}

/// Like [`unique_path`], also skipping names for which `taken` is true.
pub fn unique_path_avoiding(path: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let free = |p: &Path| std::fs::symlink_metadata(p).is_err() && !taken(p);
    if free(path) {
        return path.to_path_buf();
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (stem, ext) = split_name(&name);
    (2u32..)
        .map(|n| path.with_file_name(format!("{stem} {n}{ext}")))
        .find(|p| free(p))
        .unwrap_or_else(|| path.to_path_buf())
}

/// Checks a file name typed by a person.
pub fn validate_name(name: &str) -> Result<()> {
    let problem = if name.trim().is_empty() {
        "A name is required."
    } else if name == "." || name == ".." {
        "This name is reserved."
    } else if name.contains('/') || name.contains('\0') {
        "Names cannot contain “/”."
    } else if name.len() > 255 {
        "This name is too long."
    } else {
        return Ok(());
    };
    Err(CoreError::Invalid(problem.into()))
}
