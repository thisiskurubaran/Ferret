//! Safety tests for file operations. Everything happens in temporary directories.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::journal::{BatchState, Journal};
use ferret_core::ops::{
    Access, ClashPolicy, Confirmation, Engine, Lock, MovePair, OpRequest, Outcome, RenameSpec,
    Rights, Secret, archive_lock,
};
use ferret_core::platform::{Checkpoint, DirPlatform, Platform};
use ferret_core::tags::{self, Tag};
use ferret_core::task::Ctl;
use ferret_core::{CoreError, Result};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Behaves like two volumes, and can "crash" at a chosen moment.
struct TestPlatform {
    inner: DirPlatform,
    cross: bool,
    crash: Option<Checkpoint>,
    /// Runs at the checkpoint before crashing.
    hook: Option<Box<dyn Fn() + Send + Sync>>,
    /// Items of another owner have this in their name. False: the password is refused.
    password: bool,
}

impl Platform for TestPlatform {
    fn trash(&self, p: &Path) -> Result<PathBuf> {
        if self.is_foreign(p, false) {
            return Err(CoreError::Permission { path: p.into() });
        }
        self.inner.trash(p)
    }
    fn trash_folders(&self) -> Vec<PathBuf> {
        self.inner.trash_folders()
    }
    fn is_foreign(&self, p: &Path, _: bool) -> bool {
        p.to_string_lossy().contains("AppStore") && !p.join("mine").exists()
    }
    fn take_ownership(&self, paths: &[PathBuf]) -> Result<()> {
        if !self.password {
            return Err(CoreError::Invalid("no password".into()));
        }
        for p in paths {
            fs::write(p.join("mine"), "").unwrap();
        }
        Ok(())
    }
    fn copy_metadata(&self, a: &Path, b: &Path) -> Result<()> {
        self.inner.copy_metadata(a, b)
    }
    fn same_volume(&self, a: &Path, b: &Path) -> Result<bool> {
        if self.cross {
            Ok(false)
        } else {
            self.inner.same_volume(a, b)
        }
    }
    fn checkpoint(&self, point: Checkpoint) {
        if self.crash == Some(point) {
            if let Some(h) = &self.hook {
                h();
            } else {
                panic!("simulated crash");
            }
        }
    }
}

struct Lab {
    dir: tempfile::TempDir,
    engine: Engine,
}

impl Lab {
    fn new(cross: bool) -> Self {
        Self::with(tempfile::tempdir().unwrap(), cross, None, None)
    }
    fn with(
        dir: tempfile::TempDir,
        cross: bool,
        crash: Option<Checkpoint>,
        hook: Option<Box<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let journal = Arc::new(Journal::open(&dir.path().join("journal.db")).unwrap());
        let inner = DirPlatform::new(dir.path().join("trash"));
        let engine = Engine::new(
            journal,
            Arc::new(TestPlatform {
                inner,
                cross,
                crash,
                hook,
                password: true,
            }),
        );
        Self { dir, engine }
    }
    /// Simulates a restart after a crash.
    fn restart(self, cross: bool) -> Self {
        let Self { dir, engine } = self;
        drop(engine);
        let lab = Self::with(dir, cross, None, None);
        assert_eq!(lab.engine.recover(&Ctl::default()).unwrap().len(), 1);
        lab
    }
    fn p(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }
    fn file(&self, name: &str, body: &str) -> PathBuf {
        let p = self.p(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, body).unwrap();
        p
    }
    fn mkdir(&self, name: &str) -> PathBuf {
        let p = self.p(name);
        fs::create_dir_all(&p).unwrap();
        p
    }
    fn run(&self, r: OpRequest, policy: ClashPolicy) -> Outcome {
        let ctl = Ctl::default();
        let plan = self.engine.plan(r, &ctl).unwrap();
        let c = Confirmation {
            default_policy: policy,
            ..Default::default()
        };
        self.engine.execute(&plan.id, &c, &ctl).unwrap()
    }
    fn undo(&self, o: &Outcome) -> Outcome {
        self.engine.undo(o.batch.unwrap(), &Ctl::default()).unwrap()
    }
    fn no_partials(&self) {
        let mut stack = vec![self.dir.path().to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(d).unwrap().flatten() {
                assert!(
                    !e.file_name().to_string_lossy().starts_with(".ferret-"),
                    "{:?}",
                    e.path()
                );
                if e.file_type().unwrap().is_dir() {
                    stack.push(e.path());
                }
            }
        }
    }
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap()
}

fn mv(sources: &[&PathBuf], dest: &Path) -> OpRequest {
    OpRequest::Move {
        sources: sources.iter().map(|p| (*p).clone()).collect(),
        dest_dir: dest.into(),
    }
}

#[test]
fn planning_changes_nothing_and_reports_clashes() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "new");
    let d = lab.mkdir("d");
    lab.file("d/a.txt", "old");
    let plan = lab.engine.plan(mv(&[&a], &d), &Ctl::default()).unwrap();
    assert_eq!((plan.clashes, plan.total_bytes), (1, 3));
    assert_eq!(
        (read(&a), read(d.join("a.txt"))),
        ("new".into(), "old".into())
    );
    lab.engine.discard(&plan.id);
    assert!(
        lab.engine
            .execute(&plan.id, &Confirmation::default(), &Ctl::default())
            .is_err()
    );
}

