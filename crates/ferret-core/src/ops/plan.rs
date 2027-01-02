use super::{
    Clash, Details, Engine, OpRequest, Plan, PlanItem, Stamp, StoredPlan, access, archive, rename,
};
use crate::error::IoContext;
use crate::files::{self, split_name, tree_size, unique_path_avoiding, validate_name};
use crate::journal::Action;
use crate::platform::CloudState;
use crate::task::Ctl;
use crate::{CoreError, Result};
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

impl Stamp {
    pub(crate) fn of(path: &Path) -> Result<Self> {
        let m = std::fs::symlink_metadata(path).at(path)?;
        Ok(Self {
            dev: m.dev(),
            ino: m.ino(),
            file: (!m.is_dir()).then(|| (m.len(), m.mtime(), m.mtime_nsec())),
        })
    }
}

/// Locations that must never be moved, renamed or trashed.
pub fn is_protected(path: &Path) -> bool {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let real = path
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .zip(path.file_name())
        .map_or_else(|| path.to_path_buf(), |(p, n)| p.join(n));
    [path, real.as_path()].into_iter().any(|p| {
        let depth = p.components().count();
        if depth <= 2 {
            return true; // "/" and everything directly in it
        }
        if [
            "/System",
            "/usr",
            "/bin",
            "/sbin",
            "/private/etc",
            "/private/var/db",
        ]
        .iter()
        .any(|s| p.starts_with(s) && !p.starts_with("/usr/local"))
        {
            return true;
        }
        if depth == 3
            && (p.starts_with("/Volumes") || p.starts_with("/Users") || p.starts_with("/private"))
        {
            return true;
        }
        home.as_ref().is_some_and(|h| {
            p == h
                || p.parent() == Some(h.as_path())
                    && p.file_name().is_some_and(|n| {
                        [
                            "Library",
                            "Documents",
                            "Desktop",
                            "Downloads",
                            "Pictures",
                            "Movies",
                            "Music",
                            "Public",
                            ".Trash",
                            ".ssh",
                        ]
                        .iter()
                        .any(|s| n == *s)
                    })
                || p == h.join("Library/Mobile Documents")
        })
    })
}

fn clash_at(path: &Path) -> Option<Clash> {
    let m = std::fs::symlink_metadata(path).ok()?;
    Some(Clash {
        is_dir: m.is_dir(),
        size: m.len(),
        modified: files::unix(m.modified()),
    })
}

fn same_item(a: &Path, b: &Path) -> bool {
    match (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

fn plural(n: usize, verb: &str) -> String {
    format!("{verb} {n} item{}", if n == 1 { "" } else { "s" })
}

/// Drops duplicates and items inside another selected item.
fn outermost(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let set: HashSet<PathBuf> = paths.iter().cloned().collect();
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|p| !p.ancestors().skip(1).any(|a| set.contains(a)) && seen.insert(p.clone()))
        .collect()
}

struct Builder<'a> {
    ctl: &'a Ctl,
    items: Vec<PlanItem>,
    stamps: HashMap<u32, Stamp>,
    targets: HashSet<PathBuf>,
    warnings: Vec<String>,
}

impl Builder<'_> {
    fn push(
        &mut self,
        action: Action,
        source: Option<&Path>,
        target: Option<PathBuf>,
        reason: Option<String>,
    ) -> Result<()> {
        self.ctl.check()?;
        let id = self.items.len() as u32;
        let (mut bytes, mut count) = (0, 0);
        if let Some(src) = source {
            if !src.is_absolute() {
                return Err(CoreError::Invalid("Paths must be absolute.".into()));
            }
            self.stamps.insert(id, Stamp::of(src)?);
            if !matches!(
                action,
                Action::SetTags | Action::SetAccess | Action::MakeAlias
            ) {
                (bytes, count) = tree_size(src, self.ctl)?;
            }
        }
        // A rename that only changes letter case finds the item itself; not a clash.
        let clash = target
            .as_deref()
            .filter(|t| !source.is_some_and(|s| action == Action::Move && same_item(s, t)))
            .and_then(clash_at);
        self.items.push(PlanItem {
            id,
            action,
            source: source.map(Path::to_path_buf),
            target,
            bytes,
            files: count,
            clash,
            reason,
        });
        Ok(())
    }

    /// Adds the creation of `dir` and of the folders above it that are missing.
    fn create_missing(&mut self, dir: &Path, known: &mut HashSet<PathBuf>) -> Result<()> {
        let mut missing: Vec<_> = dir
            .ancestors()
            .take_while(|a| !a.exists())
            .map(Path::to_path_buf)
            .collect();
        missing.reverse();
        for dir in missing {
            if known.insert(dir.clone()) {
                self.push(Action::CreateFolder, None, Some(dir), None)?;
            }
        }
        Ok(())
    }

    /// Target path in `dir`, made unique against other items of this plan.
    fn target(&mut self, dir: &Path, name: &std::ffi::OsStr) -> PathBuf {
        let mut path = dir.join(name);
        if self.targets.contains(&path) {
            path = unique_path_avoiding(&path, |p| self.targets.contains(p));
        }
        self.targets.insert(path.clone());
        path
    }
}

