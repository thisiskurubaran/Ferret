use super::copy::{self, Copier, rename_no_replace};
use super::{
    ClashPolicy, Confirmation, Conversion, Details, Engine, Outcome, PlanItem, Stamp, access,
    archive,
};
use crate::error::IoContext;
use crate::files::unique_path;
use crate::journal::{Action, BatchState, Step, StepState};
use crate::platform::{Checkpoint, CloudState};
use crate::tags::{self, Tag};
use crate::task::Ctl;
use crate::{CoreError, Result};
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Names of unfinished results start with this, so they are easy to recognise.
pub(super) const PARTIAL_PREFIX: &str = ".ferret-partial-";

fn partial_for(target: &Path) -> PathBuf {
    target.with_file_name(format!("{PARTIAL_PREFIX}{}", uuid::Uuid::new_v4()))
}

/// Summary of a result, used to notice changes before undoing.
fn fingerprint(path: &Path) -> Result<String> {
    fn walk(path: &Path, sum: &mut (u64, u64, i128)) -> Result<()> {
        let m = std::fs::symlink_metadata(path).at(path)?;
        sum.0 += 1;
        if m.is_dir() {
            for item in std::fs::read_dir(path).at(path)? {
                let item = item.at(path)?;
                if item.file_name() != ".DS_Store" {
                    walk(&item.path(), sum)?;
                }
            }
        } else {
            sum.1 += m.len();
            sum.2 = sum
                .2
                .max(m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128);
        }
        Ok(())
    }
    let mut sum = (0, 0, 0);
    walk(path, &mut sum)?;
    Ok(format!("{}:{}:{}", sum.0, sum.1, sum.2))
}

/// Fails when the source is not what the preview showed.
fn unchanged(item: &PlanItem, stamps: &HashMap<u32, Stamp>) -> Result<()> {
    if let (Some(src), Some(stamp)) = (&item.source, stamps.get(&item.id))
        && Stamp::of(src)? != *stamp
    {
        return Err(CoreError::Changed { path: src.clone() });
    }
    Ok(())
}

struct Run<'a> {
    engine: &'a Engine,
    batch: i64,
    ctl: &'a Ctl,
    total: u64,
    done: u64,
    notes: Vec<String>,
    details: Details,
}

