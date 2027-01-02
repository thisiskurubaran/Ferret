//! Sync, conversions, iCloud space and automatic rules, on temporary folders.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::compare::{Difference, compare};
use ferret_core::journal::Journal;
use ferret_core::ops::{
    ClashPolicy, Confirmation, Conversion, Engine, ImageFormat, OpRequest, Outcome, Pages, SyncPair,
};
use ferret_core::organize::{self, OrganizeRule};
use ferret_core::platform::{CloudState, DirPlatform, Platform};
use ferret_core::store::Store;
use ferret_core::task::Ctl;
use ferret_core::{CoreError, Result};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// iCloud and conversions that only note what they were asked to do.
struct Fake {
    inner: DirPlatform,
    cloud: Mutex<HashMap<PathBuf, CloudState>>,
}

impl Platform for Fake {
    fn trash(&self, p: &Path) -> Result<PathBuf> {
        self.inner.trash(p)
    }
    fn copy_metadata(&self, a: &Path, b: &Path) -> Result<()> {
        self.inner.copy_metadata(a, b)
    }
    fn cloud_state(&self, p: &Path) -> Result<CloudState> {
        let known = self.cloud.lock().unwrap();
        Ok(known.get(p).copied().unwrap_or(CloudState::Local))
    }
    fn evict(&self, p: &Path) -> Result<()> {
        self.set(p, CloudState::OnlyInCloud);
        Ok(())
    }
    fn download(&self, p: &Path) -> Result<()> {
        self.set(p, CloudState::Both);
        Ok(())
    }
    fn pdf_pages(&self, _: &Path) -> Result<u32> {
        Ok(7)
    }
    fn convert(&self, from: &[PathBuf], _: &Conversion, out: &Path, _: &Ctl) -> Result<()> {
        let mut all = String::new();
        for f in from {
            all.push_str(&fs::read_to_string(f).unwrap());
        }
        fs::write(out, &all).unwrap();
        if all.contains("broken") {
            return Err(CoreError::Invalid("Not readable.".into()));
        }
        Ok(())
    }
}

impl Fake {
    fn set(&self, p: &Path, s: CloudState) {
        self.cloud.lock().unwrap().insert(p.into(), s);
    }
}

struct Lab {
    _dir: tempfile::TempDir,
    root: PathBuf,
    engine: Engine,
    platform: Arc<Fake>,
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let platform = Arc::new(Fake {
            inner: DirPlatform::new(root.join("trash")),
            cloud: Mutex::default(),
        });
        let journal = Arc::new(Journal::open(&root.join("journal.db")).unwrap());
        Self {
            engine: Engine::new(journal, platform.clone()),
            _dir: dir,
            root,
            platform,
        }
    }
    fn file(&self, name: &str, body: &str) -> PathBuf {
        let p = self.root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, body).unwrap();
        p
    }
    /// Writes a file that changed `days` ago.
    fn aged(&self, name: &str, body: &str, days: u64) -> PathBuf {
        let p = self.file(name, body);
        let at = SystemTime::now() - Duration::from_secs(days * 86400);
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(at)
            .unwrap();
        p
    }
    fn run(&self, r: OpRequest, default_policy: ClashPolicy) -> Outcome {
        let ctl = Ctl::default();
        let plan = self.engine.plan(r, &ctl).unwrap();
        let c = Confirmation {
            default_policy,
            ..Default::default()
        };
        self.engine.execute(&plan.id, &c, &ctl).unwrap()
    }
    fn refuses(&self, r: OpRequest) -> String {
        self.engine
            .plan(r, &Ctl::default())
            .unwrap_err()
            .to_string()
    }
    fn undo(&self, o: &Outcome) -> Outcome {
        self.engine.undo(o.batch.unwrap(), &Ctl::default()).unwrap()
    }
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap()
}

#[test]
fn finds_every_kind_of_difference() {
    let lab = Lab::new();
    lab.aged("l/same.txt", "same", 5);
    lab.aged("r/same.txt", "same", 5);
    lab.aged("l/touched.txt", "equal", 5);
    lab.aged("r/touched.txt", "equal", 1);
    lab.aged("l/deep/edited.txt", "new text", 1);
    lab.aged("r/deep/edited.txt", "old", 5);
    lab.aged("l/older.txt", "aaaa", 5);
    lab.aged("r/older.txt", "bbbb", 1);
    lab.aged("l/hidden change.txt", "1234", 3);
    lab.aged("r/hidden change.txt", "4321", 3);
    lab.file("l/album/one.jpg", "1");
    lab.file("l/album/two.jpg", "2");
    lab.file("r/extra.txt", "x");
    lab.file("l/thing", "file");
    lab.file("r/thing/inside", "folder");
    lab.file("l/.DS_Store", "noise");
    let (l, r) = (lab.root.join("l"), lab.root.join("r"));
    let list = |contents| -> Vec<(String, Difference)> {
        compare(&l, &r, contents, &Ctl::default())
            .unwrap()
            .items
            .into_iter()
            .map(|i| (i.name, i.difference))
            .collect()
    };
    use Difference::*;
    let expected = [
        ("album", OnlyLeft),
        ("deep/edited.txt", LeftNewer),
        ("extra.txt", OnlyRight),
        ("older.txt", RightNewer),
        ("thing", Different),
    ]
    .map(|(n, d)| (n.to_owned(), d));
    assert_eq!(list(false), expected);
    assert!(list(true).contains(&("hidden change.txt".to_owned(), Different)));
    assert!(compare(&l, &l.join("deep"), false, &Ctl::default()).is_err());
    let stop = Ctl::default();
    stop.cancel();
    assert!(matches!(
        compare(&l, &r, false, &stop),
        Err(CoreError::Cancelled)
    ));
}

