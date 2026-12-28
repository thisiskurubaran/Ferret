//! Every cleanup rule is tested here, in a temporary home folder.
#![allow(missing_docs, clippy::unwrap_used)]

use ferret_clean::rules::{self, Rule};
use ferret_clean::scanners::{Candidate, duplicates, junk, large_and_old};
use ferret_clean::uninstaller::{installed_apps, leftovers};
use ferret_clean::{login_items, malware};
use ferret_core::task::Ctl;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn path(&self) -> PathBuf {
        self.0.path().canonicalize().unwrap()
    }
    /// Creates a file that was last changed `days` ago.
    fn file(&self, rel: &str, days: u64) -> PathBuf {
        let p = self.path().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "data").unwrap();
        let t = SystemTime::now() - Duration::from_secs(days * 86400 + 60);
        let times = fs::FileTimes::new().set_modified(t).set_accessed(t);
        for item in p.ancestors().take_while(|a| *a != self.path()) {
            fs::File::open(item).unwrap().set_times(times).unwrap();
        }
        p
    }
    fn scan(&self, rules: &[Rule]) -> Vec<Candidate> {
        self.scan_with(rules, &[])
    }
    fn scan_with(&self, rules: &[Rule], running: &[&str]) -> Vec<Candidate> {
        junk(
            rules,
            &self.path(),
            &[self.path().join("code")],
            &running.iter().map(|r| (*r).to_string()).collect(),
            &Ctl::default(),
        )
        .unwrap()
    }
}

struct Case {
    id: &'static str,
    /// `(file, age in days)` to create.
    files: &'static [(&'static str, u64)],
    /// Exactly what must be offered.
    offered: &'static [&'static str],
    /// Suggested although some files are new.
    suggested_now: bool,
}

const CASES: &[Case] = &[
    Case {
        id: "user-caches",
        files: &[
            ("Library/Caches/com.acme/x", 0),
            ("Library/Caches/com.apple.Safari/x", 0),
            ("Library/Caches/Homebrew/downloads/x", 0),
        ],
        offered: &["Library/Caches/com.acme"],
        suggested_now: false,
    },
    Case {
        id: "homebrew-cache",
        files: &[
            ("Library/Caches/Homebrew/downloads/x", 0),
            ("Library/Caches/Homebrew/other", 0),
        ],
        offered: &["Library/Caches/Homebrew/downloads"],
        suggested_now: true,
    },
    Case {
        id: "package-caches",
        files: &[
            ("Library/Caches/pip/x", 0),
            ("Library/Caches/com.acme/x", 0),
        ],
        offered: &["Library/Caches/pip"],
        suggested_now: false,
    },
    Case {
        id: "npm-cache",
        files: &[(".npm/_cacache/x", 0), (".npm/keep", 0)],
        offered: &[".npm/_cacache"],
        suggested_now: false,
    },
    Case {
        id: "cargo-cache",
        files: &[
            (".cargo/registry/cache/x", 0),
            (".cargo/registry/index/x", 0),
            (".cargo/credentials.toml", 0),
        ],
        offered: &[".cargo/registry/cache"],
        suggested_now: false,
    },
    Case {
        id: "user-logs",
        files: &[
            ("Library/Logs/old.log", 8),
            ("Library/Logs/new.log", 1),
            ("Library/Logs/DiagnosticReports/a.ips", 90),
        ],
        offered: &["Library/Logs/old.log"],
        suggested_now: true,
    },
    Case {
        id: "crash-reports",
        files: &[
            ("Library/Logs/DiagnosticReports/a.ips", 31),
            ("Library/Logs/DiagnosticReports/b.ips", 5),
            ("Library/Logs/DiagnosticReports/notes.txt", 90),
        ],
        offered: &["Library/Logs/DiagnosticReports/a.ips"],
        suggested_now: true,
    },
    Case {
        id: "xcode-derived-data",
        files: &[
            ("Library/Developer/Xcode/DerivedData/App-x/a.o", 0),
            ("Library/Developer/Xcode/UserData/keep", 0),
        ],
        offered: &["Library/Developer/Xcode/DerivedData/App-x"],
        suggested_now: false,
    },
    Case {
        id: "xcode-device-support",
        files: &[("Library/Developer/Xcode/iOS DeviceSupport/18.0/x", 0)],
        offered: &["Library/Developer/Xcode/iOS DeviceSupport/18.0"],
        suggested_now: false,
    },
    Case {
        id: "xcode-archives",
        files: &[
            ("Library/Developer/Xcode/Archives/2020-01-01/x", 200),
            ("Library/Developer/Xcode/Archives/2026-01-01/x", 3),
        ],
        offered: &["Library/Developer/Xcode/Archives/2020-01-01"],
        suggested_now: false,
    },
    Case {
        id: "simulator-caches",
        files: &[
            ("Library/Developer/CoreSimulator/Caches/dyld/x", 0),
            ("Library/Developer/CoreSimulator/Devices/x", 0),
        ],
        offered: &["Library/Developer/CoreSimulator/Caches/dyld"],
        suggested_now: false,
    },
    Case {
        id: "node-modules",
        files: &[
            ("code/web/package.json", 0),
            ("code/web/node_modules/a/node_modules/b/x", 0),
            ("code/web/node_modules/a/package.json", 0),
            ("code/photos/node_modules/x", 0),
        ],
        offered: &["code/web/node_modules"],
        suggested_now: false,
    },
    Case {
        id: "cargo-target",
        files: &[
            ("code/app/Cargo.toml", 0),
            ("code/app/target/CACHEDIR.TAG", 0),
            ("code/app/target/debug/x", 0),
            ("code/other/Cargo.toml", 0),
            ("code/other/target/my-targets.txt", 0),
            ("code/plans/target/x", 0),
        ],
        offered: &["code/app/target"],
        suggested_now: false,
    },
];

