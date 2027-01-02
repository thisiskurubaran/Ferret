<p align="center">
  <img src="design/icon.svg" width="112" alt="Ferret logo">
</p>

<h1 align="center">Ferret</h1>

<p align="center">
  An open source launcher, file manager and cleanup tool for macOS.<br>
  It can take over the daily work of Finder and Spotlight, and your files stay on your Mac.
</p>

<p align="center">
  <a href="https://github.com/thisiskurubaran/Ferret/releases/latest">Download</a> ·
  <a href="docs/STATUS.md">What is tested</a> ·
  <a href="docs/DEVELOPMENT.md">Development guide</a> ·
  <a href="docs/PLUGINS.md">Plugin API</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

Ferret is written in Rust, with a React and TypeScript interface on Tauri 2. It was created by Kurubaran Anandhan.

The current version is 0.2.0, and the [changelog](CHANGELOG.md) lists what is new. Most features are covered by tests, but some still need a check by hand. [STATUS.md](docs/STATUS.md) lists which is which.

## What it does

| Area | Features |
|---|---|
| Launcher | Finds apps, files, settings and commands. Has a calculator, and puts what you use often and recently first. |
| File manager | List, grid and column views, tabs, two panes, tags, Quick Look, bulk rename, sharing, permissions, checksums, ZIP files with a password, PDF tools and Put Back from the Trash. File changes can be undone. |
| Search | Names, and text inside documents, PDF files, code and pictures. Filters such as `kind:pdf`, `size:>10mb`, `modified:<7d` and `tag:work`. |
| Organizing | Rules that sort files into folders, saved searches, and trails of files you used around the same time. |
| Productivity | Clipboard history (off until you turn it on), snippets, a file shelf and window snapping. |
| Cleanup | Junk, large and old files, duplicates, similar photos, broken links, a disk map that shows what grew, and an app uninstaller. |
| Monitor | Processor, memory, disk and battery. |
| Plugins | WebAssembly plugins with no access to your Mac until you approve it. |
| Local AI | Search in your own words, tag suggestions and answers with sources, through Ollama. Optional. |

Apple's Desktop and its Open and Save windows stay as they are. macOS does not let another app replace them.

## Install

You need a Mac with Apple silicon and macOS 14 or later. Intel Macs have not been tested.

