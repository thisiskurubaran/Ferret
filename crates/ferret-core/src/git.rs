//! Read-only facts about a Git project. Nothing a project contains may run a program.

use crate::error::IoContext;
use crate::task::Ctl;
use crate::{CoreError, Result};
use serde::Serialize;
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// Git from Homebrew or Apple's tools. `/usr/bin/git` is left out, because without the
/// tools macOS answers it with a request to install them.
const PROGRAMS: [&str; 4] = [
    "/opt/homebrew/bin/git",
    "/usr/local/bin/git",
    "/Library/Developer/CommandLineTools/usr/bin/git",
    "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
];

const TIME_LIMIT: Duration = Duration::from_secs(10);

/// How a file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GitChange {
    /// Edited.
    Modified,
    /// New and staged.
    Added,
    /// Gone.
    Deleted,
    /// Moved.
    Renamed,
    /// Not known to Git.
    Untracked,
    /// Needs a merge decision.
    Conflict,
}

/// A changed file.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GitFile {
    /// Path.
    pub path: PathBuf,
    /// Change.
    pub change: GitChange,
}

/// A Git project.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Project {
    /// Top folder.
    pub root: PathBuf,
    /// Branch, or a short commit when none is checked out.
    pub branch: String,
    /// Commits the server does not have.
    pub ahead: u32,
    /// Commits only the server has, as of the last fetch.
    pub behind: u32,
    /// Changed files; `None` when Git is not installed.
    pub changes: Option<Vec<GitFile>>,
}

/// Top folder and Git folder of the project that contains `path`.
fn find(path: &Path) -> Option<(PathBuf, PathBuf)> {
    path.ancestors().find_map(|dir| {
        let dot = dir.join(".git");
        let meta = std::fs::symlink_metadata(&dot).ok()?;
        if meta.is_dir() {
            return dot.join("HEAD").is_file().then(|| (dir.into(), dot));
        }
        // Worktrees and submodules have a small file that names the real folder.
        let text = (meta.is_file() && meta.len() < 4096)
            .then(|| std::fs::read_to_string(&dot).ok())
            .flatten()?;
        let git = dir.join(text.strip_prefix("gitdir:")?.trim());
        git.join("HEAD").is_file().then(|| (dir.into(), git))
    })
}

fn branch(git: &Path) -> Result<String> {
    let head = git.join("HEAD");
    let text = std::fs::read_to_string(&head).at(&head)?;
    let text = text.trim();
    Ok(text
        .strip_prefix("ref: refs/heads/")
        .map_or_else(|| text.chars().take(8).collect(), str::to_owned))
}

fn run(program: &Path, root: &Path, args: &[String], ctl: &Ctl) -> Result<Vec<u8>> {
    let mut child = Command::new(program)
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .at(program)?;
    let mut pipe = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(p) = &mut pipe {
            let _ = p.read_to_end(&mut out);
        }
        out
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().at(program)? {
            break s;
        }
        if ctl.is_cancelled() || start.elapsed() > TIME_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            ctl.check()?;
            return Err(CoreError::Invalid("Git took too long to answer.".into()));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let out = reader.join().unwrap_or_default();
    // `git config` answers 1 when nothing matches.
    if status.success() || (status.code() == Some(1) && args.iter().any(|a| a == "config")) {
        Ok(out)
    } else {
        Err(CoreError::Invalid(
            "Git could not read this project.".into(),
        ))
    }
}

/// Options that keep a project's own settings from starting programs: file monitors,
/// hooks, and the filters `git status` runs to compare contents.
fn safe_options(program: &Path, root: &Path, ctl: &Ctl) -> Result<Vec<String>> {
    let mut off = vec![
        "core.fsmonitor=false".to_owned(),
        "core.hooksPath=/dev/null".to_owned(),
    ];
    for scope in ["--local", "--worktree"] {
        let ask = [
            "config",
            scope,
            "--includes",
            "--name-only",
            "-z",
            "--get-regexp",
            r"^filter\.",
        ];
        // Without worktree settings the second question repeats the first or fails.
        let Ok(names) = run(program, root, &ask.map(String::from), ctl) else {
            ctl.check()?;
            if scope == "--local" {
                return Err(CoreError::Invalid(
                    "Git could not read this project.".into(),
                ));
            }
            continue;
        };
        for key in String::from_utf8_lossy(&names).split('\0') {
            if let Some((name, _)) = key.rsplit_once('.').filter(|(n, _)| n.len() > 7) {
                off.push(format!("{name}.clean="));
                off.push(format!("{name}.smudge="));
                off.push(format!("{name}.process="));
                off.push(format!("{name}.required=false"));
            }
        }
    }
    off.dedup();
    Ok(off.into_iter().flat_map(|o| ["-c".into(), o]).collect())
}