#[test]
fn every_rule_offers_exactly_what_it_should() {
    let all = rules::builtin().unwrap();
    let ids: HashSet<_> = all.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), all.len(), "ids are unique");
    assert_eq!(
        ids,
        CASES.iter().map(|c| c.id).collect(),
        "every rule has a test"
    );
    for case in CASES {
        let home = Home::new();
        for (f, days) in case.files {
            home.file(f, *days);
        }
        let rule: Vec<Rule> = all.iter().filter(|r| r.id == case.id).cloned().collect();
        let found = home.scan(&rule);
        let paths: Vec<_> = found
            .iter()
            .map(|c| c.path.strip_prefix(home.path()).unwrap().to_str().unwrap())
            .collect();
        assert_eq!(paths, case.offered, "{}", case.id);
        assert_eq!(
            found[0].suggestion.suggested, case.suggested_now,
            "{}",
            case.id
        );
        assert!(!found[0].suggestion.note.is_empty());
        assert!(found[0].bytes > 0 && !found[0].reason.is_empty());
    }
}

#[test]
fn links_never_lead_out_of_a_rule() {
    let all = rules::builtin().unwrap();
    let home = Home::new();
    let outside = home.file("Documents/thesis/chapter.bin", 400);
    let outside = outside.parent().unwrap();
    fs::create_dir_all(home.path().join("Library/Caches")).unwrap();
    symlink(outside, home.path().join("Library/Caches/sneaky")).unwrap();
    symlink(outside, home.path().join("Library/Logs")).unwrap();
    home.file("code/web/package.json", 0);
    symlink(outside, home.path().join("code/web/node_modules")).unwrap();
    assert!(home.scan(&all).is_empty(), "{:?}", home.scan(&all));
}

#[test]
fn documents_are_never_preselected() {
    let all = rules::builtin().unwrap();
    let home = Home::new();
    home.file("Library/Caches/com.acme/drafts/letter.docx", 400);
    let c = &home.scan(&all)[0];
    assert!(c.has_documents && !c.suggestion.suggested);
}