impl Run<'_> {
    /// Runs `work` as a journaled step. On failure the partial result is removed.
    fn step<T>(
        &mut self,
        action: Action,
        src: Option<&Path>,
        dst: Option<&Path>,
        partial: Option<&Path>,
        meta: Option<&str>,
        work: impl FnOnce(&mut Self, i64) -> Result<T>,
    ) -> Result<T> {
        let journal = &self.engine.journal;
        let step = journal.start_step(self.batch, action, src, dst, partial, meta)?;
        match work(self, step) {
            Ok(v) => {
                journal.set_step(step, StepState::Done, None)?;
                Ok(v)
            }
            Err(e) => {
                if let Some(p) = partial {
                    copy::remove_partial(p)?;
                }
                // A verified copy that is already in place stays undoable.
                let placed = action == Action::Move
                    && partial.is_some()
                    && dst.is_some_and(|d| std::fs::symlink_metadata(d).is_ok())
                    && self
                        .engine
                        .journal
                        .steps(self.batch)?
                        .iter()
                        .any(|s| s.id == step && s.state == StepState::Placed);
                let state = if placed {
                    StepState::Placed
                } else {
                    StepState::Failed
                };
                journal.set_step(step, state, Some(&e.to_string()))?;
                Err(e)
            }
        }
    }

    fn progress(&mut self, bytes: u64, path: &Path) {
        self.done += bytes;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.ctl.report(self.done, self.total, name);
    }

    fn trash(&mut self, path: &Path) -> Result<PathBuf> {
        // Tells the item from another one that gets its name in the Trash later.
        let inode = std::fs::symlink_metadata(path).at(path)?.ino().to_string();
        let meta = Some(inode.as_str());
        self.step(Action::Trash, Some(path), None, None, meta, |r, step| {
            let landed = r.engine.platform.trash(path)?;
            r.engine.journal.set_result(step, Some(&landed), None)?;
            Ok(landed)
        })
    }

    fn create_folder(&mut self, path: &Path) -> Result<()> {
        self.step(
            Action::CreateFolder,
            None,
            Some(path),
            None,
            None,
            |_, _| std::fs::create_dir(path).at(path),
        )
    }

    fn copy(&mut self, src: &Path, dst: &Path) -> Result<()> {
        let partial = partial_for(dst);
        self.step(
            Action::Copy,
            Some(src),
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                r.copy_to_place(src, dst, &partial)?;
                r.engine
                    .journal
                    .set_result(step, None, Some(&fingerprint(dst)?))
            },
        )
    }

    fn copy_to_place(
        &mut self,
        src: &Path,
        dst: &Path,
        partial: &Path,
    ) -> Result<Vec<copy::Copied>> {
        let platform = self.engine.platform.clone();
        let ctl = self.ctl;
        let mut on_bytes = |n| self.progress(n, src);
        let mut copier = Copier {
            platform: &*platform,
            ctl,
            on_bytes: &mut on_bytes,
            manifest: vec![],
        };
        copier.copy(src, partial)?;
        let manifest = copier.manifest;
        platform.checkpoint(Checkpoint::BeforePlace);
        rename_no_replace(partial, dst)?;
        platform.checkpoint(Checkpoint::AfterPlace);
        Ok(manifest)
    }

    fn move_item(&mut self, src: &Path, dst: &Path) -> Result<()> {
        self.move_to(src, dst)?;
        self.engine.journal.set_returned(src)
    }

    fn move_to(&mut self, src: &Path, dst: &Path) -> Result<()> {
        let parent = dst.parent().unwrap_or(dst);
        if self.engine.platform.same_volume(src, parent)? {
            return self.step(Action::Move, Some(src), Some(dst), None, None, |_, _| {
                rename_no_replace(src, dst)
            });
        }
        let partial = partial_for(dst);
        self.step(
            Action::Move,
            Some(src),
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                let manifest = r.copy_to_place(src, dst, &partial)?;
                r.engine.journal.set_step(step, StepState::Placed, None)?;
                r.engine.platform.checkpoint(Checkpoint::BeforeRemoveSource);
                copy::remove_copied(&manifest)
            },
        )
    }

    fn compress(&mut self, sources: &[PathBuf], dst: &Path) -> Result<()> {
        let partial = partial_for(dst);
        self.step(
            Action::Compress,
            None,
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                let ctl = r.ctl;
                let password = r.details.password.clone();
                let mut on_bytes = |n| r.progress(n, dst);
                archive::compress(sources, &partial, password.as_ref(), ctl, &mut on_bytes)?;
                rename_no_replace(&partial, dst)?;
                r.engine
                    .journal
                    .set_result(step, None, Some(&fingerprint(dst)?))
            },
        )
    }

    fn extract(&mut self, src: &Path, dst: &Path) -> Result<()> {
        let partial = partial_for(dst);
        self.step(
            Action::Extract,
            Some(src),
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                let ctl = r.ctl;
                let password = r.details.password.clone();
                let mut on_bytes = |n| r.progress(n, dst);
                let skipped =
                    archive::extract(src, &partial, password.as_ref(), ctl, &mut on_bytes)?;
                r.notes.extend(skipped.iter().map(|l| {
                    format!(
                        "The link “{}” points outside the archive and was left out.",
                        l.display()
                    )
                }));
                rename_no_replace(&partial, dst)?;
                r.engine
                    .journal
                    .set_result(step, None, Some(&fingerprint(dst)?))
            },
        )
    }

    fn convert(&mut self, id: u32, sources: &[PathBuf], dst: &Path) -> Result<()> {
        let to = self
            .details
            .parts
            .get(&id)
            .cloned()
            .ok_or_else(|| CoreError::Invalid("The plan has no conversion.".into()))?;
        // The system chooses the format by the name, so the partial keeps the extension.
        let mut partial = partial_for(dst).into_os_string();
        partial.push(".");
        partial.push(dst.extension().unwrap_or_default());
        let partial = PathBuf::from(partial);
        self.step(
            Action::Convert,
            sources.first().map(PathBuf::as_path),
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                r.engine.platform.convert(sources, &to, &partial, r.ctl)?;
                r.ctl.check()?;
                rename_no_replace(&partial, dst)?;
                r.engine
                    .journal
                    .set_result(step, None, Some(&fingerprint(dst)?))
            },
        )
    }

    fn evict(&mut self, path: &Path) -> Result<()> {
        // Asked again right before: a new edit may still be uploading.
        if self.engine.platform.cloud_state(path)? != CloudState::Both {
            return Err(CoreError::Changed { path: path.into() });
        }
        self.step(Action::Evict, Some(path), None, None, None, |r, _| {
            r.engine.platform.evict(path)
        })
    }

    fn delete(&mut self, path: &Path) -> Result<()> {
        let journal = &self.engine.journal;
        let step = journal.start_step(self.batch, Action::Delete, Some(path), None, None, None)?;
        match self.engine.delete_from_trash(path) {
            Ok(()) => journal.set_deleted(step, path),
            Err(e) => {
                journal.set_step(step, StepState::Failed, Some(&e.to_string()))?;
                Err(e)
            }
        }
    }

    fn set_tags(&mut self, path: &Path) -> Result<()> {
        let old = serde_json::to_string(&tags::read(path)?)?;
        self.step(
            Action::SetTags,
            Some(path),
            None,
            None,
            Some(&old),
            |r, _| tags::write(path, &r.details.tags),
        )
    }

    fn set_access(&mut self, path: &Path) -> Result<()> {
        let (new, inside) = self
            .details
            .access
            .ok_or_else(|| CoreError::Invalid("The plan has no permissions.".into()))?;
        let (all, _) = access::changes(path, &new, inside, self.ctl)?;
        // All old values are on record before the first one changes.
        let old = serde_json::to_string(&all)?;
        self.step(
            Action::SetAccess,
            Some(path),
            None,
            None,
            Some(&old),
            |r, _| access::apply(path, &all, r.ctl),
        )
    }

    fn make_alias(&mut self, src: &Path, dst: &Path) -> Result<()> {
        let partial = partial_for(dst);
        self.step(
            Action::MakeAlias,
            Some(src),
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                r.engine.platform.make_alias(src, &partial)?;
                rename_no_replace(&partial, dst)?;
                r.engine
                    .journal
                    .set_result(step, None, Some(&fingerprint(dst)?))
            },
        )
    }

    fn create_file(&mut self, template: Option<&Path>, dst: &Path) -> Result<()> {
        let partial = partial_for(dst);
        self.step(
            Action::CreateFile,
            template,
            Some(dst),
            Some(&partial),
            None,
            |r, step| {
                if let Some(src) = template {
                    r.copy_to_place(src, dst, &partial)?;
                    // It is a new file, however old the template is.
                    let now = std::fs::FileTimes::new().set_modified(std::time::SystemTime::now());
                    std::fs::File::open(dst)
                        .and_then(|f| f.set_times(now))
                        .at(dst)?;
                } else {
                    std::fs::File::create_new(&partial).at(&partial)?;
                    rename_no_replace(&partial, dst)?;
                }
                r.engine
                    .journal
                    .set_result(step, None, Some(&fingerprint(dst)?))
            },
        )
    }
}