fn name_of(path: &Path) -> Result<&std::ffi::OsStr> {
    path.file_name()
        .ok_or_else(|| CoreError::Protected { path: path.into() })
}

fn require_dir(dir: &Path) -> Result<()> {
    if std::fs::metadata(dir).at(dir)?.is_dir() {
        Ok(())
    } else {
        Err(CoreError::Invalid(format!(
            "“{}” is not a folder.",
            dir.display()
        )))
    }
}

/// `path` itself, or every regular file below it. Links are not followed.
fn files_in(path: &Path, ctl: &Ctl) -> Result<Vec<PathBuf>> {
    if !std::fs::symlink_metadata(path).at(path)?.is_dir() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut out = vec![];
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        ctl.check()?;
        for item in std::fs::read_dir(&dir).at(&dir)? {
            let item = item.at(&dir)?;
            let kind = item.file_type().at(&dir)?;
            if kind.is_dir() {
                stack.push(item.path());
            } else if kind.is_file() && item.file_name() != ".DS_Store" {
                out.push(item.path());
            }
        }
    }
    out.sort();
    Ok(out)
}

fn refuse_inside_itself(source: &Path, dest: &Path) -> Result<()> {
    let real_src = source.canonicalize().at(source)?;
    let real_dest = dest.canonicalize().unwrap_or_else(|_| dest.into());
    let is_link = std::fs::symlink_metadata(source).at(source)?.is_symlink();
    if !is_link && real_dest.starts_with(&real_src) {
        return Err(CoreError::Invalid(format!(
            "“{}” cannot be placed inside itself.",
            source.display()
        )));
    }
    Ok(())
}

fn guard(path: &Path) -> Result<()> {
    if is_protected(path) {
        Err(CoreError::Protected { path: path.into() })
    } else {
        Ok(())
    }
}

