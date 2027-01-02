//! Native calls that can be checked without a user interface.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_core::index::extract::TextProvider;
use ferret_core::ops::{Conversion, ImageFormat, Pages};
use ferret_core::platform::{CloudState, Host, Platform};
use ferret_core::task::Ctl;
use ferret_macos::alias::{self, Leads};
use ferret_macos::host::MacHost;
use ferret_macos::platform::MacPlatform;
use ferret_macos::text::MacText;
use ferret_macos::{image, photos, servers, workspace};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Draws text into a PNG or PDF with tools every Mac has.
fn render(dir: &Path, text: &str) -> (PathBuf, PathBuf) {
    let html = dir.join("a.txt");
    fs::write(&html, text).unwrap();
    let pdf = dir.join("a.pdf");
    let out = Command::new("/usr/sbin/cupsfilter")
        .arg(&html)
        .output()
        .unwrap();
    fs::write(&pdf, out.stdout).unwrap();
    let png = dir.join("a.png");
    fs::write(&png, image::thumbnail(&pdf, 1024).unwrap()).unwrap();
    (pdf, png)
}

#[test]
fn reads_pdf_text_and_recognises_text_in_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let (pdf, png) = render(dir.path(), "Quarterly giraffe budget 4217\n");
    let text = MacText.pdf_text(&pdf, 1 << 20).unwrap();
    assert!(text.contains("giraffe budget 4217"), "{text}");
    assert!(MacText.pdf_text(&pdf, 5).unwrap().len() <= 5);
    let seen = MacText.image_text(&png).unwrap().to_lowercase();
    assert!(seen.contains("giraffe"), "{seen}");
    fs::write(dir.path().join("bad.pdf"), "junk").unwrap();
    assert!(MacText.pdf_text(&dir.path().join("bad.pdf"), 10).is_err());
}

#[test]
fn thumbnails_and_icons_are_png() {
    let dir = tempfile::tempdir().unwrap();
    let (_, png) = render(dir.path(), "x");
    for data in [
        image::thumbnail(&png, 128).unwrap(),
        image::icon(Path::new("/System/Applications/Calculator.app"), 64).unwrap(),
    ] {
        assert_eq!(&data[..4], b"\x89PNG");
    }
}

#[test]
fn copies_all_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let ok = Command::new("/bin/chmod")
        .args(["+a", "everyone deny delete"])
        .arg(&a)
        .status()
        .unwrap();
    assert!(ok.success());
    Command::new("/usr/bin/xattr")
        .args(["-w", "org.ferret.t", "v"])
        .arg(&a)
        .status()
        .unwrap();
    MacPlatform.copy_metadata(&a, &b).unwrap();
    let ls = Command::new("/bin/ls").arg("-le").arg(&b).output().unwrap();
    assert!(
        String::from_utf8_lossy(&ls.stdout).contains("deny delete"),
        "ACLs are kept"
    );
    assert_eq!(fs::read_to_string(&b).unwrap(), "b");
    assert_eq!(
        fs::metadata(&a).unwrap().modified().unwrap(),
        fs::metadata(&b).unwrap().modified().unwrap()
    );
    Command::new("/bin/chmod")
        .arg("-N")
        .args([&a, &b])
        .status()
        .unwrap();
}

#[test]
fn lists_volumes_and_apps() {
    assert!(
        workspace::volumes()
            .iter()
            .any(|v| v.path == Path::new("/") && v.total > 0 && !v.ejectable)
    );
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.txt");
    fs::write(&f, "a").unwrap();
    assert!(workspace::apps_for(&f).iter().any(|a| a.name == "TextEdit"));
    assert!(workspace::open_link("file:///etc/passwd").is_err());
}

fn convert(sources: &[&PathBuf], to: Conversion, out: &Path) -> ferret_core::Result<()> {
    let sources: Vec<PathBuf> = sources.iter().map(|p| (*p).clone()).collect();
    MacPlatform.convert(&sources, &to, out, &Ctl::default())
}

