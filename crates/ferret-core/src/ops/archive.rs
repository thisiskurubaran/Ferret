//! Creating zip archives and unpacking zip, tar and gzip safely.

use super::Secret;
use crate::error::IoContext;
use crate::files::extension;
use crate::task::Ctl;
use crate::{CoreError, Result};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use ts_rs::TS;
use zip::result::ZipError;
use zip::write::FileOptions;
use zip::{AesMode, ZipArchive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Zip,
    Tar,
    TarGz,
    Gz,
}

impl Format {
    pub fn of(path: &Path) -> Result<Self> {
        let name = path.to_string_lossy().to_lowercase();
        match extension(path).as_str() {
            "zip" => Ok(Self::Zip),
            "tar" => Ok(Self::Tar),
            "tgz" => Ok(Self::TarGz),
            "gz" if name.ends_with(".tar.gz") => Ok(Self::TarGz),
            "gz" => Ok(Self::Gz),
            _ => Err(CoreError::Archive(
                "Ferret can extract zip, tar, tar.gz and gz files.".into(),
            )),
        }
    }
}

fn bad(e: impl std::fmt::Display) -> CoreError {
    CoreError::Archive(e.to_string())
}

fn zip_error(e: ZipError) -> CoreError {
    match e {
        ZipError::InvalidPassword => CoreError::WrongPassword,
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => CoreError::PasswordNeeded,
        e => bad(e),
    }
}

type Zip = ZipArchive<BufReader<File>>;

fn open_zip(path: &Path) -> Result<Zip> {
    ZipArchive::new(BufReader::new(File::open(path).at(path)?)).map_err(zip_error)
}

fn entry<'a>(
    zip: &'a mut Zip,
    i: usize,
    password: Option<&Secret>,
) -> Result<zip::read::ZipFile<'a, BufReader<File>>> {
    match password {
        Some(p) => zip.by_index_decrypt(i, p.reveal().as_bytes()),
        None => zip.by_index(i),
    }
    .map_err(zip_error)
}

/// Whether a password opens an archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Lock {
    /// The archive has no password.
    None,
    /// It has one, and none was given.
    Needed,
    /// The given one is wrong.
    Wrong,
    /// The given one fits.
    Open,
}

/// Checks a password with the smallest encrypted file of the archive.
pub fn lock(archive: &Path, password: Option<&Secret>) -> Result<Lock> {
    if Format::of(archive)? != Format::Zip {
        return Ok(Lock::None);
    }
    let mut zip = open_zip(archive)?;
    let mut smallest = None;
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).map_err(zip_error)?;
        if e.encrypted() && smallest.is_none_or(|(size, _)| e.size() < size) {
            smallest = Some((e.size(), i));
        }
    }
    let Some((size, i)) = smallest else {
        return Ok(Lock::None);
    };
    if password.is_none() {
        return Ok(Lock::Needed);
    }
    let mut file = match entry(&mut zip, i, password) {
        Ok(f) => f,
        Err(CoreError::WrongPassword) => return Ok(Lock::Wrong),
        Err(e) => return Err(e),
    };
    // The quick check of old archives lets 1 of 256 wrong passwords pass. Reading the file
    // finds those, unless it is so large that the user would have to wait.
    let read = size > 64 << 20 || std::io::copy(&mut file, &mut std::io::sink()).is_ok();
    Ok(if read { Lock::Open } else { Lock::Wrong })
}