impl Engine {
    /// Runs a confirmed plan. Failures affect single items; the rest continues.
    pub fn execute(&self, plan_id: &str, confirm: &Confirmation, ctl: &Ctl) -> Result<Outcome> {
        let _one_at_a_time = self.running.lock();
        let stored = self.take(plan_id)?;
        let plan = stored.plan;
        let chosen: Vec<&PlanItem> = plan
            .items
            .iter()
            .filter(|i| !confirm.excluded.contains(&i.id))
            .collect();
        let mut out = Outcome {
            skipped: (plan.items.len() - chosen.len()) as u32,
            ..Outcome::default()
        };
        if chosen.is_empty() {
            return Ok(out);
        }
        let batch = self.journal.begin(&plan.title)?;
        out.batch = Some(batch);
        let mut run = Run {
            engine: self,
            batch,
            ctl,
            total: chosen.iter().map(|i| i.bytes).sum(),
            done: 0,
            notes: vec![],
            details: stored.details,
        };

        // Asked once for all items. Without permission only these are left out.
        let foreign: Vec<&PlanItem> = chosen
            .iter()
            .copied()
            .filter(|i| self.needs_owner(i) && unchanged(i, &stored.stamps).is_ok())
            .collect();
        let mut chosen = chosen;
        if !foreign.is_empty() {
            let paths: Vec<PathBuf> = foreign.iter().filter_map(|i| i.source.clone()).collect();
            if let Err(e) = self.platform.take_ownership(&paths) {
                tracing::warn!(error = %e, "owner not changed");
                paths.iter().for_each(|p| out.fail(p, &e));
                chosen.retain(|i| !foreign.iter().any(|f| f.id == i.id));
            }
        }

        // A zip or merged PDF has one target for many sources, so it runs as one item.
        let joins = run
            .details
            .conversion
            .as_ref()
            .is_some_and(Conversion::joins);
        let groups: Vec<Vec<&PlanItem>> = if chosen.is_empty() {
            vec![]
        } else if chosen[0].action == Action::Compress || joins {
            vec![chosen]
        } else {
            chosen.into_iter().map(|i| vec![i]).collect()
        };
        for group in groups {
            let item = group[0];
            let label = item
                .source
                .clone()
                .or(item.target.clone())
                .unwrap_or_default();
            let result = ctl.check().and_then(|()| {
                for i in &group {
                    unchanged(i, &stored.stamps)?;
                }
                let policy = confirm
                    .policies
                    .get(&item.id)
                    .copied()
                    .unwrap_or(confirm.default_policy);
                run.item(&group, policy)
            });
            match result {
                Ok(Some(path)) => {
                    out.done += 1;
                    out.created.extend(path);
                }
                Ok(None) => out.skipped += 1,
                Err(CoreError::Cancelled) => {
                    out.cancelled = true;
                    break;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "item failed");
                    out.fail(&label, &e);
                }
            }
        }
        let state = if out.cancelled {
            BatchState::Cancelled
        } else if out.failed.is_empty() {
            BatchState::Done
        } else {
            BatchState::Partial
        };
        self.journal.set_batch(batch, state)?;
        out.notes = run.notes;
        Ok(out)
    }

    /// Reverses a batch, newest step first. Items that changed since are left alone
    /// and reported.
    pub fn undo(&self, batch: i64, ctl: &Ctl) -> Result<Outcome> {
        let _one_at_a_time = self.running.lock();
        let mut out = Outcome::default();
        let steps = self.journal.steps(batch)?;
        let mut open = 0;
        for step in steps.iter().rev() {
            if !matches!(step.state, StepState::Done | StepState::Placed) {
                continue;
            }
            if ctl.is_cancelled() {
                out.cancelled = true;
                open += 1;
                continue;
            }
            match self.undo_step(step, ctl) {
                Ok(restored) => {
                    self.journal.set_step(step.id, StepState::Undone, None)?;
                    out.done += 1;
                    out.created.extend(restored);
                }
                Err(e) => {
                    open += 1;
                    let path = step.dst.as_deref().or(step.src.as_deref());
                    out.fail(path.unwrap_or(Path::new("")), &e);
                }
            }
        }
        let state = if open == 0 {
            BatchState::Undone
        } else {
            BatchState::PartlyUndone
        };
        self.journal.set_batch(batch, state)?;
        Ok(out)
    }

    fn undo_step(&self, step: &Step, ctl: &Ctl) -> Result<Option<PathBuf>> {
        let missing = || CoreError::Invalid("The journal entry is incomplete.".into());
        match step.action {
            Action::Copy
            | Action::Compress
            | Action::Extract
            | Action::Convert
            | Action::MakeAlias
            | Action::CreateFile => {
                let dst = step.dst.as_deref().ok_or_else(missing)?;
                if step.meta.as_deref() != Some(fingerprint(dst)?.as_str()) {
                    return Err(CoreError::Changed { path: dst.into() });
                }
                self.platform.trash(dst)?;
                Ok(None)
            }
            Action::CreateFolder => {
                let dst = step.dst.as_deref().ok_or_else(missing)?;
                let _ = std::fs::remove_file(dst.join(".DS_Store"));
                std::fs::remove_dir(dst).at(dst)?; // fails when not empty, which is right
                Ok(None)
            }
            Action::Move if step.state == StepState::Placed => {
                // The original may still be there; the copy is only removed if so.
                let (src, dst) = step
                    .src
                    .as_deref()
                    .zip(step.dst.as_deref())
                    .ok_or_else(missing)?;
                if !copy::is_covered_by(dst, src, ctl)? {
                    return Err(CoreError::Changed { path: dst.into() });
                }
                self.platform.trash(dst)?;
                Ok(None)
            }
            Action::Move | Action::Trash => {
                let (src, dst) = step
                    .src
                    .as_deref()
                    .zip(step.dst.as_deref())
                    .ok_or_else(missing)?;
                self.put_back(dst, src, ctl)?;
                Ok(Some(src.into()))
            }
            Action::Delete => Err(CoreError::Invalid(
                "Items deleted from the Trash cannot be put back.".into(),
            )),
            Action::Evict => {
                self.platform
                    .download(step.src.as_deref().ok_or_else(missing)?)?;
                Ok(None)
            }
            Action::SetTags => {
                let src = step.src.as_deref().ok_or_else(missing)?;
                let old: Vec<Tag> = serde_json::from_str(step.meta.as_deref().unwrap_or("[]"))?;
                tags::write(src, &old)?;
                Ok(None)
            }
            Action::SetAccess => {
                let src = step.src.as_deref().ok_or_else(missing)?;
                let old: Vec<access::Changed> =
                    serde_json::from_str(step.meta.as_deref().unwrap_or("[]"))?;
                access::restore(src, &old)?;
                Ok(None)
            }
        }
    }

    /// Moves an item back without overwriting, across volumes if needed.
    fn put_back(&self, from: &Path, to: &Path, ctl: &Ctl) -> Result<()> {
        std::fs::symlink_metadata(from).at(from)?;
        let parent = to.parent().unwrap_or(to);
        std::fs::create_dir_all(parent).at(parent)?;
        if self.platform.same_volume(from, parent)? {
            return rename_no_replace(from, to);
        }
        let partial = partial_for(to);
        let mut copier = Copier {
            platform: &*self.platform,
            ctl,
            on_bytes: &mut |_| {},
            manifest: vec![],
        };
        let copied = copier
            .copy(from, &partial)
            .and_then(|()| rename_no_replace(&partial, to));
        if let Err(e) = copied {
            copy::remove_partial(&partial)?;
            return Err(e);
        }
        copy::remove_copied(&copier.manifest)
    }

    /// Makes batches consistent after a crash. Never deletes an item that has no
    /// verified copy. Call once at startup.
    pub fn recover(&self, ctl: &Ctl) -> Result<Vec<i64>> {
        let _one_at_a_time = self.running.lock();
        let batches = self.journal.unfinished()?;
        for &batch in &batches {
            for step in self.journal.steps(batch)? {
                if matches!(step.state, StepState::Running | StepState::Placed) {
                    let (state, note) = self.recover_step(&step, ctl)?;
                    self.journal.set_step(step.id, state, note.as_deref())?;
                }
            }
            self.journal.set_batch(batch, BatchState::Interrupted)?;
        }
        Ok(batches)
    }

    fn recover_step(&self, step: &Step, ctl: &Ctl) -> Result<(StepState, Option<String>)> {
        let there = |p: &Option<PathBuf>| {
            p.as_deref()
                .is_some_and(|p| std::fs::symlink_metadata(p).is_ok())
        };
        let interrupted =
            || Some("Interrupted before it finished. The original was kept.".to_owned());
        if let Some(partial) = &step.partial
            && there(&step.partial)
        {
            copy::remove_partial(partial)?;
            return Ok((StepState::Failed, interrupted()));
        }
        let (src, dst) = (there(&step.src), there(&step.dst));
        Ok(match step.action {
            Action::Copy
            | Action::Compress
            | Action::Extract
            | Action::Convert
            | Action::MakeAlias
            | Action::CreateFile
                if dst =>
            {
                // Only complete, verified results reach the final name.
                if let Some(path) = &step.dst {
                    self.journal
                        .set_result(step.id, None, Some(&fingerprint(path)?))?;
                }
                (StepState::Done, None)
            }
            Action::Move if dst && !src => (StepState::Done, None),
            Action::Move if dst && step.partial.is_some() => {
                let (Some(from), Some(to)) = (&step.src, &step.dst) else {
                    return Ok((StepState::Failed, interrupted()));
                };
                if copy::is_covered_by(from, to, ctl)? {
                    let mut manifest = vec![];
                    copy::manifest_of(from, &mut manifest)?;
                    copy::remove_copied(&manifest)?;
                    (StepState::Done, None)
                } else {
                    (
                        StepState::Failed,
                        Some("Interrupted. Both the original and the copy were kept because they differ.".into()),
                    )
                }
            }
            Action::CreateFolder if dst => (StepState::Done, None),
            Action::Trash if !src => (
                // The Trash location was not recorded, so undo cannot find it.
                StepState::Failed,
                Some("The item is in the Trash. Put it back from there if needed.".into()),
            ),
            Action::Delete if !src => {
                if let Some(path) = &step.src {
                    self.journal.set_deleted(step.id, path)?;
                }
                (StepState::Done, None)
            }
            Action::Delete => (
                StepState::Failed,
                Some("Interrupted. What is left of the item is still in the Trash.".into()),
            ),
            // These leave the contents alone and can be repeated or undone safely.
            Action::SetTags | Action::SetAccess | Action::Evict => (StepState::Done, None),
            _ => (StepState::Failed, interrupted()),
        })
    }
}