#[test]
fn every_clash_policy_keeps_the_existing_file() {
    for cross in [false, true] {
        for policy in [
            ClashPolicy::Skip,
            ClashPolicy::KeepBoth,
            ClashPolicy::Replace,
        ] {
            let lab = Lab::new(cross);
            let a = lab.file("a.txt", "new");
            let d = lab.mkdir("d");
            lab.file("d/a.txt", "old");
            let out = lab.run(mv(&[&a], &d), policy);
            match policy {
                ClashPolicy::Skip => {
                    assert_eq!(out.skipped, 1);
                    assert_eq!(
                        (read(&a), read(d.join("a.txt"))),
                        ("new".into(), "old".into())
                    );
                }
                ClashPolicy::KeepBoth => {
                    assert_eq!(
                        (read(d.join("a 2.txt")), read(d.join("a.txt"))),
                        ("new".into(), "old".into())
                    );
                }
                ClashPolicy::Replace => {
                    assert_eq!(read(d.join("a.txt")), "new");
                    assert_eq!(read(lab.p("trash/a.txt")), "old");
                }
            }
            assert!(lab.undo(&out).failed.is_empty());
            assert_eq!(
                (read(&a), read(d.join("a.txt"))),
                ("new".into(), "old".into()),
                "{policy:?} undone"
            );
            lab.no_partials();
        }
    }
}

#[test]
fn a_clash_that_appears_after_the_preview_is_not_overwritten() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "new");
    let d = lab.mkdir("d");
    let plan = lab.engine.plan(mv(&[&a], &d), &Ctl::default()).unwrap();
    assert_eq!(plan.clashes, 0);
    lab.file("d/a.txt", "surprise");
    let out = lab
        .engine
        .execute(&plan.id, &Confirmation::default(), &Ctl::default())
        .unwrap();
    assert_eq!(out.skipped, 1);
    assert_eq!(
        (read(&a), read(d.join("a.txt"))),
        ("new".into(), "surprise".into())
    );
}

#[test]
fn a_source_changed_after_the_preview_is_left_alone() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "one");
    let plan = lab
        .engine
        .plan(
            OpRequest::Trash {
                paths: vec![a.clone()],
                reasons: Default::default(),
            },
            &Ctl::default(),
        )
        .unwrap();
    fs::write(&a, "edited since").unwrap();
    let out = lab
        .engine
        .execute(&plan.id, &Confirmation::default(), &Ctl::default())
        .unwrap();
    assert_eq!(out.failed[0].kind, "changed");
    assert_eq!(read(&a), "edited since");
}

fn tree(lab: &Lab) -> PathBuf {
    let t = lab.mkdir("tree");
    lab.file("tree/one.txt", "1");
    lab.file("tree/sub/two.txt", &"2".repeat(3_000_000));
    symlink("one.txt", t.join("link")).unwrap();
    symlink("/nowhere", t.join("dangling")).unwrap();
    fs::set_permissions(t.join("one.txt"), fs::Permissions::from_mode(0o640)).unwrap();
    xattr::set(t.join("one.txt"), "org.ferret.test", b"v").unwrap();
    t
}

#[test]
fn cross_volume_move_copies_verifies_and_removes() {
    let lab = Lab::new(true);
    let t = tree(&lab);
    let d = lab.mkdir("other");
    let before = fs::metadata(t.join("one.txt")).unwrap().modified().unwrap();
    let out = lab.run(mv(&[&t], &d), ClashPolicy::Skip);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let new = d.join("tree");
    assert!(!t.exists());
    assert_eq!(read(new.join("sub/two.txt")).len(), 3_000_000);
    assert_eq!(
        fs::read_link(new.join("link")).unwrap(),
        Path::new("one.txt")
    );
    assert_eq!(
        fs::read_link(new.join("dangling")).unwrap(),
        Path::new("/nowhere")
    );
    let m = fs::metadata(new.join("one.txt")).unwrap();
    assert_eq!(m.permissions().mode() & 0o777, 0o640);
    assert_eq!(m.modified().unwrap(), before);
    assert_eq!(
        xattr::get(new.join("one.txt"), "org.ferret.test")
            .unwrap()
            .unwrap(),
        b"v"
    );
    assert!(lab.undo(&out).failed.is_empty());
    assert_eq!(read(t.join("one.txt")), "1");
    assert!(!new.exists());
    lab.no_partials();
}

#[test]
fn a_crash_at_any_point_loses_nothing() {
    for point in [
        Checkpoint::BeforePlace,
        Checkpoint::AfterPlace,
        Checkpoint::BeforeRemoveSource,
    ] {
        let lab = Lab::with(tempfile::tempdir().unwrap(), true, Some(point), None);
        let t = tree(&lab);
        let d = lab.mkdir("other");
        let plan = lab.engine.plan(mv(&[&t], &d), &Ctl::default()).unwrap();
        let crashed = std::panic::catch_unwind(AssertUnwindSafe(|| {
            lab.engine
                .execute(&plan.id, &Confirmation::default(), &Ctl::default())
        }));
        assert!(crashed.is_err(), "the crash happened");
        let lab = lab.restart(true);
        lab.no_partials();
        let new = d.join("tree");
        let kept = if point == Checkpoint::BeforePlace {
            &t
        } else {
            &new
        };
        let gone = if point == Checkpoint::BeforePlace {
            &new
        } else {
            &t
        };
        assert_eq!(read(kept.join("one.txt")), "1", "{point:?}");
        assert_eq!(read(kept.join("sub/two.txt")).len(), 3_000_000);
        assert!(!gone.exists(), "{point:?} leaves one copy");
        let b = &lab.engine.journal().recent(1).unwrap()[0];
        assert_eq!(b.state, BatchState::Interrupted);
        if point != Checkpoint::BeforePlace {
            assert!(
                lab.engine
                    .undo(b.id, &Ctl::default())
                    .unwrap()
                    .failed
                    .is_empty()
            );
            assert_eq!(read(t.join("one.txt")), "1");
        }
    }
}

