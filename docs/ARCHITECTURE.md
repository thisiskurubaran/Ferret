# Ferret architecture

## System
```mermaid
flowchart TB
  User --> Launcher
  User --> Manager[File manager]
  subgraph UI[React UI]
    Launcher
    Manager
    Clean[Cleanup and tools]
  end
  UI <-->|typed commands and events| Tauri[src-tauri]
  Tauri --> Core[ferret-core: index, search, operations]
  Tauri --> Cleanup[ferret-clean]
  Tauri --> AI[ferret-ai]
  Tauri --> Plugins[ferret-plugins: WASM sandbox]
  Tauri --> Mac[ferret-macos]
  Cleanup -->|all changes| Core
  AI --> Core
  Core --> DB[(SQLite and journal)]
  Core --> Text[(tantivy)]
  Core --> FS[(File system)]
  AI --> Ollama[Ollama on localhost]
  Mac --> Apple[Quick Look, Vision, hotkeys, windows, clipboard]
  Cleanup -.optional.-> Clam[ClamAV process]
```

## Indexing and search
```mermaid
flowchart LR
  Watch[scan and watch] --> Extract[extract text and OCR]
  Extract --> Store[(SQLite, tantivy, vectors)]
  Query --> Rank[match and rank] --> Results
  Store --> Rank
```

## Safe file changes
```mermaid
flowchart LR
  Request --> Preview --> Confirm --> Journal --> Execute --> Verify
  Verify --> Undo[Undo available]
```

## Project structure
```
ferret/
├── README.md  CHANGELOG.md  CONTRIBUTING.md  CODE_OF_CONDUCT.md
├── SECURITY.md  SUPPORT.md
├── LICENSE  COPYRIGHT.md  TRADEMARKS.md  THIRD_PARTY.md
├── Cargo.toml  justfile
├── crates/
│   ├── ferret-core/     # index/ search/ ops/ journal/
│   ├── ferret-clean/    # scanners/ uninstaller/ monitor/
│   ├── ferret-ai/       # models/ embed/ ask/
│   ├── ferret-plugins/  # host/ permissions/
│   └── ferret-macos/    # native APIs, only unsafe code
├── src-tauri/           # commands/ events/ capabilities/
├── ui/src/              # launcher/ manager/ cleanup/ settings/ shared/
├── design/              # logo sources, font licenses
├── rules/               # cleanup rules (TOML)
├── config/models.toml
├── plugins/example/
├── tests/               # end-to-end
├── licenses/            # license texts shipped with the app, and the script that collects them
├── site/                # landing, changelog, terms and privacy pages, published by site.yml
├── docs/                # architecture, development, plugins, releasing, status
└── .github/             # workflows, issue and pull request templates
```

## Rules
- UI never touches the file system directly.
- `ferret-core` has no Tauri dependency.
- Plugins reach the system only through permitted host functions.

