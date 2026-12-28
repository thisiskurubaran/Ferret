//! The disk map and similar photos, on temporary folders.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_clean::scanners::{DiskMap, Look, similar_photos};
use ferret_core::platform::{Change, Host, Moment, PlainHost};
use ferret_core::task::Ctl;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn write(root: &Path, name: &str, bytes: usize) -> PathBuf {
    let p = root.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, vec![7; bytes]).unwrap();
    p
}

const MB: usize = 1 << 20;

#[test]
fn map_measures_and_follows_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let film = write(&root, "a/films/film.mov", 6 * MB);
    write(&root, "a/notes.txt", 100);
    write(&root, "b.zip", 2 * MB);
    fs::hard_link(&film, root.join("a/films/same.mov")).unwrap();
    std::os::unix::fs::symlink("/", root.join("a/everything")).unwrap();
    let mut map = DiskMap::new(&root, &PlainHost, &Ctl::default()).unwrap();
    let names = |map: &mut DiskMap, p: &Path| -> Vec<String> {
        let v = map.view(p).unwrap();
        v.items.into_iter().map(|i| i.name).collect()
    };
    assert_eq!(names(&mut map, &root), ["a", "b.zip"]);
    let top = map.view(&root).unwrap();
    assert!(
        (8 * MB as u64..9 * MB as u64).contains(&top.bytes),
        "{top:?}"
    );
    assert_eq!(
        top.files, 5,
        "a hard link shares the size, the link counts as itself"
    );
    let a = map.view(&root.join("a")).unwrap();
    assert_eq!((a.items.len(), a.small_files), (1, 2));
    assert_eq!(a.items[0].path, root.join("a/films"));

    let away = root.join("moved");
    fs::rename(root.join("a/films"), &away).unwrap();
    assert!(map.view(&root.join("a")).unwrap().items.is_empty());
    assert!(map.view(&root).unwrap().bytes < 3 * MB as u64);
    fs::rename(&away, root.join("a/films")).unwrap();
    map.view(&root.join("a")).unwrap();
    assert_eq!(
        map.view(&root).unwrap().bytes,
        top.bytes,
        "undo brings it back"
    );

    assert!(map.view(Path::new("/etc")).is_none());
    assert!(map.view(&root.join("b.zip/no")).is_none());
    assert!(DiskMap::new(&root.join("missing"), &PlainHost, &Ctl::default()).is_err());
    let stop = Ctl::default();
    stop.cancel();
    assert!(DiskMap::new(&root, &PlainHost, &stop).is_err());
}

#[test]
fn similar_photos_are_grouped_and_different_ones_are_not() {
    let dir = tempfile::tempdir().unwrap();
    let size = 60 << 10;
    for name in [
        "beach.jpg",
        "beach small.jpg",
        "beach blue.jpg",
        "city.jpg",
        "broken.jpg",
    ] {
        write(dir.path(), name, size);
    }
    write(dir.path(), "beach icon.png", 100);
    write(dir.path(), "beach.pdf", size);
    let look = |p: &Path| {
        let name = p.file_name()?.to_string_lossy().into_owned();
        assert!(name != "beach icon.png" && name != "beach.pdf");
        let (vector, color, width) = match name.as_str() {
            "beach.jpg" => ([0.0, 1.0], 10, 4000),
            "beach small.jpg" => ([0.1, 1.1], 15, 800),
            "beach blue.jpg" => ([0.0, 1.0], 200, 4000),
            "city.jpg" => ([1.0, 0.0], 10, 4000),
            _ => return None,
        };
        Some(Look {
            vector: vector.to_vec(),
            colors: vec![color; 48],
            width,
            height: width / 2,
        })
    };
    let found = similar_photos(&[dir.path().into()], look, &Ctl::default()).unwrap();
    assert_eq!(found.len(), 1);
    let names: Vec<_> = found[0]
        .photos
        .iter()
        .map(|p| p.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["beach.jpg", "beach small.jpg"], "largest first");
}

/// A disk whose change history the test writes. `None` is a gap.
struct History(Mutex<Option<Vec<Change>>>);

impl History {
    fn set(&self, folders: &[&Path]) {
        let one = |f: &&Path| Change {
            folder: f.into(),
            below: false,
        };
        *self.0.lock().unwrap() = Some(folders.iter().map(one).collect());
    }
}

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
}