#[test]
fn recovery_keeps_both_when_the_source_changed_after_a_crash() {
    let lab = Lab::with(
        tempfile::tempdir().unwrap(),
        true,
        Some(Checkpoint::BeforeRemoveSource),
        None,
    );
    let a = lab.file("a.txt", "one");
    let d = lab.mkdir("d");
    let plan = lab.engine.plan(mv(&[&a], &d), &Ctl::default()).unwrap();
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
        lab.engine
            .execute(&plan.id, &Confirmation::default(), &Ctl::default())
    }));
    fs::write(&a, "two").unwrap();
    let lab = lab.restart(true);
    assert_eq!(
        (read(lab.p("a.txt")), read(lab.p("d/a.txt"))),
        ("two".into(), "one".into())
    );
}

#[test]
fn a_source_changed_during_a_cross_volume_move_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().canonicalize().unwrap().join("a.txt");
    let edit = a.clone();
    let hook = Box::new(move || fs::write(&edit, "edited meanwhile").unwrap());
    let lab = Lab::with(dir, true, Some(Checkpoint::BeforeRemoveSource), Some(hook));
    lab.file("a.txt", "original");
    let d = lab.mkdir("d");
    let out = lab.run(mv(&[&a], &d), ClashPolicy::Skip);
    assert_eq!(out.failed[0].kind, "changed");
    assert_eq!(
        (read(&a), read(d.join("a.txt"))),
        ("edited meanwhile".into(), "original".into())
    );
}

#[test]
fn cancelling_removes_the_partial_copy_and_keeps_the_source() {
    let lab = Lab::new(true);
    let a = lab.file("a.bin", &"x".repeat(5_000_000));
    let b = lab.file("b.txt", "b");
    let d = lab.mkdir("d");
    let plan = lab.engine.plan(mv(&[&a, &b], &d), &Ctl::default()).unwrap();
    let ctl = Arc::new(parking_lot::Mutex::new(None::<Ctl>));
    let inner = ctl.clone();
    let c = Ctl::new(move |p| {
        if p.done > 2_000_000
            && let Some(c) = &*inner.lock()
        {
            c.cancel();
        }
    });
    *ctl.lock() = Some(c.clone());
    let out = lab
        .engine
        .execute(&plan.id, &Confirmation::default(), &c)
        .unwrap();
    assert!(out.cancelled);
    assert_eq!(read(&a).len(), 5_000_000);
    assert_eq!(read(&b), "b");
    assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
}

#[test]
fn undo_refuses_to_remove_a_copy_that_was_edited() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "one");
    let d = lab.mkdir("d");
    let out = lab.run(
        OpRequest::Copy {
            sources: vec![a.clone()],
            dest_dir: d.clone(),
        },
        ClashPolicy::Skip,
    );
    fs::write(d.join("a.txt"), "my edits").unwrap();
    let undone = lab.undo(&out);
    assert_eq!(undone.failed[0].kind, "changed");
    assert_eq!(read(d.join("a.txt")), "my edits");
}

#[test]
fn undo_does_not_overwrite_what_took_the_old_place() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "one");
    let d = lab.mkdir("d");
    let out = lab.run(mv(&[&a], &d), ClashPolicy::Skip);
    fs::write(&a, "newcomer").unwrap();
    assert_eq!(lab.undo(&out).failed[0].kind, "exists");
    assert_eq!(
        (read(&a), read(d.join("a.txt"))),
        ("newcomer".into(), "one".into())
    );
    fs::remove_file(&a).unwrap();
    assert!(lab.undo(&out).failed.is_empty(), "undo can be retried");
    assert_eq!(read(&a), "one");
}

#[test]
fn trash_and_restore() {
    let lab = Lab::new(false);
    let t = tree(&lab);
    let out = lab.run(
        OpRequest::Trash {
            paths: vec![t.clone(), t.join("one.txt")],
            reasons: Default::default(),
        },
        ClashPolicy::Skip,
    );
    assert_eq!(out.done, 1, "nested selection is one item");
    assert!(!t.exists());
    lab.undo(&out);
    assert_eq!(read(t.join("one.txt")), "1");
}

#[test]
fn protected_places_are_refused() {
    let lab = Lab::new(false);
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    for p in [
        "/",
        "/System/Library",
        "/Users",
        "/Applications",
        "/usr/bin/true",
    ]
    .map(PathBuf::from)
    .into_iter()
    .chain([home.clone(), home.join("Documents"), home.join("Library")])
    {
        let r = lab.engine.plan(
            OpRequest::Trash {
                paths: vec![p.clone()],
                reasons: Default::default(),
            },
            &Ctl::default(),
        );
        assert!(
            matches!(r, Err(CoreError::Protected { .. })),
            "{p:?}: {r:?}"
        );
    }
}

#[test]
fn a_folder_cannot_go_inside_itself() {
    let lab = Lab::new(false);
    let a = lab.mkdir("a");
    let b = lab.mkdir("a/b");
    symlink(&b, lab.p("sneaky")).unwrap();
    for dest in [&a, &b, &lab.p("sneaky")] {
        assert!(lab.engine.plan(mv(&[&a], dest), &Ctl::default()).is_err());
        assert!(
            lab.engine
                .plan(
                    OpRequest::Copy {
                        sources: vec![a.clone()],
                        dest_dir: dest.clone()
                    },
                    &Ctl::default()
                )
                .is_err()
        );
    }
}