impl Engine {
    /// Checks a request and describes exactly what would happen. Changes nothing.
    pub fn plan(&self, request: OpRequest, ctl: &Ctl) -> Result<Plan> {
        let mut b = Builder {
            ctl,
            items: vec![],
            stamps: HashMap::new(),
            targets: HashSet::new(),
            warnings: vec![],
        };
        let mut details = Details::default();
        let title = match request {
            OpRequest::Copy { sources, dest_dir } => {
                require_dir(&dest_dir)?;
                let sources = outermost(sources);
                for s in &sources {
                    refuse_inside_itself(s, &dest_dir)?;
                    let target = b.target(&dest_dir, name_of(s)?);
                    b.push(Action::Copy, Some(s), Some(target), None)?;
                }
                plural(sources.len(), "Copy")
            }
            OpRequest::Duplicate { paths } => {
                let paths = outermost(paths);
                for p in &paths {
                    let name = name_of(p)?.to_string_lossy().into_owned();
                    let (stem, ext) = split_name(&name);
                    let first = p.with_file_name(format!("{stem} copy{ext}"));
                    let target = unique_path_avoiding(&first, |t| b.targets.contains(t));
                    b.targets.insert(target.clone());
                    b.push(Action::Copy, Some(p), Some(target), None)?;
                }
                plural(paths.len(), "Duplicate")
            }
            OpRequest::Move { sources, dest_dir } => {
                require_dir(&dest_dir)?;
                let sources = outermost(sources);
                for s in &sources {
                    guard(s)?;
                    if s.parent() == Some(dest_dir.as_path()) {
                        continue; // already there
                    }
                    refuse_inside_itself(s, &dest_dir)?;
                    let target = b.target(&dest_dir, name_of(s)?);
                    b.push(Action::Move, Some(s), Some(target), None)?;
                }
                plural(b.items.len(), "Move")
            }
            OpRequest::Organize { moves } => {
                let mut new_dirs = HashSet::new();
                for m in &moves {
                    guard(&m.source)?;
                    if m.source.parent() == Some(m.dest_dir.as_path()) {
                        continue;
                    }
                    if m.dest_dir.exists() {
                        require_dir(&m.dest_dir)?;
                        refuse_inside_itself(&m.source, &m.dest_dir)?;
                    } else {
                        if m.dest_dir.starts_with(&m.source) {
                            refuse_inside_itself(&m.source, &m.source)?;
                        }
                        b.create_missing(&m.dest_dir, &mut new_dirs)?;
                    }
                    let target = b.target(&m.dest_dir, name_of(&m.source)?);
                    b.push(
                        Action::Move,
                        Some(&m.source),
                        Some(target),
                        Some(m.reason.clone()),
                    )?;
                }
                plural(moves.len(), "Organize")
            }
            OpRequest::Rename { path, new_name } => {
                guard(&path)?;
                validate_name(&new_name)?;
                if name_of(&path)?.to_string_lossy() == new_name {
                    return Err(CoreError::Invalid("The name is unchanged.".into()));
                }
                let title = format!("Rename to “{new_name}”");
                b.push(
                    Action::Move,
                    Some(&path),
                    Some(path.with_file_name(&new_name)),
                    None,
                )?;
                title
            }
            OpRequest::BulkRename { paths, spec } => {
                for p in &paths {
                    guard(p)?;
                }
                let steps = rename::steps(&paths, &spec)?;
                let sources: HashSet<&PathBuf> = paths.iter().collect();
                for (from, to) in &steps {
                    if from.exists() {
                        b.push(Action::Move, Some(from), Some(to.clone()), None)?;
                    } else {
                        // Second half of a swap: `from` is a temporary name made earlier.
                        b.items.push(PlanItem {
                            id: b.items.len() as u32,
                            action: Action::Move,
                            source: Some(from.clone()),
                            target: Some(to.clone()),
                            bytes: 0,
                            files: 0,
                            clash: None,
                            reason: Some("Finishes a name swap".into()),
                        });
                    }
                    // Names freed earlier in this batch are not clashes.
                    if let Some(last) = b.items.last_mut()
                        && last.target.as_ref().is_some_and(|t| sources.contains(t))
                    {
                        last.clash = None;
                    }
                }
                plural(paths.len(), "Rename")
            }
            OpRequest::NewFolder { parent, name } => {
                require_dir(&parent)?;
                validate_name(&name)?;
                let title = format!("Create folder “{name}”");
                b.push(Action::CreateFolder, None, Some(parent.join(name)), None)?;
                title
            }
            OpRequest::Compress {
                sources,
                dest_dir,
                name,
                password,
            } => {
                if password.as_ref().is_some_and(|p| p.reveal().is_empty()) {
                    return Err(CoreError::Invalid("A password is required.".into()));
                }
                details.password = password;
                require_dir(&dest_dir)?;
                let sources = outermost(sources);
                let name = if name.to_lowercase().ends_with(".zip") {
                    name
                } else {
                    format!("{name}.zip")
                };
                validate_name(&name)?;
                if sources.is_empty() {
                    return Err(CoreError::Invalid("Nothing is selected.".into()));
                }
                let target = dest_dir.join(&name);
                for s in &sources {
                    b.push(Action::Compress, Some(s), Some(target.clone()), None)?;
                }
                format!("Compress to “{name}”")
            }
            OpRequest::Extract {
                archive,
                dest_dir,
                password,
            } => {
                require_dir(&dest_dir)?;
                match archive::lock(&archive, password.as_ref())? {
                    archive::Lock::Needed => return Err(CoreError::PasswordNeeded),
                    archive::Lock::Wrong => return Err(CoreError::WrongPassword),
                    archive::Lock::None | archive::Lock::Open => {}
                }
                details.password = password;
                let name = name_of(&archive)?.to_string_lossy().into_owned();
                let stem = split_name(&name).0.to_owned();
                b.push(
                    Action::Extract,
                    Some(&archive),
                    Some(dest_dir.join(&stem)),
                    None,
                )?;
                format!("Extract “{name}”")
            }
            OpRequest::Trash { paths, reasons } => {
                let paths = outermost(paths);
                for p in &paths {
                    guard(p)?;
                    b.push(Action::Trash, Some(p), None, reasons.get(p).cloned())?;
                }
                plural(paths.len(), "Move to Trash:")
            }
            OpRequest::PutBack { paths } => {
                let (mut new_dirs, mut unknown) = (HashSet::new(), vec![]);
                for p in outermost(paths) {
                    let Some(origin) = self.origin(&p)? else {
                        unknown.push(name_of(&p)?.to_string_lossy().into_owned());
                        continue;
                    };
                    let dir = origin.parent().unwrap_or(&origin);
                    b.create_missing(dir, &mut new_dirs)?;
                    let target = b.target(dir, name_of(&origin)?);
                    b.push(Action::Move, Some(&p), Some(target), None)?;
                }
                let note = match unknown.as_slice() {
                    [] => None,
                    [one] => Some(format!("It is not known where “{one}” was before.")),
                    many => Some(format!(
                        "It is not known where {} items were before.",
                        many.len()
                    )),
                };
                if let Some(note) = note {
                    let note = format!("{note} Drag what you need out of the Trash instead.");
                    if b.items.is_empty() {
                        return Err(CoreError::Invalid(note));
                    }
                    b.warnings.push(note);
                }
                let moved = b.items.iter().filter(|i| i.action == Action::Move).count();
                plural(moved, "Put Back")
            }
            OpRequest::MakeAlias { paths } => {
                for p in &paths {
                    let name = name_of(p)?.to_string_lossy();
                    let taken =
                        |t: &PathBuf| b.targets.contains(t) || std::fs::symlink_metadata(t).is_ok();
                    // The number goes last: what follows the dot is no extension here.
                    let target = std::iter::once(format!("{name} alias"))
                        .chain((2..).map(|n| format!("{name} alias {n}")))
                        .map(|n| p.with_file_name(n))
                        .find(|t| !taken(t))
                        .ok_or_else(|| CoreError::Invalid("No free name was found.".into()))?;
                    b.targets.insert(target.clone());
                    b.push(Action::MakeAlias, Some(p), Some(target), None)?;
                }
                plural(paths.len(), "Make Alias:")
            }
            OpRequest::NewFile {
                parent,
                name,
                template,
            } => {
                require_dir(&parent)?;
                validate_name(&name)?;
                let target = files::unique_path(&parent.join(&name));
                let title = format!("Create “{}”", name_of(&target)?.to_string_lossy());
                b.push(Action::CreateFile, template.as_deref(), Some(target), None)?;
                title
            }
            OpRequest::SetAccess {
                paths,
                access,
                inside,
            } => {
                let paths = if inside { outermost(paths) } else { paths };
                let mut closed = 0;
                for p in &paths {
                    guard(p)?;
                    let (changed, unread) = access::changes(p, &access, inside, ctl)?;
                    closed += unread;
                    if changed.is_empty() {
                        continue;
                    }
                    b.push(Action::SetAccess, Some(p), None, None)?;
                    if let Some(last) = b.items.last_mut() {
                        last.files = changed.len() as u64;
                    }
                }
                if closed > 0 {
                    b.warnings.push(format!(
                        "{closed} folder{} could not be opened. What is inside stays as it is.",
                        if closed == 1 { "" } else { "s" }
                    ));
                }
                if !access.owner.read {
                    b.warnings
                        .push("The owner will not be able to open this any more.".into());
                }
                if b.items.is_empty() {
                    return Err(CoreError::Invalid(
                        "The permissions are already like this.".into(),
                    ));
                }
                details.access = Some((access, inside));
                plural(b.items.len(), "Change permissions:")
            }
            OpRequest::EmptyTrash => {
                let (items, mut errors) = self.in_trash();
                if items.is_empty() {
                    return Err(errors
                        .pop()
                        .unwrap_or_else(|| CoreError::Invalid("The Trash is empty.".into())));
                }
                b.warnings.extend(errors.iter().map(ToString::to_string));
                for p in &items {
                    let in_icloud = p.components().any(|c| c.as_os_str() == "Mobile Documents");
                    let reason = in_icloud.then(|| "Also deleted from iCloud".to_owned());
                    b.push(Action::Delete, Some(p), None, reason)?;
                }
                plural(items.len(), "Empty Trash:")
            }
            OpRequest::SetTags { paths, tags } => {
                if tags
                    .iter()
                    .any(|t| t.name.trim().is_empty() || t.name.contains('\n') || t.color > 7)
                {
                    return Err(CoreError::Invalid(
                        "A tag needs a name and a valid colour.".into(),
                    ));
                }
                for p in &paths {
                    b.push(Action::SetTags, Some(p), None, None)?;
                }
                details.tags = tags;
                plural(paths.len(), "Tag")
            }
            OpRequest::Sync { copies } => {
                for c in &copies {
                    let parent = c.target.parent().unwrap_or(&c.target);
                    require_dir(parent)?;
                    if name_of(&c.source)? != name_of(&c.target)? {
                        return Err(CoreError::Invalid(
                            "Items keep their names when folders are synced.".into(),
                        ));
                    }
                    refuse_inside_itself(&c.source, parent)?;
                    if same_item(&c.source, &c.target) || !b.targets.insert(c.target.clone()) {
                        return Err(CoreError::Invalid(format!(
                            "“{}” cannot be copied onto itself.",
                            c.target.display()
                        )));
                    }
                    b.push(Action::Copy, Some(&c.source), Some(c.target.clone()), None)?;
                }
                plural(copies.len(), "Sync")
            }
            OpRequest::Convert { sources, to } => {
                for s in &sources {
                    to.check(s)?;
                    if files::is_dataless(&std::fs::metadata(s).at(s)?) {
                        return Err(CoreError::Invalid(format!(
                            "Download “{}” from iCloud first.",
                            s.display()
                        )));
                    }
                }
                let mut joined = None;
                let mut work = vec![];
                for s in &sources {
                    if !to.needs_pages() {
                        work.push((s, to.clone(), 1));
                        continue;
                    }
                    let parts = to.parts(self.platform.pdf_pages(s)?)?;
                    let n = parts.len() as u64;
                    work.extend(parts.into_iter().map(|p| (s, p, n)));
                }
                for (s, to, parts) in work {
                    let source_name = name_of(s)?.to_string_lossy().into_owned();
                    let name = to.name(split_name(&source_name).0);
                    validate_name(&name)?;
                    let target = match &joined {
                        Some(t) if to.joins() => PathBuf::clone(t),
                        // The original is never the target, so a free name is used.
                        _ => {
                            let path = unique_path_avoiding(&s.with_file_name(&name), |p| {
                                b.targets.contains(p)
                            });
                            b.targets.insert(path.clone());
                            path
                        }
                    };
                    joined = Some(target.clone());
                    b.push(Action::Convert, Some(s), Some(target), None)?;
                    if let Some(last) = b.items.last_mut() {
                        last.bytes = last.bytes.div_ceil(parts);
                        details.parts.insert(last.id, to);
                    }
                }
                let title = match (&to, &joined) {
                    (super::Conversion::MergePdf { .. }, Some(t)) => {
                        format!("Merge into “{}”", name_of(t)?.to_string_lossy())
                    }
                    (super::Conversion::SplitPdf { .. }, _) => {
                        format!("Split into {} PDFs", b.items.len())
                    }
                    _ => plural(sources.len(), "Convert"),
                };
                details.conversion = Some(to);
                title
            }
            OpRequest::Evict { paths } => {
                let mut left_out = 0;
                for p in outermost(paths) {
                    for file in files_in(&p, ctl)? {
                        match self.platform.cloud_state(&file)? {
                            CloudState::Both => b.push(Action::Evict, Some(&file), None, None)?,
                            CloudState::OnlyInCloud => {}
                            CloudState::Local | CloudState::NotUploaded => left_out += 1,
                        }
                    }
                }
                if left_out > 0 {
                    b.warnings.push(format!(
                        "{} not completely in iCloud and will stay on this Mac.",
                        if left_out == 1 {
                            "1 file is".into()
                        } else {
                            format!("{left_out} files are")
                        }
                    ));
                }
                if b.items.is_empty() {
                    return Err(CoreError::Invalid(
                        "None of these files can be removed from this Mac: they are not completely in iCloud, or not downloaded.".into(),
                    ));
                }
                plural(b.items.len(), "Keep only in iCloud:")
            }
        };
        if b.items.is_empty() {
            return Err(CoreError::Invalid("There is nothing to do.".into()));
        }
        self.add_space_warning(&mut b)?;
        self.add_owner_warning(&mut b);
        let plan = Plan {
            id: uuid::Uuid::new_v4().to_string(),
            title,
            total_bytes: b.items.iter().map(|i| i.bytes).sum(),
            clashes: b.items.iter().filter(|i| i.clash.is_some()).count() as u32,
            warnings: b.warnings,
            items: b.items,
        };
        Ok(self.keep(StoredPlan {
            plan,
            stamps: b.stamps,
            details,
        }))
    }

