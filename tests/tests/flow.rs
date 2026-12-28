//! Scan, preview, trash, undo: the paths a person takes through several crates.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_clean::{rules, scanners};
use ferret_core::index::Indexer;
use ferret_core::index::extract::NoProvider;
use ferret_core::journal::Journal;
use ferret_core::ops::{Confirmation, Engine, OpRequest};
use ferret_core::platform::DirPlatform;
use ferret_core::search::{SearchRequest, search};
use ferret_core::store::{Settings, Store};
use ferret_core::task::Ctl;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

#[test]
fn junk_goes_to_trash_with_its_reason_and_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let modules = home.join("Projects/site/node_modules");
    fs::create_dir_all(modules.join("react")).unwrap();
    fs::write(home.join("Projects/site/package.json"), "{}").unwrap();
    fs::write(modules.join("react/index.js"), "x").unwrap();
    let engine = Engine::new(
        Arc::new(Journal::open(&home.join("journal.db")).unwrap()),
        Arc::new(DirPlatform::new(home.join("trash"))),
    );
    let found = scanners::junk(
        &rules::builtin().unwrap(),
        &home,
        &[home.join("Projects")],
        &Default::default(),
        &Ctl::default(),
    )
    .unwrap();
    let item = found.iter().find(|c| c.path == modules).unwrap();
    assert!(!item.reason.is_empty());

    let reasons = HashMap::from([(item.path.clone(), item.reason.clone())]);
    let plan = engine
        .plan(
            OpRequest::Trash {
                paths: vec![item.path.clone()],
                reasons,
            },
            &Ctl::default(),
        )
        .unwrap();
    assert_eq!(plan.items[0].reason.as_ref(), Some(&item.reason));
    assert!(modules.exists(), "a preview changes nothing");
    let out = engine
        .execute(&plan.id, &Confirmation::default(), &Ctl::default())
        .unwrap();
    assert!(!modules.exists());
    engine.undo(out.batch.unwrap(), &Ctl::default()).unwrap();
    assert!(modules.join("react/index.js").exists());
}

#[test]
fn a_moved_file_is_found_at_its_new_place() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let (docs, done) = (home.join("docs"), home.join("docs/done"));
    fs::create_dir_all(&done).unwrap();
    fs::write(
        docs.join("lease.txt"),
        "Pets are allowed in the garden flat.",
    )
    .unwrap();
    let store = Arc::new(Store::in_memory().unwrap());
    let index = Indexer::open(store.clone(), &home.join("data"), Arc::new(NoProvider)).unwrap();
    index
        .configure(&Settings {
            roots: vec![docs.clone()],
            ..Default::default()
        })
        .unwrap();
    index.scan(&Ctl::default()).unwrap();
    index.index_contents(&Ctl::default()).unwrap();
    let find = |text: &str| {
        let r = SearchRequest {
            text: text.into(),
            limit: 10,
            ..Default::default()
        };
        search(&index, &r, &HashMap::new())
            .unwrap()
            .into_iter()
            .map(|h| h.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(find("garden"), [docs.join("lease.txt")]);

    let engine = Engine::new(
        Arc::new(Journal::open(&home.join("journal.db")).unwrap()),
        Arc::new(DirPlatform::new(home.join("trash"))),
    );
    let plan = engine
        .plan(
            OpRequest::Move {
                sources: vec![docs.join("lease.txt")],
                dest_dir: done.clone(),
            },
            &Ctl::default(),
        )
        .unwrap();
    engine
        .execute(&plan.id, &Confirmation::default(), &Ctl::default())
        .unwrap();
    index.scan(&Ctl::default()).unwrap();
    index.index_contents(&Ctl::default()).unwrap();
    assert_eq!(find("garden"), [done.join("lease.txt")]);
    assert_eq!(find("lease"), [done.join("lease.txt")]);
}