#[test]
fn rename_handles_case_only_changes_and_clashes() {
    let lab = Lab::new(false);
    let a = lab.file("photo.txt", "p");
    let rename = |path: &Path, n: &str| OpRequest::Rename {
        path: path.into(),
        new_name: n.into(),
    };
    let out = lab.run(rename(&a, "Photo.txt"), ClashPolicy::Skip);
    assert_eq!(out.done, 1, "{out:?}");
    let names: Vec<_> = fs::read_dir(lab.p(""))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(names.iter().any(|n| n == "Photo.txt"), "{names:?}");
    lab.file("taken.txt", "t");
    let out = lab.run(rename(&lab.p("Photo.txt"), "taken.txt"), ClashPolicy::Skip);
    assert_eq!(out.skipped, 1);
    assert_eq!(read(lab.p("taken.txt")), "t");
    assert!(lab.engine.plan(rename(&a, "x/y"), &Ctl::default()).is_err());
}

#[test]
fn bulk_rename_swaps_names_and_undoes() {
    let lab = Lab::new(false);
    let paths: Vec<_> = (1..=3)
        .map(|i| lab.file(&format!("b/{i}.txt"), &i.to_string()))
        .collect();
    // 1→2, 2→3, 3→4: each target is another item's current name.
    let spec = RenameSpec {
        find: r"\d+".into(),
        regex: true,
        number: true,
        start: 2,
        ..Default::default()
    };
    let out = lab.run(
        OpRequest::BulkRename {
            paths: paths.clone(),
            spec,
        },
        ClashPolicy::Skip,
    );
    assert!(out.failed.is_empty() && out.skipped == 0, "{out:?}");
    for i in 1..=3 {
        assert_eq!(read(lab.p(&format!("b/{}.txt", i + 1))), i.to_string());
    }
    lab.undo(&out);
    for i in 1..=3 {
        assert_eq!(read(lab.p(&format!("b/{i}.txt"))), i.to_string());
    }
    // A true cycle: a↔b.
    let (a, b) = (lab.file("c/ab.txt", "ab"), lab.file("c/ba.txt", "ba"));
    let spec = RenameSpec {
        find: "^(.)(.)$".into(),
        replace: "$2$1".into(),
        regex: true,
        ..Default::default()
    };
    let out = lab.run(
        OpRequest::BulkRename {
            paths: vec![a.clone(), b.clone()],
            spec,
        },
        ClashPolicy::Skip,
    );
    assert!(out.failed.is_empty() && out.skipped == 0, "{out:?}");
    assert_eq!((read(&a), read(&b)), ("ba".into(), "ab".into()));
    lab.undo(&out);
    assert_eq!((read(&a), read(&b)), ("ab".into(), "ba".into()));
    lab.no_partials();
    let same = RenameSpec {
        find: "^.*$".into(),
        replace: "same".into(),
        regex: true,
        ..Default::default()
    };
    assert!(
        lab.engine
            .plan(
                OpRequest::BulkRename {
                    paths: vec![a, b],
                    spec: same
                },
                &Ctl::default()
            )
            .is_err()
    );
}

#[test]
fn compress_extract_round_trip() {
    let lab = Lab::new(false);
    let t = tree(&lab);
    let d = lab.mkdir("d");
    let out = lab.run(
        OpRequest::Compress {
            sources: vec![t.clone()],
            dest_dir: d.clone(),
            name: "t".into(),
            password: None,
        },
        ClashPolicy::Skip,
    );
    let zip = d.join("t.zip");
    assert_eq!(out.created, std::slice::from_ref(&zip));
    xattr::set(&zip, "com.apple.quarantine", b"0081;x;Safari;").unwrap();
    let ex = lab.run(
        OpRequest::Extract {
            archive: zip.clone(),
            dest_dir: d.clone(),
            password: None,
        },
        ClashPolicy::Skip,
    );
    assert!(ex.failed.is_empty(), "{ex:?}");
    assert_eq!(ex.notes.len(), 1, "the absolute link is reported");
    assert!(fs::symlink_metadata(d.join("t/tree/dangling")).is_err());
    let new = d.join("t/tree");
    assert_eq!(read(new.join("sub/two.txt")).len(), 3_000_000);
    assert_eq!(
        fs::read_link(new.join("link")).unwrap(),
        Path::new("one.txt")
    );
    assert!(
        xattr::get(new.join("one.txt"), "com.apple.quarantine")
            .unwrap()
            .is_some()
    );
    lab.undo(&ex);
    assert!(!d.join("t").exists());
}

fn tar_with(path: &Path, name: &str, link: Option<&str>) {
    let mut b = tar::Builder::new(fs::File::create(path).unwrap());
    let mut h = tar::Header::new_gnu();
    h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
    if let Some(l) = link {
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_link_name(l).unwrap();
        h.set_size(0);
        h.set_cksum();
        b.append(&h, &[][..]).unwrap();
    } else {
        h.set_size(4);
        h.set_mode(0o644);
        h.set_cksum();
        b.append(&h, &b"evil"[..]).unwrap();
    }
    b.finish().unwrap();
}