1. Download the `.dmg` file from the [latest release](https://github.com/thisiskurubaran/Ferret/releases/latest).
2. Open it and drag Ferret to Applications.
3. Open Ferret. macOS says that it came from the internet and asks whether you want to open it. Choose Open. Apple has checked and notarized the release.
4. Follow the setup page. It asks for Full Disk Access and helps you give ⌘Space to Ferret.

The release page has a SHA-256 checksum. To compare it with your download:

```bash
shasum -a 256 ~/Downloads/Ferret_0.2.0_aarch64.dmg
```

You can also build Ferret from source. macOS does not treat your own build as notarized.

### Permissions

| Permission | Why Ferret asks |
|---|---|
| Full Disk Access | To list, search and manage files in folders that macOS protects |
| Accessibility | To paste from the launcher and to move windows. Ferret asks only when you use one of these. |
| Notifications | For messages about automatic rules and the weekly look for junk |

### Optional programs

Ferret works without these. Install them only if you want the feature.

| Program | Adds |
|---|---|
| [Ollama](https://ollama.com/download/mac) | The local AI features. Ferret suggests a model that fits your memory and asks before it downloads one. |
| [ClamAV](https://docs.clamav.net/manual/Installing.html) | The malware scan. Its protection is limited, and it does not replace the security built into macOS. |

## Build from source

You need:

- Xcode Command Line Tools (`xcode-select --install`). The full Xcode is needed only for the Apple Shortcuts actions.
- [Rust](https://rustup.rs) 1.99 or later
- [Node.js](https://nodejs.org) 26 and [pnpm](https://pnpm.io/installation) 12, the versions CI uses
- [just](https://just.systems), which runs the project commands

```bash
git clone https://github.com/thisiskurubaran/Ferret.git
cd Ferret
cargo install just
just setup
just dev
```

The first build compiles several hundred crates, so it takes a while. Later builds are much faster.

| Command | What it does |
|---|---|
| `just setup` | Installs the Rust parts, the interface packages and the Tauri command line tool |
| `just dev` | Runs the app with live reload |
| `just test` | Runs the Rust and interface tests, and writes the TypeScript types |
| `just lint` | Checks formatting, Clippy, TypeScript and ESLint |
| `just bench` | Measures name search on 500,000 files. The limit is 50 ms. |
| `just plugin` | Builds the example plugin |
| `just build` | Makes `Ferret.app` and the disk image in `target/release/bundle` |

Quit the installed Ferret before you run `just dev`. Only one copy can run at a time. The [development guide](docs/DEVELOPMENT.md) explains how to keep test data apart from your own.

## How it is built

```mermaid
flowchart LR
  UI[React interface] <-->|typed commands| App[src-tauri]
  App --> Core[ferret-core<br>index, search, file changes]
  App --> Clean[ferret-clean<br>cleanup scanners]
  App --> AI[ferret-ai<br>Ollama]
  App --> Plugins[ferret-plugins<br>WASM sandbox]
  App --> Mac[ferret-macos<br>Apple APIs]
```

| Folder | Contents |
|---|---|
| `crates/ferret-core` | Index, search, file operations and the undo journal. It does not depend on Tauri. |
| `crates/ferret-clean` | Junk rules, disk map, duplicates, uninstaller and monitor |
| `crates/ferret-ai` | Model choice, embeddings and questions through Ollama |
| `crates/ferret-plugins` | The plugin sandbox and its permissions |
| `crates/ferret-macos` | Calls to Apple's APIs, and the only place where `unsafe` is allowed |
| `src-tauri` | The app itself: windows, commands and events |
| `ui` | The React interface |
| `rules` | Cleanup rules in TOML, each with its reason |
| `plugins/example` | A complete plugin to start from |

[ARCHITECTURE.md](docs/ARCHITECTURE.md) has the full picture and the reasons behind the main decisions.

## How your files are protected

Every change to your files goes through one path in `ferret-core`: preview, confirm, journal, execute, verify.

- Cleanup moves items to the Trash. It never ticks documents for you.
- Nothing is replaced without asking.
- A move to another disk is copied and compared first. Only then is the original removed.
- If Ferret or your Mac stops halfway, the journal lets Ferret finish or clean up at the next start.
- Undo works for file changes, except after you empty the Trash.

## Privacy

Ferret has no telemetry, no account and no cloud AI. The index, clipboard history and settings are stored in `~/Library/Application Support/app.ferret.io`.

AI requests go to Ollama on your own Mac, and Ollama's cloud models are refused. When you ask for a suggested model, Ferret looks up its size in the Ollama library, and Ollama downloads it once you agree.

## Contributing

Bug reports, fixes, cleanup rules, plugins and better documentation are all useful. Start with [CONTRIBUTING.md](CONTRIBUTING.md). The manual checks in [STATUS.md](docs/STATUS.md) are a good first task, because many need no code.

| If you want to | Go to |
|---|---|
| Get help or report a bug | [SUPPORT.md](SUPPORT.md) |
| Report a security problem | [SECURITY.md](SECURITY.md) |
| Write a plugin | [docs/PLUGINS.md](docs/PLUGINS.md) |
| See what changed | [CHANGELOG.md](CHANGELOG.md) |
| Make a signed release | [docs/RELEASING.md](docs/RELEASING.md) |

## License and trademarks

Copyright © 2026 Kurubaran Anandhan and contributors.

Ferret is free software under the [GNU General Public License, version 3](LICENSE) (`GPL-3.0-only`). You may use, study, change and share it. If you give a changed version to others, you must keep the copyright notices, say what you changed, and offer its complete source code under the same license. You cannot turn it into a closed source product.

The Ferret name and logo are not covered by that license. A changed version needs its own name and logo. See [TRADEMARKS.md](TRADEMARKS.md).

[COPYRIGHT.md](COPYRIGHT.md) explains who owns what, including the example plugin (MIT) and version 0.1.0, which was first released under MIT. [THIRD_PARTY.md](THIRD_PARTY.md) lists the libraries Ferret uses.

Ferret is not made or endorsed by Apple. Apple, macOS, Finder and Spotlight are trademarks of Apple Inc.