#[test]
fn sync_keeps_the_replaced_version_and_undo_brings_it_back() {
    let lab = Lab::new();
    let new = lab.file("l/a.txt", "new");
    let old = lab.file("r/a.txt", "old");
    lab.file("l/album/one.jpg", "1");
    let pair = |n: &str| SyncPair {
        source: lab.root.join("l").join(n),
        target: lab.root.join("r").join(n),
    };
    let copies = vec![pair("a.txt"), pair("album")];
    // Without an answer nothing is replaced.
    let out = lab.run(
        OpRequest::Sync {
            copies: vec![pair("a.txt")],
        },
        ClashPolicy::Skip,
    );
    assert_eq!((out.done, read(&old)), (0, "old".into()));
    let out = lab.run(OpRequest::Sync { copies }, ClashPolicy::Replace);
    assert!(out.failed.is_empty(), "{out:?}");
    assert_eq!((read(&new), read(&old)), ("new".into(), "new".into()));
    assert_eq!(read(lab.root.join("r/album/one.jpg")), "1");
    assert_eq!(read(lab.root.join("trash/a.txt")), "old");
    lab.undo(&out);
    assert_eq!(read(&old), "old");
    assert!(!lab.root.join("r/album").exists());

    for bad in [
        ("a.txt", "b.txt", "keep their names"),
        ("a.txt", "a.txt", "onto itself"),
    ] {
        let r = OpRequest::Sync {
            copies: vec![SyncPair {
                source: lab.root.join("l").join(bad.0),
                target: lab.root.join("l").join(bad.1),
            }],
        };
        assert!(lab.refuses(r).contains(bad.2), "{bad:?}");
    }
}

#[test]
fn conversions_never_replace_and_leave_nothing_behind() {
    let lab = Lab::new();
    let a = lab.file("a.png", "A");
    let b = lab.file("b.png", "B");
    lab.file("a.jpg", "mine");
    let jpeg = |sources: Vec<PathBuf>, max_side| OpRequest::Convert {
        sources,
        to: Conversion::Image {
            format: ImageFormat::Jpeg,
            max_side,
        },
    };
    let out = lab.run(jpeg(vec![a.clone(), b.clone()], None), ClashPolicy::Skip);
    assert_eq!(
        out.created,
        [lab.root.join("a 2.jpg"), lab.root.join("b.jpg")]
    );
    assert_eq!(
        (read(&a), read(lab.root.join("a.jpg"))),
        ("A".into(), "mine".into())
    );
    lab.undo(&out);
    assert!(!lab.root.join("b.jpg").exists() && a.exists());

    let merged = lab.run(
        OpRequest::Convert {
            sources: vec![b.clone(), a.clone()],
            to: Conversion::MergePdf { name: "All".into() },
        },
        ClashPolicy::Skip,
    );
    assert_eq!(merged.done, 1);
    assert_eq!(read(lab.root.join("All.pdf")), "BA", "in the given order");

    let bad = lab.file("bad.png", "broken");
    let out = lab.run(jpeg(vec![bad], Some(100)), ClashPolicy::Skip);
    assert_eq!(out.failed.len(), 1);
    assert!(
        fs::read_dir(&lab.root).unwrap().flatten().all(|e| !e
            .file_name()
            .to_string_lossy()
            .starts_with(".ferret")
            && e.file_name() != "bad 100px.jpg")
    );
    let text = lab.file("a.txt", "t");
    assert!(
        lab.refuses(jpeg(vec![text], None))
            .contains("cannot be converted")
    );
    assert!(lab.refuses(jpeg(vec![a], Some(1))).contains("between 16"));
}

