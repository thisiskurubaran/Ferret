//! Real moves between volumes and the real Trash, inside a temporary disk image.
//! The user's own files and Trash are not touched: macOS keeps a Trash per volume.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::journal::Journal;
use ferret_core::ops::{ClashPolicy, Confirmation, Engine, OpRequest, Outcome};
use ferret_core::tags::{self, Tag};
use ferret_core::task::Ctl;
use ferret_macos::platform::MacPlatform;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// A mounted disk image that is removed with the test.
struct Image {
    dir: tempfile::TempDir,
    mount: PathBuf,
}

impl Image {
    fn new(fs_type: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (image, mount) = (root.join("disk.dmg"), root.join("mount"));
        fs::create_dir(&mount).unwrap();
        run(Command::new("hdiutil")
            .args([
                "create",
                "-size",
                "40m",
                "-fs",
                fs_type,
                "-volname",
                "FERRETTEST",
                "-quiet",
            ])
            .arg(&image));
        run(Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-quiet", "-mountpoint"])
            .arg(&mount)
            .arg(&image));
        Self { dir, mount }
    }

    fn local(&self, name: &str) -> PathBuf {
        let p = self.dir.path().canonicalize().unwrap().join(name);
        fs::create_dir_all(&p).unwrap();
        p
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        let _ = Command::new("hdiutil")
            .args(["detach", "-force", "-quiet"])
            .arg(&self.mount)
            .status();
    }
}

fn run(c: &mut Command) {
    assert!(c.status().unwrap().success(), "{c:?}");
}

fn engine(image: &Image) -> Engine {
    let journal = Journal::open(&image.dir.path().join("journal.db")).unwrap();
    Engine::new(Arc::new(journal), Arc::new(MacPlatform))
}

fn go(e: &Engine, r: OpRequest) -> Outcome {
    let plan = e.plan(r, &Ctl::default()).unwrap();
    let yes = Confirmation {
        default_policy: ClashPolicy::Replace,
        ..Default::default()
    };
    let out = e.execute(&plan.id, &yes, &Ctl::default()).unwrap();
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    out
}

fn device(p: &Path) -> u64 {
    fs::symlink_metadata(p).unwrap().dev()
}

#[test]
fn moves_a_folder_to_another_volume_and_back() {
    let image = Image::new("APFS");
    let src = image.local("src").join("album");
    fs::create_dir_all(src.join("deep")).unwrap();
    fs::write(src.join("deep/one.bin"), vec![7_u8; 3 << 20]).unwrap();
    fs::write(src.join("run.sh"), "#!/bin/sh").unwrap();
    fs::set_permissions(src.join("run.sh"), fs::Permissions::from_mode(0o750)).unwrap();
    std::os::unix::fs::symlink("run.sh", src.join("link")).unwrap();
    let tag = [Tag {
        name: "Trip".into(),
        color: 4,
    }];
    assert_ne!(device(&src), device(&image.mount));

    let e = engine(&image);
    go(
        &e,
        OpRequest::SetTags {
            paths: vec![src.join("run.sh")],
            tags: tag.to_vec(),
        },
    );
    let out = go(
        &e,
        OpRequest::Move {
            sources: vec![src.clone()],
            dest_dir: image.mount.clone(),
        },
    );
    let there = image.mount.join("album");
    assert!(!src.exists());
    assert_eq!(
        fs::read(there.join("deep/one.bin")).unwrap(),
        vec![7_u8; 3 << 20]
    );
    assert_eq!(
        fs::metadata(there.join("run.sh")).unwrap().mode() & 0o777,
        0o750
    );
    assert_eq!(
        fs::read_link(there.join("link")).unwrap(),
        Path::new("run.sh")
    );
    assert_eq!(tags::read(&there.join("run.sh")).unwrap(), tag);

    e.undo(out.batch.unwrap(), &Ctl::default()).unwrap();
    assert!(!there.exists());
    assert_eq!(fs::read(src.join("deep/one.bin")).unwrap().len(), 3 << 20);
    assert_eq!(tags::read(&src.join("run.sh")).unwrap(), tag);
}

#[test]
fn trash_and_replace_can_be_undone_with_the_real_trash() {
    let image = Image::new("APFS");
    let (a, new) = (image.mount.join("a.txt"), image.local("in").join("a.txt"));
    fs::write(&a, "old").unwrap();
    fs::write(&new, "new").unwrap();
    let e = engine(&image);

    let out = go(
        &e,
        OpRequest::Trash {
            paths: vec![a.clone()],
            reasons: Default::default(),
        },
    );
    assert!(!a.exists());
    let landed = e.journal().steps(out.batch.unwrap()).unwrap()[0]
        .dst
        .clone()
        .unwrap();
    assert!(
        landed.starts_with(&image.mount),
        "{landed:?} is not on the test volume"
    );
    assert_eq!(fs::read_to_string(&landed).unwrap(), "old");
    e.undo(out.batch.unwrap(), &Ctl::default()).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "old");

    let out = go(
        &e,
        OpRequest::Copy {
            sources: vec![new],
            dest_dir: image.mount.clone(),
        },
    );
    assert_eq!(fs::read_to_string(&a).unwrap(), "new");
    e.undo(out.batch.unwrap(), &Ctl::default()).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "old");
}

/// USB sticks often use exFAT, which has no permissions, links or native attributes.
#[test]
fn copies_to_exfat_and_back() {
    let image = Image::new("ExFAT");
    let src = image.local("src");
    fs::write(src.join("photo é.jpg"), vec![1_u8; 100_000]).unwrap();
    let e = engine(&image);
    go(
        &e,
        OpRequest::Move {
            sources: vec![src.join("photo é.jpg")],
            dest_dir: image.mount.clone(),
        },
    );
    assert_eq!(
        fs::read(image.mount.join("photo é.jpg")).unwrap().len(),
        100_000
    );
    go(
        &e,
        OpRequest::Move {
            sources: vec![image.mount.join("photo é.jpg")],
            dest_dir: src.clone(),
        },
    );
    assert_eq!(
        fs::read(src.join("photo é.jpg")).unwrap(),
        vec![1_u8; 100_000]
    );
}