#[test]
fn hostile_archives_cannot_write_outside() {
    for (name, link) in [
        ("../evil.txt", None),
        ("/tmp/ferret-evil.txt", None),
        ("l", Some("../../x")),
        ("l", Some("/etc")),
    ] {
        let lab = Lab::new(false);
        let d = lab.mkdir("d");
        let t = lab.p("bad.tar");
        tar_with(&t, name, link);
        let out = lab.run(
            OpRequest::Extract {
                archive: t,
                dest_dir: d.clone(),
                password: None,
            },
            ClashPolicy::Skip,
        );
        if link.is_some() {
            assert_eq!(out.notes.len(), 1, "{link:?}");
            assert_eq!(fs::read_dir(d.join("bad")).unwrap().count(), 0);
            continue;
        }
        assert_eq!(out.failed.len(), 1, "{name}");
        assert!(!lab.p("evil.txt").exists() && !d.join("evil.txt").exists());
        assert_eq!(
            fs::read_dir(&d).unwrap().count(),
            0,
            "nothing is left behind"
        );
    }
}

#[test]
fn tags_change_and_come_back() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "");
    let tag = |n: &str, color| Tag {
        name: n.into(),
        color,
    };
    let set = |t: Vec<Tag>| OpRequest::SetTags {
        paths: vec![a.clone()],
        tags: t,
    };
    lab.run(set(vec![tag("Work", 4)]), ClashPolicy::Skip);
    let out = lab.run(
        set(vec![tag("Home", 2), tag("Später", 0)]),
        ClashPolicy::Skip,
    );
    assert_eq!(tags::read(&a).unwrap(), [tag("Home", 2), tag("Später", 0)]);
    lab.undo(&out);
    assert_eq!(tags::read(&a).unwrap(), [tag("Work", 4)]);
}

#[test]
fn organize_creates_folders_and_undo_removes_them() {
    let lab = Lab::new(false);
    let a = lab.file("in/a.pdf", "a");
    let b = lab.file("in/x/a.pdf", "b");
    let dest = lab.p("in/PDFs/2024");
    let moves = [&a, &b].map(|s| MovePair {
        source: s.clone(),
        dest_dir: dest.clone(),
        reason: "r".into(),
    });
    let out = lab.run(
        OpRequest::Organize {
            moves: moves.to_vec(),
        },
        ClashPolicy::Skip,
    );
    assert!(out.failed.is_empty(), "{out:?}");
    assert_eq!(
        (read(dest.join("a.pdf")), read(dest.join("a 2.pdf"))),
        ("a".into(), "b".into())
    );
    lab.undo(&out);
    assert_eq!((read(&a), read(&b)), ("a".into(), "b".into()));
    assert!(!lab.p("in/PDFs").exists());
}

#[test]
fn permission_errors_are_clear() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "a");
    let d = lab.mkdir("locked");
    fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
    let out = lab.run(mv(&[&a], &d), ClashPolicy::Skip);
    assert_eq!(out.failed[0].kind, "permission");
    assert!(out.failed[0].message.contains("Privacy & Security"));
    assert_eq!(read(&a), "a");
    fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
}

fn empty_trash(lab: &Lab) -> Outcome {
    lab.run(OpRequest::EmptyTrash, ClashPolicy::Skip)
}

fn trash(paths: &[&PathBuf]) -> OpRequest {
    OpRequest::Trash {
        paths: paths.iter().map(|p| (*p).clone()).collect(),
        reasons: Default::default(),
    }
}

#[test]
fn emptying_the_trash_deletes_only_what_is_in_it() {
    let lab = Lab::new(false);
    let (a, dir) = (lab.file("a.txt", "a"), lab.mkdir("dir"));
    let outside = lab.file("outside/keep.txt", "keep");
    symlink(outside.parent().unwrap(), dir.join("link")).unwrap();
    let link = lab.p("link-file");
    symlink(&outside, &link).unwrap();
    // As some package managers leave them.
    let fixed = lab.file("dir/fixed/f.txt", "f");
    fs::set_permissions(fixed.parent().unwrap(), fs::Permissions::from_mode(0o555)).unwrap();
    let first = lab.run(trash(&[&a, &dir, &link]), ClashPolicy::Skip);
    assert_eq!(first.done, 3);

    let plan = lab
        .engine
        .plan(OpRequest::EmptyTrash, &Ctl::default())
        .unwrap();
    assert_eq!(plan.items.len(), 3);
    assert_eq!(
        fs::read_dir(lab.p("trash")).unwrap().count(),
        3,
        "only a preview"
    );

    let out = empty_trash(&lab);
    assert_eq!((out.done, out.failed.len()), (3, 0), "{:?}", out.failed);
    assert_eq!(fs::read_dir(lab.p("trash")).unwrap().count(), 0);
    assert_eq!(read(&outside), "keep");

    // Neither the deletion nor the earlier move to the Trash can be undone any more.
    let journal = lab.engine.journal();
    assert!(journal.recent(9).unwrap().iter().all(|b| !b.can_undo));
    assert!(journal.last_undoable().unwrap().is_none());
    assert_eq!(lab.undo(&out).done, 0);
    let empty = lab.engine.plan(OpRequest::EmptyTrash, &Ctl::default());
    assert!(empty.unwrap_err().to_string().contains("empty"));
}

