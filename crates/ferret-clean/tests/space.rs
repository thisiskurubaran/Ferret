//! The disk map and similar photos, on temporary folders.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_clean::scanners::{DiskMap, Look, broken_links, similar_photos, small_folders};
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

#[test]
fn folder_sizes_come_from_the_map_and_small_ones_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root, "big/a", 3 * MB);
    write(&root, "small/b", 5000);
    write(&root, "file", 2 * MB);
    fs::create_dir(root.join("empty")).unwrap();
    let map = DiskMap::new(&root, &PlainHost, &Ctl::default()).unwrap();
    let known = map.sizes(&root).unwrap();
    assert_eq!(known.len(), 1);
    assert!(known["big"] >= 3 * MB as u64);
    let rest = small_folders(&root, &known, &Ctl::default())
        .unwrap()
        .unwrap();
    assert_eq!(rest.len(), 2, "{rest:?}");
    assert!((5000..100_000).contains(&rest["small"]), "{rest:?}");
    assert!(map.sizes(Path::new("/nowhere")).is_none());
    assert!(map.covers(&root.join("small")) && !map.covers(Path::new("/nowhere")));
    assert!(map.sizes(&root.join("small")).is_none());
}

#[test]
fn growth_names_the_folders_that_explain_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("disk");
    let notes = dir.path().join("notes");
    write(&root, "home/films/old", 30 * MB);
    write(&root, "home/music/old", 2 * MB);
    let ctl = Ctl::default();
    let first = DiskMap::new(&root, &PlainHost, &ctl).unwrap();
    assert_eq!(first.growth(&notes, None).since, None, "nothing noted yet");
    first.note(&notes).unwrap();
    first.note(&notes).unwrap();
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 1, "once a day");
    // Pretend that the note is a week old.
    let note = fs::read_dir(&notes)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let week = first.updated() - 7 * 86400;
    let name = note.file_name().unwrap().to_str().unwrap();
    let old = notes.join(name.replace(&first.updated().to_string(), &week.to_string()));
    let text = fs::read_to_string(&note).unwrap();
    fs::write(
        &old,
        text.replace(&first.updated().to_string(), &week.to_string()),
    )
    .unwrap();
    fs::remove_file(&note).unwrap();

    write(&root, "home/films/new", 40 * MB);
    write(&root, "home/cache/x", 25 * MB);
    write(&root, "home/music/new", MB);
    let map = DiskMap::new(&root, &PlainHost, &ctl).unwrap();
    let g = map.growth(&notes, None);
    assert_eq!((g.since, g.times.as_slice()), (Some(week), &[week][..]));
    let found: Vec<_> = g.folders.iter().map(|f| f.path.clone()).collect();
    assert_eq!(found, [root.join("home/films"), root.join("home/cache")]);
    assert_eq!(g.folders[1].before, 0, "it was not there");
    assert!(g.now - g.before > 65 * MB as u64 && !g.read_less);

    fs::write(&old, "junk").unwrap();
    assert_eq!(
        map.growth(&notes, None).since,
        None,
        "a damaged note is no answer"
    );
}

#[test]
fn only_links_that_lead_nowhere_are_broken() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = write(&root, "a.txt", 10);
    write(&root, "sub/b.txt", 10);
    let at = |n: &str| root.join(n);
    symlink(&a, at("good")).unwrap();
    symlink("sub", at("good folder")).unwrap();
    symlink("gone.txt", at("sub/bad")).unwrap();
    symlink("/nowhere/at/all", at("bad too")).unwrap();
    symlink("/Volumes/Not Connected/x", at("other disk")).unwrap();
    // The flag Finder sets on alias files.
    let mut info = [0_u8; 32];
    info[8] = 0x80;
    for n in ["alias", "alias gone"] {
        xattr::set(write(&root, n, 9), "com.apple.FinderInfo", &info).unwrap();
    }
    let gone = |p: &Path| p.ends_with("alias gone");
    let found = broken_links(std::slice::from_ref(&root), gone, &Ctl::default()).unwrap();
    let paths: Vec<_> = found.iter().map(|b| b.path.clone()).collect();
    assert_eq!(paths, [at("alias gone"), at("bad too"), at("sub/bad")]);
    assert_eq!(found[2].target.as_deref(), Some(Path::new("gone.txt")));
    assert_eq!(found[0].target, None);
}