impl Run<'_> {
    /// Performs one plan item. Returns `None` when skipped, otherwise the created path.
    #[allow(clippy::type_complexity)]
    fn item(
        &mut self,
        group: &[&PlanItem],
        policy: ClashPolicy,
    ) -> Result<Option<Option<PathBuf>>> {
        let item = group[0];
        let src = item.source.as_deref();
        let need_src =
            || src.ok_or_else(|| CoreError::Invalid("The plan item has no source.".into()));
        if item.action == Action::Trash {
            self.trash(need_src()?)?;
            self.progress(item.bytes, need_src()?);
            return Ok(Some(None));
        }
        if item.action == Action::SetTags {
            self.set_tags(need_src()?)?;
            return Ok(Some(None));
        }
        if item.action == Action::SetAccess {
            self.set_access(need_src()?)?;
            return Ok(Some(None));
        }
        if item.action == Action::Delete {
            self.delete(need_src()?)?;
            self.progress(item.bytes, need_src()?);
            return Ok(Some(None));
        }
        if item.action == Action::Evict {
            self.evict(need_src()?)?;
            self.progress(item.bytes, need_src()?);
            return Ok(Some(None));
        }
        let mut target = item
            .target
            .clone()
            .ok_or_else(|| CoreError::Invalid("The plan item has no target.".into()))?;

        // Look again: something may have appeared since the preview.
        let taken = std::fs::symlink_metadata(&target).is_ok()
            && !(item.action == Action::Move
                && src.is_some_and(|s| Stamp::of(s).ok() == Stamp::of(&target).ok()));
        if taken {
            if item.action == Action::CreateFolder
                && target.is_dir()
                && group.len() == 1
                && item.clash.is_none()
            {
                return Ok(None); // made by someone else meanwhile; usable as is
            }
            match policy {
                ClashPolicy::Skip => return Ok(None),
                ClashPolicy::KeepBoth => target = unique_path(&target),
                ClashPolicy::Replace => {
                    if src == Some(target.as_path()) || src.is_some_and(|s| s.starts_with(&target))
                    {
                        return Err(CoreError::Invalid(
                            "An item cannot replace itself or the folder it is in.".into(),
                        ));
                    }
                    if super::is_protected(&target) {
                        return Err(CoreError::Protected { path: target });
                    }
                    let landed = self.trash(&target)?;
                    if let Err(e) = self.produce(group, &target, src) {
                        // Do not leave the user without the item that was there.
                        if std::fs::symlink_metadata(&target).is_err() {
                            rename_no_replace(&landed, &target)?;
                            let steps = self.engine.journal.steps(self.batch)?;
                            if let Some(s) = steps.iter().rev().find(|s| {
                                s.action == Action::Trash && s.dst.as_deref() == Some(&landed)
                            }) {
                                self.engine
                                    .journal
                                    .set_step(s.id, StepState::Undone, None)?;
                            }
                        }
                        return Err(e);
                    }
                    return Ok(Some(Some(target)));
                }
            }
        }
        self.produce(group, &target, src)?;
        Ok(Some(Some(target)))
    }

    fn produce(&mut self, group: &[&PlanItem], target: &Path, src: Option<&Path>) -> Result<()> {
        let src = || src.ok_or_else(|| CoreError::Invalid("The plan item has no source.".into()));
        match group[0].action {
            Action::Copy => self.copy(src()?, target),
            Action::Move => self.move_item(src()?, target),
            Action::CreateFolder => self.create_folder(target),
            Action::Extract => self.extract(src()?, target),
            Action::Compress => {
                let sources: Vec<PathBuf> = group.iter().filter_map(|i| i.source.clone()).collect();
                self.compress(&sources, target)
            }
            Action::Convert => {
                let sources: Vec<PathBuf> = group.iter().filter_map(|i| i.source.clone()).collect();
                self.convert(group[0].id, &sources, target)?;
                self.progress(group.iter().map(|i| i.bytes).sum(), target);
                Ok(())
            }
            Action::MakeAlias => self.make_alias(src()?, target),
            Action::CreateFile => self.create_file(group[0].source.as_deref(), target),
            Action::Trash
            | Action::SetTags
            | Action::SetAccess
            | Action::Evict
            | Action::Delete => Ok(()),
        }
    }
}