#[test]
fn suggests_only_what_is_no_longer_used() {
    let all = rules::builtin().unwrap();
    let home = Home::new();
    home.file("Library/Caches/com.acme/x", 40);
    home.file("Library/Caches/com.fresh/x", 3);
    home.file("Library/Caches/com.open/x", 40);
    home.file("Library/Developer/Xcode/DerivedData/App-x/a.o", 40);
    home.file("Library/Developer/Xcode/Archives/2020-01-01/x", 900);
    for (project, age, lock) in [
        ("old", 90, true),
        ("active", 1, true),
        ("unlocked", 90, false),
    ] {
        home.file(&format!("code/{project}/node_modules/a/README.md"), 200);
        home.file(&format!("code/{project}/package.json"), 200);
        if lock {
            home.file(&format!("code/{project}/yarn.lock"), 200);
        }
        home.file(&format!("code/{project}/src/index.js"), age);
        // The packages themselves are old in every project.
        home.file(&format!("code/{project}/node_modules/a/index.js"), 200);
    }
    let found = home.scan_with(&all, &["com.open", "com.apple.dt.xcode"]);
    let check = |rel: &str, suggested: bool, note: &str| {
        let c = found
            .iter()
            .find(|c| c.path == home.path().join(rel))
            .unwrap_or_else(|| panic!("{rel} not found"));
        assert_eq!(
            c.suggestion.suggested, suggested,
            "{rel}: {}",
            c.suggestion.note
        );
        assert!(
            c.suggestion.note.contains(note),
            "{rel}: {}",
            c.suggestion.note
        );
    };
    check("Library/Caches/com.acme", true, "Not used for 40 days");
    check("Library/Caches/com.fresh", false, "Used 3 days ago");
    check("Library/Caches/com.open", false, "Its app is open");
    check(
        "Library/Developer/Xcode/DerivedData/App-x",
        false,
        "Its app is open",
    );
    check(
        "Library/Developer/Xcode/Archives/2020-01-01",
        false,
        "Only you know",
    );
    check("code/old/node_modules", true, "Not used for 3 months");
    check("code/active/node_modules", false, "Used yesterday");
    check("code/unlocked/node_modules", false, "No lock file");
}

#[test]
fn suggests_named_copies_and_old_installers() {
    let home = Home::new();
    for name in [
        "a.jpg",
        "a copy.jpg",
        "b.pdf",
        "b (1).pdf",
        "c copy.png",
        "c (1).png",
    ] {
        let p = home.file(&format!("d/{name}"), 0);
        fs::write(p, name.as_bytes()[..1].repeat(50)).unwrap();
    }
    let groups = duplicates(&[home.path().join("d")], 1, &Ctl::default()).unwrap();
    let picked: Vec<_> = groups
        .iter()
        .flat_map(|g| &g.files)
        .filter(|f| f.suggestion.suggested)
        .map(|f| f.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(groups.len(), 3);
    assert_eq!(
        picked,
        ["a copy.jpg"],
        "no documents, and one file always stays"
    );

    let from_web = |rel: &str, days| {
        let p = home.file(rel, days);
        xattr::set(&p, "com.apple.metadata:kMDItemWhereFroms", b"x").unwrap();
    };
    from_web("e/old.dmg", 45);
    from_web("e/new.dmg", 5);
    from_web("e/film.mov", 400);
    home.file("e/own-backup.dmg", 400);
    let found = large_and_old(&[home.path().join("e")], 1, 0, 10, &Ctl::default()).unwrap();
    let picked: Vec<_> = found
        .iter()
        .filter(|f| f.suggestion.suggested)
        .map(|f| f.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!((found.len(), picked), (4, vec!["old.dmg"]));
}

#[test]
fn unsafe_rules_are_rejected() {
    let base = "id='x'\nname='x'\ncategory='logs'\nreason='A reason that is long enough.'\n";
    for bad in [
        "path='/etc'\ninclude=['*']",
        "path='~/Documents'\ninclude=['*']",
        "path='~/Library/../Documents'\ninclude=['*']",
        "path='~/Library/Caches'",
        "find='*'\nbeside=['x']",
        "find='build'\nbeside=['x']\nsuggest_after_days=1",
        "",
    ] {
        assert!(
            rules::parse("t", &format!("[[rule]]\n{base}{bad}")).is_err(),
            "{bad}"
        );
    }
    let no_reason = base.replace("A reason that is long enough.", "ok");
    assert!(
        rules::parse(
            "t",
            &format!("[[rule]]\n{no_reason}path='~/Library/Logs'\ninclude=['*']")
        )
        .is_err()
    );
}

#[test]
fn finds_large_old_and_duplicate_files() {
    let home = Home::new();
    let write = |rel: &str, body: &[u8]| {
        let p = home.file(rel, 0);
        fs::write(&p, body).unwrap();
        p
    };
    let a = write("d/a.bin", &[7; 200_000]);
    let b = write("d/sub/b.bin", &[7; 200_000]);
    let mut other = vec![7; 200_000];
    other[199_999] = 8;
    write("d/c.bin", &other);
    write("d/Lib.photoslibrary/d.bin", &[7; 200_000]);
    fs::hard_link(&a, home.path().join("d/hard.bin")).unwrap();
    symlink(&a, home.path().join("d/link.bin")).unwrap();
    let roots = [home.path().join("d")];
    let groups = duplicates(&roots, 1, &Ctl::default()).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].files.len(), 2, "{groups:?}");
    assert!(groups[0].files.iter().any(|f| f.path == b));
    assert_eq!(
        large_and_old(&roots, 100_000, 0, 10, &Ctl::default())
            .unwrap()
            .len(),
        4
    );
    let old = home.file("d/old.bin", 400);
    let found = large_and_old(&roots, 1, 365, 10, &Ctl::default()).unwrap();
    assert_eq!(found.iter().map(|f| &f.path).collect::<Vec<_>>(), [&old]);
    let ctl = Ctl::default();
    ctl.cancel();
    assert!(duplicates(&roots, 1, &ctl).is_err());
}