/// Everything a map shows, folder by folder.
fn all(map: &mut DiskMap, path: &Path) -> Vec<(PathBuf, u64, u64, u64)> {
    let v = map.view(path).unwrap();
    let mut out = vec![(v.path, v.bytes, v.files, v.unreadable)];
    let mut items = v.items;
    items.sort_by(|a, b| a.path.cmp(&b.path));
    for i in items {
        if i.is_dir {
            out.extend(all(map, &i.path));
        } else {
            out.push((i.path, i.bytes, i.files, 0));
        }
    }
    out
}

#[test]
fn a_map_is_brought_up_to_date_by_measuring_only_what_changed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let p = |n: &str| root.join(n);
    write(&root, "a/films/film.mov", 6 * MB);
    write(&root, "a/deep/er/x.bin", 3 * MB);
    write(&root, "a/small/one.txt", 100);
    write(&root, "b/y.bin", 2 * MB);
    write(&root, "swap/new/z.bin", 4 * MB);
    write(&root, "same/s.bin", 2 * MB);
    let (host, ctl) = (History(Mutex::new(None)), Ctl::default());
    let mut map = DiskMap::new(&root, &host, &ctl).unwrap();
    assert!(map.refreshed(&host, &ctl).unwrap().is_none(), "a gap");

    // Without news nothing is measured again.
    write(&root, "same/more.bin", 5 * MB);
    host.set(&[]);
    let before = all(&mut map, &root);
    let mut now = map.refreshed(&host, &ctl).unwrap().unwrap();
    assert_eq!(all(&mut now, &root), before);

    // Grown, added, removed, one that was too small to be listed, and a swapped folder.
    write(&root, "a/films/film.mov", 9 * MB);
    write(&root, "a/new/sub/n.bin", 7 * MB);
    write(&root, "a/small/two.bin", 2 * MB);
    fs::remove_dir_all(p("b")).unwrap();
    fs::rename(p("a/deep"), p("moved")).unwrap();
    fs::rename(p("swap/new"), p("a/deep")).unwrap();
    let news = [
        p("a/films"),
        p("a/new/sub"),
        p("a/small"),
        p("b"),
        p("a"),
        p("swap"),
        p("same"),
        root.clone(),
        PathBuf::from("/elsewhere"),
    ];
    host.set(&news.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    let mut now = map.refreshed(&host, &ctl).unwrap().unwrap();
    let mut whole = DiskMap::new(&root, &host, &ctl).unwrap();
    assert_eq!(all(&mut now, &root), all(&mut whole, &root));

    // Changes deep down reach the sizes of all folders above.
    write(&root, "moved/er/x.bin", 12 * MB);
    host.set(&[&p("moved/er")]);
    let mut now = now.refreshed(&host, &ctl).unwrap().unwrap();
    let mut whole = DiskMap::new(&root, &host, &ctl).unwrap();
    assert_eq!(all(&mut now, &root), all(&mut whole, &root));

    // Also after something was moved away and back while the map was open.
    fs::rename(p("moved"), p("a/away")).unwrap();
    now.view(&root).unwrap();
    fs::rename(p("a/away"), p("moved")).unwrap();
    host.set(&[&root, &p("a")]);
    let mut now = now.refreshed(&host, &ctl).unwrap().unwrap();
    assert_eq!(all(&mut now, &root), all(&mut whole, &root));

    let stop = Ctl::default();
    stop.cancel();
    assert!(now.refreshed(&host, &stop).is_err());
}

#[test]
fn a_map_is_there_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, file) = (base.join("disk"), base.join("map.json"));
    assert!(DiskMap::load(&file).is_none());
    // Deeper than what readers of nested JSON accept.
    write(&root, &format!("{}deep.bin", "d/".repeat(150)), 2 * MB);
    write(&root, "films/film.mov", 6 * MB);
    let (host, ctl) = (History(Mutex::new(Some(vec![]))), Ctl::default());
    let mut map = DiskMap::new(&root, &host, &ctl).unwrap();
    map.view(&root.join("films")).unwrap();
    map.save(&file).unwrap();
    let mut again = DiskMap::load(&file).unwrap();
    assert!(again.is_same(&map));
    assert_eq!(again.last_view().unwrap().path, root.join("films"));
    assert_eq!(all(&mut again, &root), all(&mut map, &root));
    assert!(again.refreshed(&host, &ctl).unwrap().is_some());

    // The folder looked at last is gone, then the whole disk.
    map.view(&root.join("films")).unwrap();
    fs::remove_dir_all(root.join("films")).unwrap();
    assert_eq!(map.last_view().unwrap().path, root);
    fs::remove_dir_all(&root).unwrap();
    assert!(map.last_view().is_none());

    for broken in ["", "{}", "[1]"] {
        fs::write(&file, broken).unwrap();
        assert!(DiskMap::load(&file).is_none());
    }
}