    fn add_owner_warning(&self, b: &mut Builder<'_>) {
        let names: Vec<String> = b
            .items
            .iter()
            .filter(|i| self.needs_owner(i))
            .filter_map(|i| Some(i.source.as_ref()?.file_name()?.to_string_lossy().into()))
            .collect();
        let who = match names.as_slice() {
            [] => return,
            [one] => format!("“{one}” belongs"),
            many => format!("{} items belong", many.len()),
        };
        b.warnings.push(format!(
            "{who} to the system, as apps from the App Store do. macOS will ask for an administrator's password and make you the owner."
        ));
    }

    /// True when an item can only be moved or deleted after its owner was changed.
    pub(super) fn needs_owner(&self, item: &PlanItem) -> bool {
        let Some(path) = &item.source else {
            return false;
        };
        // In a folder that cannot be changed, another owner of the item would not help.
        let reachable = path
            .parent()
            .is_some_and(|p| rustix::fs::access(p, rustix::fs::Access::WRITE_OK).is_ok());
        reachable
            && match item.action {
                Action::Trash => self.platform.is_foreign(path, false),
                Action::Delete => self.platform.is_foreign(path, true),
                _ => false,
            }
    }

    fn add_space_warning(&self, b: &mut Builder<'_>) -> Result<()> {
        let mut need = 0;
        let mut dir = None;
        for item in &b.items {
            let (Some(src), Some(target)) = (&item.source, &item.target) else {
                continue;
            };
            let Some(existing) = target.ancestors().skip(1).find(|a| a.exists()) else {
                continue;
            };
            if !src.exists() {
                continue;
            }
            let same = self.platform.same_volume(src, existing)?;
            let writes = match item.action {
                Action::Copy | Action::Move => !same,
                Action::Compress | Action::Extract | Action::Convert | Action::CreateFile => true,
                _ => false,
            };
            if writes {
                need += item.bytes;
                dir = Some(existing.to_path_buf());
            }
            if item.action == Action::Move && !same {
                let note = "This moves items to another volume. Each is copied and verified before the original is removed.";
                if !b.warnings.iter().any(|w| w == note) {
                    b.warnings.push(note.into());
                }
            }
        }
        if let Some(dir) = dir
            && let Ok(free) = free_space(&dir)
            && free < need
        {
            b.warnings
                .push("The destination may not have enough free space.".into());
        }
        Ok(())
    }
}

/// Bytes available on the volume that holds `dir`.
pub fn free_space(dir: &Path) -> Result<u64> {
    let s = rustix::fs::statvfs(dir).map_err(|e| CoreError::io(dir, e.into()))?;
    Ok(s.f_bavail.saturating_mul(s.f_frsize))
}