#[test]
fn chosen_items_stay_in_the_trash_and_can_be_put_back() {
    let lab = Lab::new(false);
    let (a, b) = (lab.file("a.txt", "a"), lab.file("b.txt", "b"));
    let first = lab.run(trash(&[&a, &b]), ClashPolicy::Skip);
    let ctl = Ctl::default();
    let plan = lab.engine.plan(OpRequest::EmptyTrash, &ctl).unwrap();
    let keep = plan
        .items
        .iter()
        .find(|i| i.source.as_ref().unwrap().ends_with("b.txt"));
    let answer = Confirmation {
        excluded: [keep.unwrap().id].into(),
        ..Default::default()
    };
    assert_eq!(lab.engine.execute(&plan.id, &answer, &ctl).unwrap().done, 1);
    let back = lab.undo(&first);
    assert_eq!((back.done, back.failed.len()), (1, 0));
    assert_eq!(read(&b), "b");
    assert!(!a.exists());
}

#[test]
fn a_link_in_place_of_the_trash_is_not_emptied() {
    let lab = Lab::new(false);
    let keep = lab.file("precious/keep.txt", "keep");
    symlink(keep.parent().unwrap(), lab.p("trash")).unwrap();
    assert!(
        lab.engine
            .plan(OpRequest::EmptyTrash, &Ctl::default())
            .is_err()
    );

    // Also when it takes the place between the preview and the answer.
    fs::remove_file(lab.p("trash")).unwrap();
    lab.file("trash/keep.txt", "old");
    let ctl = Ctl::default();
    let plan = lab.engine.plan(OpRequest::EmptyTrash, &ctl).unwrap();
    fs::rename(lab.p("trash"), lab.p("moved")).unwrap();
    symlink(lab.p("moved"), lab.p("trash")).unwrap();
    let out = lab
        .engine
        .execute(&plan.id, &Confirmation::default(), &ctl)
        .unwrap();
    assert_eq!((out.done, out.failed.len()), (0, 1));
    assert_eq!(read(lab.p("moved/keep.txt")), "old");
    assert_eq!(read(&keep), "keep");
}

#[test]
fn locked_items_stay_in_the_trash() {
    let lab = Lab::new(false);
    let f = lab.file("locked.txt", "x");
    lab.run(trash(&[&f]), ClashPolicy::Skip);
    let flags = |f: &str| {
        let done = std::process::Command::new("/usr/bin/chflags")
            .arg(f)
            .arg(lab.p("trash/locked.txt"))
            .status();
        assert!(done.unwrap().success());
    };
    flags("uchg");
    let out = empty_trash(&lab);
    flags("nouchg");
    assert_eq!((out.done, out.failed.len()), (0, 1));
    assert!(out.failed[0].message.contains("locked"));
    assert!(lab.p("trash/locked.txt").exists());
}

#[test]
fn items_of_the_system_need_a_password_once_and_can_be_undone() {
    let lab = Lab::new(false);
    let (app, own) = (lab.mkdir("AppStore.app"), lab.file("own.txt", "x"));
    let ctl = Ctl::default();
    let plan = lab.engine.plan(trash(&[&app, &own]), &ctl).unwrap();
    assert!(
        plan.warnings[0].contains("administrator"),
        "{:?}",
        plan.warnings
    );
    let out = lab
        .engine
        .execute(&plan.id, &Confirmation::default(), &ctl)
        .unwrap();
    assert_eq!((out.done, out.failed.len()), (2, 0), "{:?}", out.failed);
    assert_eq!(lab.undo(&out).done, 2);
    assert!(app.exists());
}

#[test]
fn without_the_password_only_items_of_the_system_stay() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let journal = Arc::new(Journal::open(&root.join("journal.db")).unwrap());
    let platform = TestPlatform {
        inner: DirPlatform::new(root.join("trash")),
        cross: false,
        crash: None,
        hook: None,
        password: false,
    };
    let engine = Engine::new(journal, Arc::new(platform));
    let (app, own) = (root.join("AppStore.app"), root.join("own.txt"));
    fs::create_dir(&app).unwrap();
    fs::write(&own, "x").unwrap();
    let ctl = Ctl::default();
    let plan = engine.plan(trash(&[&app, &own]), &ctl).unwrap();
    let out = engine
        .execute(&plan.id, &Confirmation::default(), &ctl)
        .unwrap();
    assert_eq!((out.done, out.failed.len()), (1, 1));
    assert!(app.exists() && !own.exists());
}

/// A path in the Trash, written like the platform reports it.
fn in_trash(lab: &Lab, name: &str) -> PathBuf {
    lab.dir.path().join("trash").join(name)
}

fn put_back(paths: &[PathBuf]) -> OpRequest {
    OpRequest::PutBack {
        paths: paths.to_vec(),
    }
}

fn refused(lab: &Lab, r: OpRequest) -> CoreError {
    lab.engine.plan(r, &Ctl::default()).unwrap_err()
}

#[test]
fn put_back_returns_items_even_when_the_folder_is_gone() {
    let lab = Lab::new(false);
    let a = lab.file("deep/er/a.txt", "a");
    let first = lab.run(trash(&[&a]), ClashPolicy::Skip);
    fs::remove_dir_all(lab.p("deep")).unwrap();
    // The same name in the Trash, from another place.
    let other = lab.file("other/a.txt", "other");
    lab.run(trash(&[&other]), ClashPolicy::Skip);

    let out = lab.run(put_back(&[in_trash(&lab, "a.txt")]), ClashPolicy::Skip);
    assert!(out.failed.is_empty(), "{out:?}");
    assert_eq!(read(&a), "a");
    assert!(!other.exists());
    assert_eq!(lab.undo(&first).done, 0, "nothing is left to undo");

    lab.undo(&out);
    assert!(!lab.p("deep").exists());
    assert_eq!(read(in_trash(&lab, "a.txt")), "a");
    lab.run(put_back(&[in_trash(&lab, "a.txt")]), ClashPolicy::Skip);
    assert_eq!(read(&a), "a", "and again");
}

