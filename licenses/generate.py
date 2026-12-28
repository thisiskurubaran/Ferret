#!/usr/bin/env python3
"""Collects the license texts of everything that is shipped with the app and the website.

`just licenses` writes both files. With --check it only reports whether they are up to date.
It reads the downloaded crates and packages, so run `just setup` first.
"""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TEXTS = ROOT / "licenses/texts"
APP = ROOT / "licenses/THIRD_PARTY_LICENSES.txt"
SITE = ROOT / "site/public/licenses.txt"
NAME = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense)", re.I)
CODE = {".rs", ".js", ".ts", ".py", ".go", ".c", ".h", ".html", ".toml", ".json", ".pl"}
SKIP = {"node_modules", "tests", "test", "testdata", "examples", "benches", "fuzz", "target", ".git"}

# Packages that come without a license file. The texts are from their repositories.
BY_REPOSITORY = {
    "github.com/madsmtm/objc2": "objc2.txt",
    "github.com/aleph-alpha/ts-rs": "ts-rs.txt",
    "github.com/dropbox/rust-alloc-no-stdlib": "alloc-stdlib.txt",
}
# Standard texts, for packages whose repository names one of these licenses.
STANDARD = [("Apache-2.0", "Apache-2.0.txt"), ("MPL-2.0", "MPL-2.0.txt")]


def read(path):
    text = path.read_text("utf-8", "replace").replace("\r\n", "\n").replace("\f", "\n")
    return "\n".join(line.rstrip() for line in text.split("\n")).strip("\n")


def files(folder):
    """License files of a package, also those of code it brings along."""
    found = []
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder)
        if SKIP & set(inside.parts[:-1]) or path.suffix.lower() in CODE:
            continue
        if NAME.match(path.name) and path.is_file():
            found.append(path)
        elif len(inside.parts) > 1 and NAME.match(inside.parts[-2]) and path.is_file():
            found.append(path)
    # Where both are there, COPYING is the choice that is not used, such as the GPL-2.0 of zstd.
    chosen = {p.parent for p in found if p.name.lower().startswith("licen")}
    return [read(p) for p in found if not (p.name.upper() == "COPYING" and p.parent in chosen)]


def repository(url):
    match = re.search(r"([\w.-]+\.\w+/[^/]+/[^/#?]+)", url or "")
    return match[1].lower().removesuffix(".git") if match else None


def crates():
    """Crates that end up in the app, without those only used for building or testing."""
    run = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "aarch64-apple-darwin"],
        cwd=ROOT, check=True, stdout=subprocess.PIPE,
    )
    data = json.loads(run.stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["manifest_path"] == str(ROOT / "src-tauri/Cargo.toml")]
    if not todo:
        sys.exit("src-tauri is not in the cargo metadata")
    seen = set()
    while todo:
        at = todo.pop()
        if at in seen:
            continue
        seen.add(at)
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    out = []
    for p in (packages[i] for i in seen):
        if p["source"]:
            folder = pathlib.Path(p["manifest_path"]).parent
            link = p["repository"] or f"https://crates.io/crates/{p['name']}"
            out.append([p["name"], p["version"], p["license"] or "see below", link, files(folder)])
    return out


def packages(project):
    """Packages a web project ships, with the packages these need."""
    start = ROOT / project
    todo = [(start / "node_modules", n) for n in json.loads((start / "package.json").read_text())["dependencies"]]
    seen, out = set(), []
    while todo:
        modules, name = todo.pop()
        folder = (modules / name).resolve()
        if folder in seen:
            continue
        seen.add(folder)
        p = json.loads((folder / "package.json").read_text())
        link = p.get("repository") or p.get("homepage") or ""
        link = link["url"] if isinstance(link, dict) else link
        link = re.sub(r"^(git\+|git://|github:)", lambda m: {"git+": "", "git://": "https://", "github:": "https://github.com/"}[m[0]], link)
        out.append([p["name"], p["version"], str(p.get("license")), link, files(folder)])
        near = folder.parents[len(pathlib.PurePosixPath(name).parts) - 1]
        todo += [(near, n) for n in p.get("dependencies", {})]
    return out


def fill(items):
    """Finds a text for packages that come without one. Stops if there is none."""
    shared = {}
    for name, _, _, link, texts in sorted(items, key=lambda i: (i[0], i[1])):
        if texts:
            shared.setdefault(repository(link), texts)
    for item in items:
        name, version, license, link, texts = item
        if texts:
            continue
        home = repository(link)
        standard = next((f for key, f in STANDARD if key in license), None)
        if home in BY_REPOSITORY:
            item[4] = [read(TEXTS / BY_REPOSITORY[home])]
        elif home in shared:
            item[4] = shared[home]
        elif name == "gsap":
            item[4] = ["Copyright 2008-2026, GreenSock. All rights reserved.\nSubject to the terms at https://gsap.com/standard-license"]
        elif standard:
            item[4] = [read(TEXTS / standard)]
        else:
            sys.exit(f"{name} {version} ({license}) has no license text. Add one to licenses/texts.")
    return items


def page(intro, items):
    """Same texts are printed once, below the names of all packages that use them."""
    groups = {}
    for name, version, license, link, texts in sorted(items, key=lambda i: (i[0].lower(), i[1])):
        for text in dict.fromkeys(texts):
            groups.setdefault(text, []).append(f"{name} {version}  ({license})  {link}".rstrip())
    line = "=" * 80
    parts = [intro.strip()]
    parts += [line + "\n" + "\n".join(names) + "\n" + "-" * 80 + "\n\n" + text for text, names in groups.items()]
    return "\n\n".join(parts) + "\n"


def fonts(folder):
    return [[name, "", "OFL-1.1", link, [read(ROOT / folder / f)]] for name, link, f in (
        ("Inter", "https://github.com/rsms/inter", "OFL-Inter.txt"),
        ("Instrument Sans", "https://github.com/Instrument/instrument-sans", "OFL-InstrumentSans.txt"),
    )]


rust = [["Rust standard library", "", "MIT OR Apache-2.0", "https://github.com/rust-lang/rust", [read(TEXTS / "rust.txt")]]]
app = page(
    "Licenses of the software and fonts in Ferret\n\n"
    "Ferret itself is under GPL-3.0-only. Its source code is at https://github.com/thisiskurubaran/Ferret\n"
    "It contains the work of others listed here. The source code of each package is at the link beside its\n"
    "name. Packages under MPL-2.0 are used unchanged. This file is made by licenses/generate.py.",
    fill(crates() + packages("ui")) + rust + fonts("ui/src/fonts"),
)
site = page(
    "Licenses of the software and fonts in the Ferret website\n\n"
    "The website itself is under GPL-3.0-only with an additional permission for GSAP. Its source code is at\n"
    "https://github.com/thisiskurubaran/Ferret/tree/main/site\n"
    "This file is made by licenses/generate.py.",
    fill(packages("site")) + fonts("site/public/fonts"),
)

old = False
for path, text in ((APP, app), (SITE, site)):
    if "--check" not in sys.argv:
        path.write_text(text, "utf-8")
        print(f"{path.relative_to(ROOT)}: {len(text) // 1000} KB")
    elif not path.exists() or path.read_text("utf-8") != text:
        old = True
        print(f"{path.relative_to(ROOT)} is out of date. Run: just licenses")
sys.exit(old)
