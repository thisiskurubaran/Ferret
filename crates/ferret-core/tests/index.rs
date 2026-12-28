//! Index and search tests on temporary folders.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::files::FileKind;
use ferret_core::index::Indexer;
use ferret_core::index::extract::NoProvider;
use ferret_core::index::names::Rec;
use ferret_core::organize::{self, OrganizeRule};
use ferret_core::platform::{Change, Host, Moment};
use ferret_core::search::{Filters, SearchMode, SearchRequest, search, search_names};
use ferret_core::store::{Settings, Store};
use ferret_core::task::Ctl;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn setup() -> (tempfile::TempDir, PathBuf, Arc<Indexer>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("files");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("node_modules/x")).unwrap();
    fs::write(
        root.join("docs/Quarterly Report.txt"),
        "Revenue grew. The zebra budget is final. ünï",
    )
    .unwrap();
    fs::write(root.join("docs/notes.md"), "nothing special").unwrap();
    fs::write(root.join("node_modules/x/report.js"), "zebra").unwrap();
    fs::write(root.join(".hidden"), "zebra").unwrap();
    let store = Arc::new(Store::in_memory().unwrap());
    store
        .save_settings(&Settings {
            roots: vec![root.clone()],
            ..Default::default()
        })
        .unwrap();
    let ix = Arc::new(Indexer::open(store, dir.path(), Arc::new(NoProvider)).unwrap());
    ix.scan(&Ctl::default()).unwrap();
    ix.index_contents(&Ctl::default()).unwrap();
    (dir, root, ix)
}

fn find(ix: &Indexer, text: &str) -> Vec<String> {
    let r = SearchRequest {
        text: text.into(),
        ..Default::default()
    };
    search(ix, &r, &HashMap::new())
        .unwrap()
        .into_iter()
        .map(|h| h.name)
        .collect()
}

#[test]
fn finds_names_and_contents_but_not_excluded_files() {
    let (_d, root, ix) = setup();
    assert_eq!(find(&ix, "qrep"), ["Quarterly Report.txt"]);
    assert_eq!(find(&ix, "zebra"), ["Quarterly Report.txt"]);
    assert_eq!(
        find(&ix, "content:\"zebra budget\""),
        ["Quarterly Report.txt"]
    );
    assert!(find(&ix, "content:\"budget zebra\"").is_empty());
    assert_eq!(find(&ix, "ext:md"), ["notes.md"]);
    assert_eq!(find(&ix, "kind:folder docs"), ["docs"]);
    assert!(find(&ix, &format!("report in:{}/node_modules", root.display())).is_empty());
    for odd in ["\"", "AND", "a:b", "(((", "*", "body:x OR", "ü"] {
        let _ = find(&ix, odd); // never an error
    }
    let r = SearchRequest {
        text: "zebra".into(),
        mode: SearchMode::Contents,
        ..Default::default()
    };
    let hit = &search(&ix, &r, &HashMap::new()).unwrap()[0];
    let units: Vec<u16> = hit.snippet.as_ref().unwrap().encode_utf16().collect();
    let (a, b) = hit.marks[0];
    assert_eq!(
        String::from_utf16(&units[a as usize..b as usize]).unwrap(),
        "zebra"
    );
}

#[test]
fn rescans_pick_up_changes_and_deletions() {
    let (_d, root, ix) = setup();
    fs::remove_file(root.join("docs/notes.md")).unwrap();
    fs::write(root.join("docs/giraffe.txt"), "tall okapi").unwrap();
    ix.scan(&Ctl::default()).unwrap();
    ix.index_contents(&Ctl::default()).unwrap();
    assert!(find(&ix, "notes").is_empty());
    assert_eq!(find(&ix, "okapi"), ["giraffe.txt"]);
}