#[test]
fn put_back_never_replaces_and_knows_items_apart() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "old");
    lab.run(trash(&[&a]), ClashPolicy::Skip);
    fs::write(&a, "new").unwrap();
    let item = in_trash(&lab, "a.txt");
    let out = lab.run(put_back(std::slice::from_ref(&item)), ClashPolicy::Skip);
    assert_eq!((out.done, out.skipped), (0, 1));
    assert_eq!((read(&a), read(&item)), ("new".into(), "old".into()));

    // Another program put a different file at the same place in the Trash.
    fs::rename(&item, lab.p("elsewhere")).unwrap();
    fs::write(&item, "stranger").unwrap();
    let e = refused(&lab, put_back(std::slice::from_ref(&item)));
    assert!(e.to_string().contains("not known"), "{e}");
    assert!(refused(&lab, put_back(&[a])).to_string().contains("Trash"));
}

#[test]
fn an_alias_is_made_and_removed_again() {
    let lab = Lab::new(false);
    let a = lab.file("a.txt", "a");
    lab.file("a.txt alias", "mine");
    let make = OpRequest::MakeAlias {
        paths: vec![a.clone()],
    };
    let out = lab.run(make, ClashPolicy::Skip);
    let alias = lab.p("a.txt alias 2");
    let made: Vec<_> = out
        .created
        .iter()
        .map(|p| p.canonicalize().unwrap())
        .collect();
    assert_eq!(made, std::slice::from_ref(&a), "{:?}", out.created);
    assert!(fs::symlink_metadata(&alias).is_ok(), "{:?}", out.created);
    lab.no_partials();
    lab.undo(&out);
    assert!(fs::symlink_metadata(&alias).is_err());
    assert_eq!(
        (read(&a), read(lab.p("a.txt alias"))),
        ("a".into(), "mine".into())
    );
}

#[test]
fn new_files_are_empty_or_copies_of_a_template() {
    let lab = Lab::new(false);
    let template = lab.file("templates/Letter.md", "Dear");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(1_000_000);
    fs::File::options()
        .write(true)
        .open(&template)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let parent = lab.mkdir("d");
    let new = |name: &str, template: Option<&PathBuf>| OpRequest::NewFile {
        parent: parent.clone(),
        name: name.into(),
        template: template.cloned(),
    };
    let empty = lab.run(new("note.txt", None), ClashPolicy::Skip);
    assert_eq!(read(parent.join("note.txt")), "");
    fs::write(parent.join("note.txt"), "mine").unwrap();
    lab.run(new("note.txt", None), ClashPolicy::Skip);
    assert_eq!(read(parent.join("note.txt")), "mine", "a free name is used");
    assert!(parent.join("note 2.txt").exists());

    let letter = lab.run(new("hello.md", Some(&template)), ClashPolicy::Skip);
    let made = parent.join("hello.md");
    assert_eq!(read(&made), "Dear");
    assert!(
        fs::metadata(&made).unwrap().modified().unwrap() > old + std::time::Duration::from_secs(9)
    );
    lab.undo(&letter);
    assert!(!made.exists() && template.exists());
    assert_eq!(lab.undo(&empty).failed.len(), 1, "it was edited since");
    assert_eq!(read(parent.join("note.txt")), "mine");
    for name in ["", "a/b", ".."] {
        refused(&lab, new(name, None));
    }
    lab.no_partials();
}

fn mode(p: &Path) -> u32 {
    fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
}

fn access(owner: (bool, bool), group: (bool, bool), others: (bool, bool)) -> Access {
    let r = |(read, write)| Rights { read, write };
    Access {
        owner: r(owner),
        group: r(group),
        others: r(others),
        run: None,
    }
}

#[test]
fn permissions_change_and_come_back() {
    let lab = Lab::new(false);
    let outside = lab.file("outside.txt", "x");
    let inner = lab.file("d/sub/a.txt", "a");
    let tool = lab.file("d/tool", "t");
    symlink(&outside, lab.p("d/link")).unwrap();
    let (d, sub) = (lab.p("d"), lab.p("d/sub"));
    for (p, m) in [
        (&outside, 0o644),
        (&inner, 0o600),
        (&tool, 0o755),
        (&d, 0o755),
        (&sub, 0o700),
    ] {
        fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    }
    let all = || {
        [
            mode(&d),
            mode(&sub),
            mode(&inner),
            mode(&tool),
            mode(&outside),
        ]
    };
    let set = |paths: &[&PathBuf], access, inside| OpRequest::SetAccess {
        paths: paths.iter().map(|p| (*p).clone()).collect(),
        access,
        inside,
    };
    let before = all();
    let wanted = access((true, true), (true, false), (false, false));
    let one = lab.run(set(&[&d], wanted, false), ClashPolicy::Skip);
    assert_eq!(
        all(),
        [0o750, 0o700, 0o600, 0o755, 0o644],
        "only the folder"
    );
    lab.undo(&one);

    let out = lab.run(set(&[&d], wanted, true), ClashPolicy::Skip);
    assert!(out.failed.is_empty(), "{out:?}");
    assert_eq!(
        all(),
        [0o750, 0o750, 0o640, 0o750, 0o644],
        "links are not followed"
    );
    lab.undo(&out);
    assert_eq!(all(), before);

    // Nobody may open the folder afterwards, and it still comes back.
    let closed = access((false, false), (false, false), (false, false));
    let out = lab.run(set(&[&d], closed, true), ClashPolicy::Skip);
    assert!(out.failed.is_empty(), "{out:?}");
    assert_eq!(lab.undo(&out).failed.len(), 0);
    assert_eq!(all(), before);

    // Someone changed a file since: that one stays, the others come back.
    let out = lab.run(set(&[&d], wanted, true), ClashPolicy::Skip);
    fs::set_permissions(&inner, fs::Permissions::from_mode(0o400)).unwrap();
    assert_eq!(lab.undo(&out).failed.len(), 1);
    assert_eq!(all(), [0o755, 0o700, 0o400, 0o755, 0o644]);

    let link = lab.p("d/link");
    assert!(
        refused(&lab, set(&[&link], wanted, false))
            .to_string()
            .contains("link")
    );
    let same = access((true, true), (true, false), (true, false));
    assert!(
        refused(&lab, set(&[&d], same, false))
            .to_string()
            .contains("already")
    );
    refused(&lab, set(&[&PathBuf::from("/System")], wanted, false));
}