fn app(home: &Home, name: &str, id: &str) {
    let p = home
        .path()
        .join(format!("Applications/{name}.app/Contents/Info.plist"));
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let mut d = plist::Dictionary::new();
    d.insert("CFBundleIdentifier".into(), id.into());
    plist::Value::Dictionary(d).to_file_xml(p).unwrap();
}

#[test]
fn uninstaller_matches_only_the_apps_own_files() {
    let home = Home::new();
    app(&home, "Acme", "com.acme.app");
    app(&home, "Acme Pro", "com.acme.app.pro");
    app(&home, "Clock", "com.apple.clock");
    for f in [
        "Library/Preferences/com.acme.app.plist",
        "Library/Caches/com.acme.app/x",
        "Library/Group Containers/ABCDE12345.com.acme.app/x",
        "Library/Application Support/Acme/x",
        // Not this app's:
        "Library/Preferences/com.acme.app.pro.plist",
        "Library/Preferences/com.acme.apple.plist",
        "Library/Application Support/Acme Pro/x",
        "Documents/Acme/x",
    ] {
        home.file(f, 0);
    }
    let apps = installed_apps(&[home.path().join("Applications")]);
    assert_eq!(apps.len(), 3);
    let acme = apps.iter().find(|a| a.name == "Acme").unwrap();
    let found = leftovers(acme, &apps, &home.path(), &Ctl::default()).unwrap();
    let certain: Vec<_> = found.iter().filter(|l| l.certain).collect();
    assert_eq!((found.len(), certain.len()), (4, 3), "{found:#?}");
    assert!(
        found
            .iter()
            .any(|l| !l.certain && l.path.ends_with("Application Support/Acme"))
    );
    let clock = apps.iter().find(|a| a.name == "Clock").unwrap();
    assert!(leftovers(clock, &apps, &home.path(), &Ctl::default()).is_err());
}

#[test]
fn login_items_are_read_from_their_files() {
    let home = Home::new();
    let p = home.path().join("Library/LaunchAgents/com.acme.plist");
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, "<plist version=\"1.0\"><dict><key>Label</key><string>com.acme</string><key>ProgramArguments</key><array><string>/no/such/tool</string></array><key>RunAtLoad</key><true/></dict></plist>").unwrap();
    let items = login_items::list(&home.path(), Path::new("/nonexistent"));
    assert_eq!(items.len(), 1);
    assert!(items[0].at_load && items[0].missing_program && !items[0].system_wide);
}

fn fake_clamscan(home: &Home, script: &str) -> PathBuf {
    let p = home.file("clamscan", 0);
    fs::write(&p, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// Uses a stand-in program that prints what ClamAV prints.
#[test]
fn reads_clamav_output_and_stops_it() {
    let home = Home::new();
    let clam = fake_clamscan(
        &home,
        "echo '/a/b: c.txt: OK'; echo '/a/evil: Eicar-Test FOUND'; echo '/a/x: Access denied. ERROR'; exit 1",
    );
    let r = malware::scan(&clam, &[home.path()], &Ctl::default()).unwrap();
    assert_eq!((r.threats.len(), r.scanned, r.warnings.len()), (1, 2, 1));
    assert_eq!(r.threats[0].signature, "Eicar-Test");
    assert!(r.limits.contains("does not prove"));
    let clam = fake_clamscan(
        &home,
        "echo 'No supported database files found' >&2; exit 2",
    );
    let e = malware::scan(&clam, &[home.path()], &Ctl::default())
        .unwrap_err()
        .to_string();
    assert!(e.contains("freshclam"), "{e}");
    let clam = fake_clamscan(&home, "exec sleep 30");
    let ctl = Ctl::default();
    ctl.cancel();
    let start = std::time::Instant::now();
    assert!(malware::scan(&clam, &[home.path()], &ctl).is_err());
    assert!(start.elapsed() < Duration::from_secs(5));
}