/// A property `sips` reports, such as `pixelWidth`.
fn property(path: &Path, name: &str) -> String {
    let out = Command::new("/usr/bin/sips")
        .args(["-g", name])
        .arg(path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.rsplit(": ").next().unwrap_or("").trim().to_owned()
}

#[test]
fn converts_and_resizes_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let icon = dir.path().join("icon.png");
    let app = Path::new("/System/Applications/Calculator.app");
    fs::write(&icon, image::icon(app, 512).unwrap()).unwrap();
    let wide: u32 = property(&icon, "pixelWidth").parse().unwrap();
    for (format, name, kind) in [
        (ImageFormat::Jpeg, "a.jpg", "jpeg"),
        (ImageFormat::Png, "a.png", "png"),
        (ImageFormat::Heic, "a.heic", "heic"),
        (ImageFormat::Tiff, "a.tiff", "tiff"),
    ] {
        let image = |max_side| Conversion::Image { format, max_side };
        let out = dir.path().join(name);
        convert(&[&icon], image(None), &out).unwrap();
        assert_eq!(property(&out, "format"), kind);
        assert_eq!(property(&out, "pixelWidth"), wide.to_string());
        let small = dir.path().join(format!("small-{name}"));
        convert(&[&icon], image(Some(100)), &small).unwrap();
        assert_eq!(property(&small, "pixelWidth"), "100");
        let same = dir.path().join(format!("same-{name}"));
        convert(&[&icon], image(Some(9000)), &same).unwrap();
        assert_eq!(
            property(&same, "pixelWidth"),
            wide.to_string(),
            "never enlarged"
        );
    }
    // The transparent corner of the icon becomes white, not black.
    let bmp = dir.path().join("a.bmp");
    Command::new("/usr/bin/sips")
        .args(["-s", "format", "bmp"])
        .arg(dir.path().join("a.jpg"))
        .arg("--out")
        .arg(&bmp)
        .output()
        .unwrap();
    let last = fs::read(&bmp).unwrap();
    let start = u32::from_le_bytes(last[10..14].try_into().unwrap()) as usize;
    assert!(
        last[start..start + 3].iter().all(|b| *b > 240),
        "white corner"
    );

    let bad = dir.path().join("bad.png");
    fs::write(&bad, "junk").unwrap();
    let to = Conversion::Image {
        format: ImageFormat::Png,
        max_side: None,
    };
    assert!(convert(&[&bad], to, &dir.path().join("out.png")).is_err());
}

#[test]
fn turned_photos_become_upright() {
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render(dir.path(), "tall page");
    let photo = dir.path().join("photo.jpg");
    let jpeg = |max_side| Conversion::Image {
        format: ImageFormat::Jpeg,
        max_side,
    };
    convert(&[&page], jpeg(Some(400)), &photo).unwrap();
    let (w, h) = (
        property(&photo, "pixelWidth"),
        property(&photo, "pixelHeight"),
    );
    assert_ne!(w, h);
    // Orientation 6 in the EXIF header: the camera was held sideways.
    let mut raw = fs::read(&photo).unwrap();
    let exif: &[u8] = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    raw.splice(2..2, exif.iter().copied());
    let turned = dir.path().join("turned.jpg");
    fs::write(&turned, raw).unwrap();
    let out = dir.path().join("upright.jpg");
    convert(&[&turned], jpeg(None), &out).unwrap();
    assert_eq!(
        (property(&out, "pixelWidth"), property(&out, "pixelHeight")),
        (h, w)
    );
    let print = photos::print(&turned).unwrap().unwrap();
    assert!(print.width > print.height);
}

#[test]
fn merges_pdfs_and_makes_scans_searchable() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, scan) = render(one.path(), "First giraffe page\n");
    let (b, _) = render(two.path(), "Second walrus page\n");
    let merged = one.path().join("merged.pdf");
    let to = Conversion::MergePdf {
        name: "merged".into(),
    };
    convert(&[&b, &a, &scan], to, &merged).unwrap();
    let text = MacText.pdf_text(&merged, 1 << 20).unwrap();
    let (first, second) = (text.find("walrus").unwrap(), text.find("giraffe").unwrap());
    assert!(first < second, "the given order is kept: {text}");

    // A picture has no text until it was recognized.
    let plain = one.path().join("plain.pdf");
    let to = Conversion::MergePdf {
        name: "plain".into(),
    };
    convert(&[&scan], to, &plain).unwrap();
    assert_eq!(MacText.pdf_text(&plain, 1 << 20).unwrap().trim(), "");
    for (source, name) in [(&plain, "from pdf.pdf"), (&scan, "from picture.pdf")] {
        let out = one.path().join(name);
        convert(&[source], Conversion::SearchablePdf, &out).unwrap();
        let text = MacText.pdf_text(&out, 1 << 20).unwrap().to_lowercase();
        assert!(text.contains("giraffe"), "{name}: {text:?}");
        // The page still looks the same, and finding the text twice would mean it shows.
        let shown = one.path().join("shown.png");
        fs::write(&shown, image::thumbnail(&out, 1024).unwrap()).unwrap();
        let seen = MacText.image_text(&shown).unwrap().to_lowercase();
        assert_eq!(seen.matches("giraffe").count(), 1, "{seen}");
    }
}

fn apart(a: &photos::Print, b: &photos::Print) -> f32 {
    let sum: f32 = a
        .vector
        .iter()
        .zip(&b.vector)
        .map(|(x, y)| (x - y).powi(2))
        .sum();
    sum.sqrt()
}

#[test]
fn similar_pictures_are_close() {
    let dir = tempfile::tempdir().unwrap();
    let icon = |app: &str, size| {
        let p = dir.path().join(format!("{app}{size}.png"));
        let app = PathBuf::from(format!("/System/Applications/{app}.app"));
        fs::write(&p, image::icon(&app, size).unwrap()).unwrap();
        photos::print(&p).unwrap().unwrap()
    };
    let (big, small, other) = (
        icon("Calculator", 512),
        icon("Calculator", 128),
        icon("Maps", 512),
    );
    println!(
        "same {}, other {}",
        apart(&big, &small),
        apart(&big, &other)
    );
    assert!(apart(&big, &small) < apart(&big, &other));
    fs::write(dir.path().join("a.txt"), "x").unwrap();
    assert!(photos::print(&dir.path().join("a.txt")).unwrap().is_none());
}