/// Copies while checking for cancellation and a size limit.
fn pump(
    from: &mut dyn Read,
    to: &mut dyn Write,
    path: &Path,
    budget: &mut u64,
    ctl: &Ctl,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<()> {
    let mut buf = vec![0u8; 256 << 10];
    loop {
        ctl.check()?;
        let n = from.read(&mut buf).map_err(bad)?;
        if n == 0 {
            return Ok(());
        }
        *budget = budget.checked_sub(n as u64).ok_or_else(|| {
            CoreError::Archive("The contents are larger than the free space.".into())
        })?;
        to.write_all(&buf[..n]).at(path)?;
        on_bytes(n as u64);
    }
}

/// Writes `sources` to a new zip file at `out`, then reads it back to verify it.
pub(super) fn compress(
    sources: &[PathBuf],
    out: &Path,
    password: Option<&Secret>,
    ctl: &Ctl,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .read(true)
        .create_new(true)
        .open(out)
        .at(out)?;
    let mut zip = zip::ZipWriter::new(BufWriter::new(file));
    let mut used = std::collections::HashSet::new();
    for source in sources {
        let base = source
            .file_name()
            .ok_or_else(|| CoreError::Protected {
                path: source.clone(),
            })?
            .to_string_lossy()
            .into_owned();
        let mut name = base.clone();
        let mut n = 2;
        while !used.insert(name.clone()) {
            let (stem, ext) = crate::files::split_name(&base);
            name = format!("{stem} {n}{ext}");
            n += 1;
        }
        add(&mut zip, source, &name, password, ctl, on_bytes)?;
    }
    let file = zip.finish().map_err(bad)?.into_inner().map_err(bad)?;
    file.sync_all().at(out)?;
    let mut check = open_zip(out)?;
    for i in 0..check.len() {
        ctl.check()?;
        // Reading to the end checks the CRC of each entry.
        let mut item = entry(&mut check, i, password)?;
        if password.is_some() && !item.is_dir() && !item.encrypted() {
            return Err(bad("an item was not encrypted"));
        }
        std::io::copy(&mut item, &mut std::io::sink()).map_err(bad)?;
    }
    Ok(())
}

fn add(
    zip: &mut zip::ZipWriter<BufWriter<File>>,
    path: &Path,
    name: &str,
    password: Option<&Secret>,
    ctl: &Ctl,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<()> {
    ctl.check()?;
    let meta = std::fs::symlink_metadata(path).at(path)?;
    let plain = FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(meta.len() >= u32::MAX as u64)
        .unix_permissions(meta.permissions().mode() & 0o777);
    let options = match password {
        Some(p) => plain.with_aes_encryption(AesMode::Aes256, p.reveal()),
        None => plain,
    };
    if meta.is_symlink() {
        let target = std::fs::read_link(path).at(path)?;
        zip.add_symlink(name, target.to_string_lossy(), options)
            .map_err(bad)
    } else if meta.is_dir() {
        zip.add_directory(name, plain).map_err(bad)?;
        let mut items: Vec<_> = std::fs::read_dir(path)
            .at(path)?
            .collect::<std::io::Result<_>>()
            .at(path)?;
        items.sort_by_key(std::fs::DirEntry::file_name);
        for item in items {
            let child = format!("{name}/{}", item.file_name().to_string_lossy());
            add(zip, &item.path(), &child, password, ctl, on_bytes)?;
        }
        Ok(())
    } else if meta.is_file() {
        zip.start_file(name, options).map_err(bad)?;
        let mut budget = u64::MAX;
        pump(
            &mut File::open(path).at(path)?,
            zip,
            path,
            &mut budget,
            ctl,
            on_bytes,
        )
    } else {
        Err(CoreError::Invalid(format!(
            "“{}” is a special file and cannot be compressed.",
            path.display()
        )))
    }
}

/// Joins an archive path below `root`, refusing anything that would escape it.
fn safe_join(root: &Path, name: &Path) -> Result<PathBuf> {
    let mut out = root.to_path_buf();
    for part in name.components() {
        match part {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => {
                return Err(CoreError::Archive(format!(
                    "“{}” points outside the archive. Nothing was extracted.",
                    name.display()
                )));
            }
        }
    }
    Ok(out)
}

/// A link is allowed only when it stays inside the extracted folder.
fn link_stays_inside(root: &Path, link: &Path, target: &Path) -> bool {
    let Some(parent) = link.parent().and_then(|p| p.strip_prefix(root).ok()) else {
        return false;
    };
    let mut depth = parent.components().count() as i64;
    for part in target.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            _ => return false,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

struct Unpacker<'a> {
    root: &'a Path,
    ctl: &'a Ctl,
    budget: u64,
    on_bytes: &'a mut dyn FnMut(u64),
    links: Vec<(PathBuf, PathBuf)>,
    skipped: Vec<PathBuf>,
}

impl Unpacker<'_> {
    fn dir(&self, name: &Path) -> Result<()> {
        let path = safe_join(self.root, name)?;
        std::fs::create_dir_all(&path).at(&path)
    }

    fn file(&mut self, name: &Path, mode: Option<u32>, from: &mut dyn Read) -> Result<()> {
        let path = safe_join(self.root, name)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .at(&path)?;
        pump(
            from,
            &mut out,
            &path,
            &mut self.budget,
            self.ctl,
            self.on_bytes,
        )?;
        if let Some(mode) = mode {
            // Never set-uid or set-gid, and always readable by the owner.
            let perms = std::fs::Permissions::from_mode(mode & 0o777 | 0o600);
            std::fs::set_permissions(&path, perms).at(&path)?;
        }
        Ok(())
    }

    fn link(&mut self, name: &Path, target: PathBuf) -> Result<()> {
        let path = safe_join(self.root, name)?;
        // Such a link could lead later writes elsewhere, so it is left out and reported.
        if !link_stays_inside(self.root, &path, &target) {
            self.skipped.push(name.to_path_buf());
            return Ok(());
        }
        self.links.push((path, target));
        Ok(())
    }

    /// Links are made last so no file can be written through one.
    fn finish(self) -> Result<Vec<PathBuf>> {
        for (path, target) in self.links {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).at(parent)?;
            }
            std::os::unix::fs::symlink(target, &path).at(&path)?;
        }
        Ok(self.skipped)
    }
}