#[test]
fn only_files_that_are_completely_in_icloud_leave_this_mac() {
    let lab = Lab::new();
    let safe = lab.file("c/safe.mov", "s");
    let busy = lab.file("c/uploading.mov", "u");
    let away = lab.file("c/away.mov", "");
    let local = lab.file("local.mov", "l");
    lab.platform.set(&safe, CloudState::Both);
    lab.platform.set(&busy, CloudState::NotUploaded);
    lab.platform.set(&away, CloudState::OnlyInCloud);
    let folder = OpRequest::Evict {
        paths: vec![lab.root.join("c")],
    };
    let plan = lab.engine.plan(folder.clone(), &Ctl::default()).unwrap();
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].source.as_ref(), Some(&safe));
    assert!(plan.warnings[0].contains("1 file is not completely in iCloud"));
    // A new edit between the preview and the answer keeps the file.
    lab.platform.set(&safe, CloudState::NotUploaded);
    let ctl = Ctl::default();
    let out = lab
        .engine
        .execute(&plan.id, &Confirmation::default(), &ctl)
        .unwrap();
    assert_eq!(out.failed[0].kind, "changed");
    lab.platform.set(&safe, CloudState::Both);
    let out = lab.run(folder, ClashPolicy::Skip);
    assert_eq!(out.done, 1);
    assert_eq!(
        lab.platform.cloud_state(&safe).unwrap(),
        CloudState::OnlyInCloud
    );
    lab.undo(&out);
    assert_eq!(lab.platform.cloud_state(&safe).unwrap(), CloudState::Both);
    let r = OpRequest::Evict { paths: vec![local] };
    assert!(lab.refuses(r).contains("None of these files"));
}

#[test]
fn automatic_rules_take_new_files_once() {
    let lab = Lab::new();
    let store = Store::in_memory().unwrap();
    let old = lab.file("in/old.pdf", "old");
    let mut rule = OrganizeRule {
        id: 0,
        name: "PDFs".into(),
        enabled: true,
        folder: lab.root.join("in"),
        kinds: vec![],
        name_glob: "*.pdf".into(),
        older_than_days: None,
        destination: "PDFs".into(),
        automatic: true,
    };
    store.save_rule(&rule).unwrap();
    // Turning a rule on leaves what is there already.
    organize::leave_alone(&store, &organize::evaluate(&[rule.clone()]).unwrap()).unwrap();
    let new = lab.file("in/new.pdf", "new");
    let first = organize::arrivals(&store).unwrap();
    assert!(
        first.unsettled && first.moves.is_empty(),
        "still being written"
    );
    std::thread::sleep(Duration::from_secs(4));
    let found = organize::arrivals(&store).unwrap();
    assert_eq!(
        found.moves.iter().map(|m| &m.source).collect::<Vec<_>>(),
        [&new]
    );
    organize::leave_alone(&store, &found.moves).unwrap();
    let out = lab.run(
        OpRequest::Organize { moves: found.moves },
        ClashPolicy::KeepBoth,
    );
    assert_eq!(read(lab.root.join("in/PDFs/new.pdf")), "new");
    lab.undo(&out);
    assert!(new.exists() && old.exists());
    std::thread::sleep(Duration::from_secs(4));
    assert!(
        organize::arrivals(&store).unwrap().moves.is_empty(),
        "an undone move is not repeated"
    );
    rule.id = store.rules().unwrap()[0].id;
    rule.automatic = false;
    store.save_rule(&rule).unwrap();
    assert!(organize::automatic(&store).unwrap().is_empty());
}

#[test]
fn a_pdf_is_split_into_parts_and_pages_are_checked() {
    let lab = Lab::new();
    let a = lab.file("a.pdf", "A");
    lab.file("a pages 4-6.pdf", "mine");
    let to = |to| OpRequest::Convert {
        sources: vec![a.clone()],
        to,
    };
    let out = lab.run(to(Conversion::SplitPdf { every: 3 }), ClashPolicy::Skip);
    let names = ["a pages 1-3.pdf", "a pages 4-6 2.pdf", "a page 7.pdf"];
    assert_eq!(out.created, names.map(|n| lab.root.join(n)));
    assert_eq!(read(lab.root.join("a pages 4-6.pdf")), "mine");
    lab.undo(&out);
    assert!(a.exists() && !lab.root.join("a page 7.pdf").exists());

    let turn = |degrees, pages| to(Conversion::RotatePdf { degrees, pages });
    let some = |from, to| Some(Pages { from, to });
    let out = lab.run(turn(90, some(2, 7)), ClashPolicy::Skip);
    assert_eq!(out.created, [lab.root.join("a turned.pdf")]);
    for (r, says) in [
        (to(Conversion::SplitPdf { every: 0 }), "at least one"),
        (to(Conversion::SplitPdf { every: 7 }), "nothing to split"),
        (turn(45, None), "90, 180"),
        (turn(90, some(0, 2)), "between 1 and 7"),
        (turn(90, some(3, 2)), "between 1 and 7"),
        (turn(90, some(1, 8)), "between 1 and 7"),
    ] {
        let e = lab.refuses(r);
        assert!(e.contains(says), "{e}");
    }
    let picture = lab.file("a.png", "p");
    lab.refuses(OpRequest::Convert {
        sources: vec![picture],
        to: Conversion::SplitPdf { every: 1 },
    });
}