#[test]
fn watching_follows_moves_and_deletes() {
    let (_d, root, ix) = setup();
    ix.watch(|| {}).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    fs::rename(root.join("docs"), root.join("papers")).unwrap();
    fs::write(root.join("papers/walrus.txt"), "x").unwrap();
    let start = Instant::now();
    loop {
        let r = SearchRequest {
            text: "quarterly".into(),
            ..Default::default()
        };
        let hits = search(&ix, &r, &HashMap::new()).unwrap();
        let moved = hits.len() == 1 && hits[0].path.starts_with(root.join("papers"));
        if moved && find(&ix, "walrus").len() == 1 {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{hits:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
    ix.unwatch();
}

/// Package managers fill `node_modules` with folders that link to each other. Following
/// those links while starting to watch once used 16 GB of memory and never finished.
#[test]
fn watching_does_not_follow_links() {
    let (_d, root, ix) = setup();
    let modules = root.join("shop/node_modules");
    let names: Vec<String> = (0..16).map(|i| format!("package-{i}")).collect();
    for n in &names {
        fs::create_dir_all(modules.join(n)).unwrap();
        for other in names.iter().filter(|o| *o != n) {
            std::os::unix::fs::symlink(modules.join(other), modules.join(n).join(other)).unwrap();
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let watched = ix.clone();
    std::thread::spawn(move || {
        watched.watch(|| {}).unwrap();
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(10))
        .expect("watching must start at once, whatever the folders link to");
    ix.unwatch();
}

#[test]
fn changes_in_excluded_folders_wake_nothing() {
    let (_d, root, ix) = setup();
    let noisy = root.join("shop/node_modules/cache");
    fs::create_dir_all(&noisy).unwrap();
    // Lets the events of the setup pass.
    std::thread::sleep(Duration::from_secs(1));
    let (tx, rx) = std::sync::mpsc::channel();
    ix.watch(move || {
        let _ = tx.send(());
    })
    .unwrap();
    while rx.recv_timeout(Duration::from_secs(2)).is_ok() {}
    fs::write(noisy.join("a.log"), "x").unwrap();
    assert!(rx.recv_timeout(Duration::from_secs(3)).is_err());
    fs::write(root.join("docs/fresh.txt"), "x").unwrap();
    rx.recv_timeout(Duration::from_secs(10))
        .expect("a searched folder is still followed");
    assert_eq!(find(&ix, "fresh").len(), 1);
    ix.unwatch();
}

#[test]
fn unreadable_folders_are_reported_and_not_forgotten() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, root, ix) = setup();
    let docs = root.join("docs");
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o000)).unwrap();
    ix.scan(&Ctl::default()).unwrap();
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(ix.status().unwrap().denied, [docs]);
    assert_eq!(find(&ix, "quarterly").len(), 1);
}

#[test]
fn frequent_files_rank_higher() {
    let recs: Vec<Rec> = ["/a/report one.txt", "/a/report two.txt"]
        .iter()
        .map(|p| Rec::new(p, FileKind::Document, 1, 0, None))
        .collect();
    let usage = HashMap::from([("/a/report two.txt".to_owned(), 5.0)]);
    let hits = search_names(&recs, "report", &Filters::default(), &usage, 10);
    assert_eq!(hits[0].name, "report two.txt");
}

/// Quality bar: name results under 50 ms on 500,000 files. Only meaningful with
/// optimisations, so `just bench` runs it in release mode.
#[test]
#[ignore = "run with `just bench`"]
fn half_a_million_names_under_50_ms() {
    let words = [
        "report", "invoice", "photo", "budget", "draft", "meeting", "summary", "holiday", "src",
        "main",
    ];
    let recs: Vec<Rec> = (0..500_000u64)
        .map(|i| {
            let w = |n: u64| {
                words[(blake3::hash(&(i * 7 + n).to_le_bytes()).as_bytes()[0] % 10) as usize]
            };
            Rec::new(
                &format!("/Users/me/{}/{}/{}-{}-{i}.txt", w(1), w(2), w(3), w(4)),
                FileKind::Document,
                i,
                i as i64,
                None,
            )
        })
        .collect();
    let usage = HashMap::new();
    let mut times = Vec::new();
    for q in [
        "r",
        "re",
        "report",
        "invbud",
        "holiday 4999",
        "zzzz",
        "main draft",
    ]
    .iter()
    .cycle()
    .take(70)
    {
        let t = Instant::now();
        let hits = search_names(&recs, q, &Filters::default(), &usage, 200);
        times.push(t.elapsed());
        assert!(hits.len() <= 200);
    }
    times.sort();
    println!("median {:?}, worst {:?}", times[35], times[69]);
    assert!(
        times[69] < Duration::from_millis(50),
        "worst {:?}",
        times[69]
    );
}

#[test]
fn organizing_rules_and_suggestions() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..6 {
        fs::write(dir.path().join(format!("Screenshot {i}.png")), "").unwrap();
        fs::write(dir.path().join(format!("Invoice {i}.pdf")), "").unwrap();
    }
    let s = organize::suggest(dir.path()).unwrap();
    assert_eq!(s.len(), 2);
    assert!(s.iter().all(|s| s.moves.len() == 6));
    let mut rule = OrganizeRule {
        automatic: false,
        id: 0,
        name: "Invoices".into(),
        enabled: true,
        folder: dir.path().into(),
        kinds: vec![],
        name_glob: "invoice*".into(),
        older_than_days: None,
        destination: "Paid/{ext}".into(),
    };
    let moves = organize::evaluate(&[rule.clone()]).unwrap();
    assert_eq!(moves.len(), 6);
    assert_eq!(moves[0].dest_dir, dir.path().join("Paid/pdf"));
    rule.older_than_days = Some(1);
    assert!(organize::evaluate(&[rule.clone()]).unwrap().is_empty());
    rule.destination = "../out".into();
    assert!(rule.validate().is_err());
}

/// A history whose answer the test chooses.
#[derive(Default)]
struct History(std::sync::Mutex<Option<Vec<Change>>>);

impl Host for History {
    fn moment(&self, _: &[PathBuf]) -> Option<Moment> {
        Some(Moment {
            event: 1,
            history: "a".into(),
        })
    }
    fn changed_since(&self, _: &[PathBuf], _: &Moment) -> Option<Vec<Change>> {
        self.0.lock().unwrap().clone()
    }
    fn saves_energy(&self) -> bool {
        true
    }
}

fn change(folder: &Path, below: bool) -> Change {
    Change {
        folder: folder.into(),
        below,
    }
}

fn with_history() -> (tempfile::TempDir, PathBuf, Indexer, Arc<History>) {
    let (dir, root, ix) = setup();
    let history = Arc::new(History::default());
    let ix = Arc::into_inner(ix).unwrap().with_host(history.clone());
    let ctl = Ctl::default();
    // The first time nothing is known yet, and later a history with gaps does not help.
    *history.0.lock().unwrap() = Some(vec![]);
    assert!(ix.catch_up(&ctl).unwrap());
    assert!(!ix.catch_up(&ctl).unwrap());
    (dir, root, ix, history)
}

#[test]
fn a_start_reads_only_changed_folders() {
    let (_d, root, ix, history) = with_history();
    let ctl = Ctl::default();
    let docs = root.join("docs");
    fs::create_dir_all(root.join("new/deep")).unwrap();
    fs::write(root.join("new/deep/ibis.txt"), "x").unwrap();
    fs::write(docs.join("lynx.txt"), "x").unwrap();
    // Without news about it a change stays unknown: nothing else was read.
    assert!(!ix.catch_up(&ctl).unwrap());
    assert!(find(&ix, "lynx").is_empty());
    // A new folder is read to the bottom.
    *history.0.lock().unwrap() = Some(vec![change(&root, false), change(&docs, false)]);
    assert!(!ix.catch_up(&ctl).unwrap());
    assert_eq!(find(&ix, "lynx"), ["lynx.txt"]);
    assert_eq!(find(&ix, "ibis"), ["ibis.txt"]);
    // The last files of a folder, and a folder that is gone.
    for f in fs::read_dir(&docs).unwrap() {
        fs::remove_file(f.unwrap().path()).unwrap();
    }
    fs::remove_dir_all(root.join("new")).unwrap();
    *history.0.lock().unwrap() = Some(vec![change(&root, false), change(&docs, false)]);
    assert!(!ix.catch_up(&ctl).unwrap());
    assert!(find(&ix, "lynx").is_empty() && find(&ix, "zebra").is_empty());
    assert!(find(&ix, "ibis").is_empty());
    assert_eq!(find(&ix, "docs"), ["docs"]);
}

#[test]
fn unclear_news_leads_to_a_full_scan() {
    let (_d, root, ix, history) = with_history();
    let ctl = Ctl::default();
    let set = |c| *history.0.lock().unwrap() = c;
    set(None);
    assert!(ix.catch_up(&ctl).unwrap());
    set(Some(vec![change(&root.join("docs"), true)]));
    assert!(ix.catch_up(&ctl).unwrap());
    set(Some(vec![change(root.parent().unwrap(), true)]));
    assert!(ix.catch_up(&ctl).unwrap());
    // Folders that are left out do not matter.
    set(Some(vec![change(&root.join("node_modules"), true)]));
    assert!(!ix.catch_up(&ctl).unwrap());
    // Another folder took the place of a known one.
    fs::rename(root.join("docs"), root.join("old")).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("docs/oryx.txt"), "x").unwrap();
    let past = fs::File::open(root.join("docs")).unwrap();
    past.set_modified(std::time::SystemTime::now() - Duration::from_secs(900))
        .unwrap();
    set(Some(vec![change(&root, false)]));
    assert!(ix.catch_up(&ctl).unwrap());
    assert_eq!(find(&ix, "oryx"), ["oryx.txt"]);
    // The user asks for it, or changes what is searched.
    set(Some(vec![]));
    ix.look_again().unwrap();
    assert!(ix.catch_up(&ctl).unwrap());
    ix.configure(&Settings {
        roots: vec![root.join("old")],
        ..Default::default()
    })
    .unwrap();
    assert!(ix.catch_up(&ctl).unwrap());
    assert!(find(&ix, "oryx").is_empty());
}