## Decisions
- **Trash:** `ferret-macos` calls `trashItemAtURL` itself. The `trash` crate does not say where an item landed, and undo needs that.
- **Emptying the Trash:** `ops/delete.rs` deletes only direct children of the real Trash folders (home, iCloud Drive, other disks), follows no links and leaves locked items. It is an operation with preview and journal, but without undo; earlier moves of the same items to the Trash lose their undo too.
- **Put Back:** the journal knows where items went that Ferret moved to the Trash. For the others, `ops/origin.rs` reads the `.DS_Store` file in the Trash, where Finder notes it. Apple does not document that format, so an item without a readable note is refused with a message.
- **Permissions:** `ops/access.rs` changes the read, write and execute bits, never follows links and notes the old bits for undo. Owners and access control lists stay as they are.
- **Passwords of archives:** they are kept in memory only, in a type that does not print itself. The journal does not hold them. New archives use AES-256, which hides the contents and not the file names.
- **Items of the system:** apps from the App Store belong to `root`, and macOS lets only their owner move them. The preview says so. When the user confirms, macOS itself asks for an administrator's password and `chown` makes the user the owner; Ferret never sees the password. The item then goes to the Trash as usual, so undo works.
- **Sizes of apps:** a package counts as one item, so its size is measured after the list is shown, one package at a time, and kept for ten minutes.
- **Walking folders:** `task::on_walkers` runs folder walks on up to eight threads. The sizes of folders, the junk scan, the disk map and the look for large files use it.
- **Building the interface:** `tauri.conf.json` names the folder `ui` for its build commands. Without it Tauri takes the first `package.json` it finds, which can be the one of the website. `just build` also checks that the app holds the interface that was just made.
- **Disk map:** the latest map is kept in `map.json` and shown at once. `DiskMap::refreshed` then asks the change history of macOS which folders changed and measures only those. Other disks have no such history; their map shows its date and can be measured again. A file with several names (hard links) counts in equal shares, so that any part can be measured without the rest.
- **Folder sizes and growth:** lists take folder sizes from the kept disk map and do not measure by themselves. A short note of the large folders is saved in `map-history` with a map, and What Grew compares a new map with such a note.
- **Libraries:** the insides of apps and of Photos, Music, TV, iMovie and similar libraries are not indexed (`files::is_sealed`). Their apps manage and change them all the time. The library itself is found by name.
- **Calculator:** `ferret-core` has its own. The common crate for this, `evalexpr`, is AGPL, which adds terms that Ferret does not have.
- **Types:** `cargo test` writes `ui/src/bindings` from the Rust types with `ts-rs`. A UI test checks that both sides know the same commands.
- **Copies:** data goes to a hidden partial file beside the target, is compared with `blake3`, then renamed. The journal is written before each step, so `recover` can finish or remove what a crash left.
- **Cleanup suggestions:** each rule sets `suggest_after_days`. `ferret-clean` ticks an item only when it is that old, its app is closed, its project is idle and it holds no documents. The note beside each item gives the reason.
- **Watching:** `notify-debouncer-full` runs with `NoCache`. Its default cache walks every watched folder and follows links, which took many gigabytes of memory in a home folder with `pnpm` projects.
- **Starting:** macOS keeps a history of changed folders (FSEvents). `Indexer::catch_up` asks for the changes since the last start and reads only those folders. It scans everything when that history has gaps or was started anew, when a searched folder is on another disk or behind a link, when the searched folders or exclusions changed, when a folder that could not be read now can be, and at least once a week. Items that did not change are not written again.
- **Reading text:** text is saved every 20 seconds instead of after every group of files, so there is less to merge. On battery and in Low Power Mode one background thread reads files; otherwise a third of the cores do, and the user's own work goes first.
- **Size of the text index:** the stored text is compressed with zstd in blocks of 64 KB. An index written with other settings is built again.
- **Idle text index:** its writer is closed when all text is saved, which ends its threads. Asking the allocator to give back free memory was tried and made no difference.
- **Questions about meaning:** only documents, PDF files and pictures get embeddings; code is found by its words. One thread does this after a start and a minute after files change, and waits while energy is saved.
- **Generated code:** code in folders such as `Pods`, `vendor`, `build` and `dist`, lock files, and code that says a tool wrote it are found by name only. Documents, PDF files and pictures there are still read. This is a setting.
- **Hidden windows:** they are not told about a new index. The launcher searches afresh when it opens, and the main window is told when it is shown.
- **Automatic rules:** a rule runs by itself only when the user marked it automatic, and only for files that arrive afterwards. The run goes through the same operations and journal, never replaces a file, and shows a message with Undo. `src-tauri/src/schedule.rs` runs it and the weekly look for junk.
- **iCloud downloads:** `evict` checks that a file is completely uploaded before it asks macOS to remove the local copy.
- **Searchable PDFs:** PDFKit has an option for this, but its output had no text. `ferret-macos/src/convert.rs` writes the page picture and the text recognized by Vision itself.
- **Git:** the branch comes from the files in `.git`. Changed files come from an installed `git`, so Ferret needs no Git library.
- **Shortcuts:** App Intents exist only in Swift. `ferret-macos/build.rs` compiles `swift/Intents.swift` and makes the description that macOS reads from the app. Without Xcode the build goes on, prints a warning and leaves these actions out.
- **Onboarding:** the default search folders are the whole home folder and iCloud Drive. macOS has no way for an app to give itself Full Disk Access or to free ⌘Space, so Ferret opens the right page and watches for the change. The guide pictures in `ui/src/guide` are from macOS 27.
- **TypeScript 6:** `typescript-eslint` does not support version 7 yet.
- **Licenses:** Ferret is GPL-3.0-only, and all dependencies allow use in such an app. The example plugin is MIT, so its code can be copied into any plugin. `nucleo` and a few small dependencies (`cssparser`, `selectors`, `dtoa-short`, `option-ext`) are MPL-2.0 and used unchanged. The bundled fonts Inter and Instrument Sans are under the SIL Open Font License 1.1. ClamAV (GPL) is a separate program that the user installs. The website, which is not part of the app, uses GSAP under its own free license.