fn parse(out: &[u8], root: &Path, p: &mut Project) -> Vec<GitFile> {
    let mut files = vec![];
    let mut parts = out.split(|b| *b == 0);
    while let Some(line) = parts.next() {
        let text = String::from_utf8_lossy(line);
        if let Some(ab) = text.strip_prefix("# branch.ab ") {
            let mut n = ab.split(' ').map(|s| s[1..].parse().unwrap_or(0));
            p.ahead = n.next().unwrap_or(0);
            p.behind = n.next().unwrap_or(0);
            continue;
        }
        // Number of fields before the path in porcelain version 2.
        let (fields, change) = match line.first() {
            Some(b'1') => (8, None),
            Some(b'2') => {
                parts.next(); // the old name
                (9, Some(GitChange::Renamed))
            }
            Some(b'u') => (10, Some(GitChange::Conflict)),
            Some(b'?') => (1, Some(GitChange::Untracked)),
            _ => continue,
        };
        let Some(path) = line.splitn(fields + 1, |b| *b == b' ').nth(fields) else {
            continue;
        };
        let state = text.get(2..4).unwrap_or("");
        files.push(GitFile {
            path: root.join(OsString::from_vec(path.to_vec())),
            change: change.unwrap_or(if state.contains('D') {
                GitChange::Deleted
            } else if state.starts_with('A') {
                GitChange::Added
            } else {
                GitChange::Modified
            }),
        });
    }
    files
}

/// The project that contains `folder`, if there is one.
pub fn project(folder: &Path, ctl: &Ctl) -> Result<Option<Project>> {
    let program = PROGRAMS.iter().map(Path::new).find(|p| p.is_file());
    project_with(program, folder, ctl)
}

fn project_with(program: Option<&Path>, folder: &Path, ctl: &Ctl) -> Result<Option<Project>> {
    let Some((root, git)) = find(folder) else {
        return Ok(None);
    };
    let mut p = Project {
        branch: branch(&git)?,
        root,
        ahead: 0,
        behind: 0,
        changes: None,
    };
    if let Some(program) = program {
        let mut args = safe_options(program, &p.root, ctl)?;
        args.extend(
            [
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=normal",
                "--ignore-submodules=all",
            ]
            .map(String::from),
        );
        let out = run(program, &p.root, &args, ctl)?;
        let root = p.root.clone();
        p.changes = Some(parse(&out, &root, &mut p));
    }
    Ok(Some(p))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn git() -> Option<&'static Path> {
        PROGRAMS.iter().map(Path::new).find(|p| p.is_file())
    }

    fn sh(dir: &Path, args: &[&str]) {
        let ok = Command::new(git().unwrap())
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(ok.status.success(), "{args:?}: {ok:?}");
    }

    #[test]
    fn lists_branch_and_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        assert!(project(&root, &Ctl::default()).unwrap().is_none());
        sh(&root, &["init"]);
        for f in ["edit me.txt", "gone.txt", "old.txt"] {
            std::fs::write(root.join(f), format!("{f}\nsome lines\nthat stay\n")).unwrap();
        }
        sh(&root, &["add", "."]);
        sh(&root, &["commit", "-m", "x"]);
        std::fs::write(root.join("edit me.txt"), "changed").unwrap();
        std::fs::remove_file(root.join("gone.txt")).unwrap();
        sh(&root, &["mv", "old.txt", "new.txt"]);
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/ünew.txt"), "n").unwrap();
        let p = project(&root.join("sub"), &Ctl::default())
            .unwrap()
            .unwrap();
        assert_eq!(
            (p.root.as_path(), p.branch.as_str()),
            (root.as_path(), "main")
        );
        let mut found: Vec<_> = p
            .changes
            .unwrap()
            .into_iter()
            .map(|f| (f.path.strip_prefix(&root).unwrap().to_owned(), f.change))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            found,
            [
                ("edit me.txt".into(), GitChange::Modified),
                ("gone.txt".into(), GitChange::Deleted),
                ("new.txt".into(), GitChange::Renamed),
                ("sub/".into(), GitChange::Untracked),
            ]
        );
    }

    #[test]
    fn a_project_cannot_start_programs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let proof = root.join("proof");
        let run = format!("touch '{}'; cat", proof.display());
        sh(&root, &["init"]);
        std::fs::write(root.join("a.txt"), "one").unwrap();
        sh(&root, &["add", "."]);
        sh(&root, &["commit", "-m", "x"]);
        std::fs::write(root.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
        for key in ["filter.evil.clean", "filter.evil.process", "core.fsmonitor"] {
            sh(&root, &["config", key, &run]);
        }
        std::fs::write(root.join("a.txt"), "two").unwrap();
        let p = project(&root, &Ctl::default()).unwrap().unwrap();
        assert!(p.changes.unwrap().iter().any(|c| c.path.ends_with("a.txt")));
        assert!(!proof.exists(), "a filter or monitor from the project ran");
    }

    #[test]
    fn shows_the_branch_without_git() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        let p = project_with(None, dir.path(), &Ctl::default())
            .unwrap()
            .unwrap();
        assert_eq!(p.branch, "feature/x");
        assert!(p.changes.is_none());
    }
}