#[test]
fn local_files_are_not_in_icloud_and_wrong_servers_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.txt");
    fs::write(&f, "a").unwrap();
    assert_eq!(MacPlatform.cloud_state(&f).unwrap(), CloudState::Local);
    assert!(MacPlatform.evict(&f).is_err());
    assert!(f.exists());
    assert!(servers::connect("file:///etc").is_err());
    assert!(!workspace::terminals().is_empty());
}

#[test]
fn knows_which_folders_changed_since_a_moment() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for name in ["quiet", "busy/deep"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    fs::write(root.join("quiet/a"), "1").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let roots = [root.clone()];
    let then = MacHost.moment(&roots).unwrap();
    fs::write(root.join("busy/deep/b"), "1").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let changed: Vec<PathBuf> = MacHost
        .changed_since(&roots, &then)
        .unwrap()
        .into_iter()
        .map(|c| c.folder)
        .collect();
    assert!(changed.contains(&root.join("busy/deep")), "{changed:?}");
    assert!(!changed.contains(&root.join("quiet")), "{changed:?}");
    // Another history, links and unknown folders give no answer instead of a wrong one.
    let other = ferret_core::platform::Moment {
        history: "other".into(),
        ..then
    };
    assert!(MacHost.changed_since(&roots, &other).is_none());
    std::os::unix::fs::symlink(&root, root.join("link")).unwrap();
    assert!(MacHost.moment(&[root.join("link")]).is_none());
    assert!(MacHost.moment(&[]).is_none());
}

#[test]
fn splits_and_turns_pdfs() {
    let dir = tempfile::tempdir().unwrap();
    let mut pages = vec![];
    for word in ["giraffe", "walrus", "badger"] {
        let own = dir.path().join(word);
        fs::create_dir(&own).unwrap();
        pages.push(render(&own, &format!("The {word} page\n")).0);
    }
    let all = dir.path().join("all.pdf");
    let to = Conversion::MergePdf { name: "all".into() };
    convert(&pages.iter().collect::<Vec<_>>(), to, &all).unwrap();
    assert_eq!(MacPlatform.pdf_pages(&all).unwrap(), 3);
    assert!(MacPlatform.pdf_pages(&dir.path().join("none.pdf")).is_err());

    let part = dir.path().join("part.pdf");
    let two = Pages { from: 2, to: 3 };
    convert(&[&all], Conversion::PdfPages { pages: two }, &part).unwrap();
    assert_eq!(MacPlatform.pdf_pages(&part).unwrap(), 2);
    let text = MacText.pdf_text(&part, 1 << 20).unwrap();
    assert!(text.contains("walrus") && text.contains("badger") && !text.contains("giraffe"));

    let turned = dir.path().join("turned.pdf");
    let to = Conversion::RotatePdf {
        degrees: 90,
        pages: Some(Pages { from: 1, to: 1 }),
    };
    convert(&[&all], to, &turned).unwrap();
    // Pictures of the pages show which of them lie on their side.
    let wide = |pdf: &Path, n: u32| {
        let one = dir.path().join(format!("p{n}.pdf"));
        let pages = Pages { from: n, to: n };
        convert(&[&pdf.to_path_buf()], Conversion::PdfPages { pages }, &one).unwrap();
        let png = one.with_extension("png");
        fs::write(&png, image::thumbnail(&one, 300).unwrap()).unwrap();
        let side = |s| property(&png, s).parse::<u32>().unwrap();
        side("pixelWidth") > side("pixelHeight")
    };
    assert!(!wide(&all, 1) && wide(&turned, 1) && !wide(&turned, 2));
    assert_eq!(MacPlatform.pdf_pages(&turned).unwrap(), 3);
}

#[test]
fn aliases_follow_their_original() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (a, link) = (root.join("ä file.txt"), root.join("ä file.txt alias"));
    fs::write(&a, "a").unwrap();
    MacPlatform.make_alias(&a, &link).unwrap();
    let meta = fs::symlink_metadata(&link).unwrap();
    assert!(ferret_core::files::is_alias(&link, &meta));
    assert!(!ferret_core::files::is_alias(
        &a,
        &fs::metadata(&a).unwrap()
    ));
    assert_eq!(alias::resolve(&link), Leads::To(a.clone()));
    let moved = root.join("moved.txt");
    fs::rename(&a, &moved).unwrap();
    assert_eq!(alias::resolve(&link), Leads::To(moved.clone()));
    fs::remove_file(&moved).unwrap();
    assert_eq!(alias::resolve(&link), Leads::Nowhere);
    fs::write(&link, "junk").unwrap();
    assert_eq!(alias::resolve(&link), Leads::Unknown, "damaged is not gone");
}