#[test]
fn encrypted_archives_open_only_with_their_password() {
    let lab = Lab::new(false);
    let t = tree(&lab);
    let d = lab.mkdir("d");
    let secret = || Some(Secret::new("päss word"));
    let pack = |password| OpRequest::Compress {
        sources: vec![t.clone()],
        dest_dir: d.clone(),
        name: "t".into(),
        password,
    };
    refused(&lab, pack(Some(Secret::new(""))));
    lab.run(pack(secret()), ClashPolicy::Skip);
    let zip = d.join("t.zip");
    let raw = fs::read(&zip).unwrap();
    // The text of one.txt is a single letter, so look for a longer secret one.
    let hidden = lab.file("hidden.txt", "a very particular sentence");
    lab.run(
        OpRequest::Compress {
            sources: vec![hidden],
            dest_dir: d.clone(),
            name: "h".into(),
            password: secret(),
        },
        ClashPolicy::Skip,
    );
    let sealed = fs::read(d.join("h.zip")).unwrap();
    assert!(!sealed.windows(10).any(|w| w == b"particular"));
    assert!(!raw.is_empty());

    let wrong = Secret::new("no");
    assert_eq!(archive_lock(&zip, None).unwrap(), Lock::Needed);
    assert_eq!(archive_lock(&zip, Some(&wrong)).unwrap(), Lock::Wrong);
    assert_eq!(archive_lock(&zip, secret().as_ref()).unwrap(), Lock::Open);
    let open = |password| OpRequest::Extract {
        archive: zip.clone(),
        dest_dir: d.clone(),
        password,
    };
    assert_eq!(refused(&lab, open(None)).kind(), "password_needed");
    assert_eq!(refused(&lab, open(Some(wrong))).kind(), "wrong_password");
    let out = lab.run(open(secret()), ClashPolicy::Skip);
    assert!(out.failed.is_empty(), "{out:?}");
    assert_eq!(read(d.join("t/tree/one.txt")), "1");
    assert_eq!(read(d.join("t/tree/sub/two.txt")).len(), 3_000_000);

    // The password is in none of the journal's files.
    for f in fs::read_dir(lab.dir.path()).unwrap().flatten() {
        if f.file_name().to_string_lossy().starts_with("journal") {
            let text = fs::read(f.path()).unwrap();
            assert!(!text.windows(6).any(|w| w == b"s word"), "{:?}", f.path());
        }
    }
    assert!(!format!("{:?}", secret()).contains("word"));
}

#[test]
fn archives_of_other_tools_with_a_password_open() {
    let lab = Lab::new(false);
    lab.file("a.txt", "from zip");
    let d = lab.mkdir("d");
    let zip = lab.p("old.zip");
    // The tool of macOS uses the old kind of encryption.
    let made = std::process::Command::new("/usr/bin/zip")
        .args(["-q", "-P", "abc", "old.zip", "a.txt"])
        .current_dir(lab.dir.path())
        .status()
        .unwrap();
    assert!(made.success());
    assert_eq!(archive_lock(&zip, None).unwrap(), Lock::Needed);
    for n in 0..300 {
        let guess = Secret::new(format!("wrong {n}"));
        assert_eq!(archive_lock(&zip, Some(&guess)).unwrap(), Lock::Wrong);
    }
    let out = lab.run(
        OpRequest::Extract {
            archive: zip,
            dest_dir: d.clone(),
            password: Some(Secret::new("abc")),
        },
        ClashPolicy::Skip,
    );
    assert_eq!(read(out.created[0].join("a.txt")), "from zip");
}

#[test]
fn checksums_match_the_known_values() {
    let lab = Lab::new(false);
    let sums = ferret_core::checksum::of(&lab.file("a", "abc"), &Ctl::default()).unwrap();
    assert_eq!(
        sums.sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(sums.sha512.starts_with("ddaf35a193617abacc417349ae204131"));
    // Larger than one piece, compared with the tool of macOS.
    let big = lab.file("big", &"ferret".repeat(500_000));
    let out = std::process::Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(&big)
        .output()
        .unwrap();
    let sums = ferret_core::checksum::of(&big, &Ctl::default()).unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(&sums.sha256));
    let ctl = Ctl::default();
    ctl.cancel();
    assert!(ferret_core::checksum::of(&big, &ctl).is_err());
    assert!(ferret_core::checksum::of(&lab.mkdir("d"), &Ctl::default()).is_err());
}