#[test]
fn generated_code_is_found_by_name_unless_wanted() {
    let (_d, root, ix) = setup();
    let ctl = Ctl::default();
    for (path, text) in [
        ("shop/Pods/Net.swift", "let okapi = 1"),
        ("shop/vendor/invoice.txt", "okapi for a client"),
        (
            "shop/api.go",
            "// Code generated by x. DO NOT EDIT.\nvar okapi = 1",
        ),
        ("shop/own.go", "var okapi = 1"),
        ("shop/app.min.js", "okapi()"),
    ] {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    ix.scan(&ctl).unwrap();
    let check = |skip: bool| {
        ix.configure(&Settings {
            roots: vec![root.clone()],
            skip_generated: skip,
            ..Default::default()
        })
        .unwrap();
        ix.index_contents(&ctl).unwrap();
        assert_eq!(ix.status().unwrap().pending, 0);
        let mut found = find(&ix, "content:okapi");
        found.sort();
        found
    };
    let own = ["invoice.txt", "own.go"];
    assert_eq!(check(true), own);
    assert_eq!(find(&ix, "net.swift"), ["Net.swift"]);
    assert_eq!(
        check(false),
        ["Net.swift", "api.go", "app.min.js", "invoice.txt", "own.go"]
    );
    assert_eq!(check(true), own);
}

/// The place of the home folder must not decide: only folders below it count.
#[test]
fn a_searched_folder_may_have_any_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("build");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("own.rs"), "okapi").unwrap();
    let store = Arc::new(Store::in_memory().unwrap());
    let settings = Settings {
        roots: vec![root],
        ..Default::default()
    };
    store.save_settings(&settings).unwrap();
    let ix = Indexer::open(store, dir.path(), Arc::new(NoProvider)).unwrap();
    ix.scan(&Ctl::default()).unwrap();
    ix.index_contents(&Ctl::default()).unwrap();
    assert_eq!(find(&ix, "content:okapi"), ["own.rs"]);
}