/// Unpacks `archive` into the new folder `root`. Returns links that were left out
/// because they point outside it.
pub(super) fn extract(
    archive: &Path,
    root: &Path,
    password: Option<&Secret>,
    ctl: &Ctl,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir(root).at(root)?;
    // Leave some room so a hostile archive cannot fill the disk.
    let budget = super::plan::free_space(root)?.saturating_sub(512 << 20);
    let mut un = Unpacker {
        root,
        ctl,
        budget,
        on_bytes,
        links: vec![],
        skipped: vec![],
    };
    let file = BufReader::new(File::open(archive).at(archive)?);
    match Format::of(archive)? {
        Format::Zip => {
            let mut zip = open_zip(archive)?;
            for i in 0..zip.len() {
                let mut entry = entry(&mut zip, i, password)?;
                let name = PathBuf::from(entry.name().map_err(bad)?.as_ref() as &str);
                if name.starts_with("__MACOSX") {
                    continue; // resource forks written by other tools
                }
                if entry.is_dir() {
                    un.dir(&name)?;
                } else if entry.is_symlink() {
                    let mut target = String::new();
                    (&mut entry)
                        .take(4096)
                        .read_to_string(&mut target)
                        .map_err(bad)?;
                    un.link(&name, target.into())?;
                } else {
                    let mode = entry.unix_mode();
                    un.file(&name, mode, &mut entry)?;
                }
            }
        }
        Format::Tar => untar(&mut un, file)?,
        Format::TarGz => untar(&mut un, flate2::bufread::MultiGzDecoder::new(file))?,
        Format::Gz => {
            let stem = archive.file_stem().unwrap_or_default().to_owned();
            un.file(
                Path::new(&stem),
                None,
                &mut flate2::bufread::MultiGzDecoder::new(file),
            )?;
        }
    }
    let skipped = un.finish()?;
    keep_quarantine(archive, root)?;
    Ok(skipped)
}

fn untar(un: &mut Unpacker<'_>, from: impl Read) -> Result<()> {
    let mut tar = tar::Archive::new(from);
    for entry in tar.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        let name = entry.path().map_err(bad)?.into_owned();
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            un.dir(&name)?;
        } else if kind.is_symlink() {
            let target = entry
                .link_name()
                .map_err(bad)?
                .ok_or_else(|| CoreError::Archive("A link has no target.".into()))?
                .into_owned();
            un.link(&name, target)?;
        } else if kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse() {
            let mode = entry.header().mode().ok();
            un.file(&name, mode, &mut entry)?;
        } else if kind.is_hard_link() {
            return Err(CoreError::Archive(
                "Archives with hard links are not supported.".into(),
            ));
        }
    }
    Ok(())
}

/// Passes the download warning on to extracted files so Gatekeeper still checks them.
fn keep_quarantine(archive: &Path, root: &Path) -> Result<()> {
    const ATTR: &str = "com.apple.quarantine";
    let Some(value) = xattr::get(archive, ATTR).at(archive)? else {
        return Ok(());
    };
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = std::fs::symlink_metadata(&path).at(&path)?;
        if meta.is_symlink() {
            continue;
        }
        xattr::set(&path, ATTR, &value).at(&path)?;
        if meta.is_dir() {
            for item in std::fs::read_dir(&path).at(&path)? {
                stack.push(item.at(&path)?.path());
            }
        }
    }
    Ok(())
}