#[test]
fn insides_of_libraries_are_left_out_and_an_older_index_is_cleaned() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("files");
    let library = root.join("Photos Library.photoslibrary/resources");
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("okapi.txt"), "okapi").unwrap();
    fs::create_dir_all(root.join("App.xcodeproj/xcuserdata")).unwrap();
    fs::write(root.join("App.xcodeproj/project.pbxproj"), "okapi").unwrap();
    fs::write(root.join("App.xcodeproj/xcuserdata/okapi.plist"), "x").unwrap();
    let store = Arc::new(Store::in_memory().unwrap());
    let settings = Settings {
        roots: vec![root.clone()],
        ..Default::default()
    };
    store.save_settings(&settings).unwrap();
    let history = Arc::new(History(std::sync::Mutex::new(Some(vec![]))));
    let ix = Indexer::open(store.clone(), dir.path(), Arc::new(NoProvider))
        .unwrap()
        .with_host(history);
    let ctl = Ctl::default();
    ix.catch_up(&ctl).unwrap();
    ix.index_contents(&ctl).unwrap();
    assert_eq!(find(&ix, "photoslibrary"), ["Photos Library.photoslibrary"]);
    assert_eq!(find(&ix, "okapi"), ["project.pbxproj"]);
    assert!(!ix.catch_up(&ctl).unwrap());

    // What an older version noted down has no such choice in it.
    let mut known: serde_json::Value = store.get("known").unwrap().unwrap();
    known.as_object_mut().unwrap().remove("choice");
    store.set("known", &known).unwrap();
    assert!(ix.catch_up(&ctl).unwrap());
    assert!(!ix.catch_up(&ctl).unwrap());
}

#[test]
fn content_filters_apply_before_the_limit_and_keep_the_order() {
    let (_d, root, ix) = setup();
    for i in 0..60 {
        let text = "quokka ".repeat(i + 1) + &"other words ".repeat(400);
        fs::write(root.join(format!("docs/{i}.txt")), &text).unwrap();
        fs::write(root.join(format!("docs/{i}.md")), &text).unwrap();
    }
    let ctl = Ctl::default();
    ix.scan(&ctl).unwrap();
    ix.index_contents(&ctl).unwrap();
    let r = SearchRequest {
        text: "quokka ext:md".into(),
        mode: SearchMode::Contents,
        limit: 20,
        ..Default::default()
    };
    let hits = search(&ix, &r, &HashMap::new()).unwrap();
    assert_eq!(hits.len(), 20);
    assert!(hits.iter().all(|h| h.name.ends_with(".md")));
    assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
    assert!(hits.iter().all(|h| !h.marks.is_empty()));
}
