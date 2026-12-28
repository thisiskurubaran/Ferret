# Development guide

This is for people who want to change Ferret. The [README](../README.md) lists the tools you need, and [ARCHITECTURE.md](ARCHITECTURE.md) explains the design.

## Run it

```bash
just setup
just dev
```

`just dev` starts the interface on port 5317 and opens the app. A change in `ui/` shows at once. A change in Rust rebuilds and restarts the app.

Only one Ferret can run at a time. If the installed one is open, a second start only brings its window to the front.

### Keep your own data apart

A development build uses the same data folder as the installed app. Give it another one:

```bash
FERRET_DATA_DIR="$(mktemp -d)" just dev
```

This separates the index, settings and journal. It does not separate your files: a move or a cleanup in that window is real.

| Variable | Effect |
|---|---|
| `FERRET_DATA_DIR` | Folder for the index, settings, journal and plugins. The default is `~/Library/Application Support/app.ferret.io`. |
| `FERRET_LOG` | `error`, `warn` (default), `info`, `debug` or `trace`. Logs go to the terminal. |

`ferret --launcher` opens the launcher of a running app, which helps in scripts.

### Work on the interface alone

```bash
pnpm --dir ui dev
```

Open <http://localhost:5317/test.html> for the main window or <http://localhost:5317/test.html?launcher> for the launcher. The page uses made-up data from `ui/src/test`, so it needs no Rust build and touches no files.

## Test it

| Command | Checks |
|---|---|
| `just test` | Everything below |
| `just test-rust` | All Rust tests |
| `just test-ui` | The interface tests, with Vitest |
| `cargo test -p ferret-core` | One crate |
| `cargo test -p ferret-core --test ops` | One test file |
| `just bench` | Name search on 500,000 files |
| `cargo test -p ferret-ai -- --ignored` | That the suggested models exist. This contacts the Ollama library. |

The tests in `tests/tests/volumes.rs` create small disk images to try moves between disks and a real Trash. They leave your own Trash alone.

Code that deletes, moves or replaces files must be tested in a temporary folder, for example with `tempfile`.

Tests check the source, not the finished app. After `just build`, open the app and look at what you changed.

## Common changes

### Add a command for the interface

1. Write the function in the fitting file in `src-tauri/src/commands` and mark it with `#[tauri::command]`.
2. Add it to `generate_handler!` in `src-tauri/src/main.rs`.
3. Add it to `ui/src/shared/ipc.ts`.
4. Run `just test`. It writes the TypeScript types to `ui/src/bindings`, and a test fails when both sides do not know the same commands.

Keep the logic in a crate, and the command short. Do not edit the files in `ui/src/bindings`.

### Add a cleanup rule

Rules are in `rules/*.toml`:

```toml
[[rule]]
id = "xcode-derived-data"
name = "Xcode build data"
category = "developer"
reason = "Build results and indexes. Xcode creates them again; the next build takes longer."
path = "~/Library/Developer/Xcode/DerivedData"
include = ["*"]
suggest_after_days = 14
apps = ["com.apple.dt.Xcode"]
```

Users see `reason`, so say what the files are and what happens when they are gone. Items are ticked only after `suggest_after_days`, and not while one of the `apps` is open.

Then add a case to `crates/ferret-clean/tests/rules.rs`. The test fails when a rule has no case.

### Change files on disk

Do not call `std::fs` for this. Build a request for the engine in `crates/ferret-core/src/ops`, so the change gets its preview, question, journal entry and undo.

### Call an Apple API

Put it in `crates/ferret-macos`. The other parts of Ferret do not allow `unsafe`. Write a safety comment for each use.

## Before you open a pull request

```bash
just lint
```

```bash
just test
```

CI runs these and `just build` on macOS. It also fails when the generated types are not committed.

## When something goes wrong

| Problem | Try |
|---|---|
| Port 5317 is in use | Quit the other `just dev` or `pnpm dev` |
| Full Disk Access is lost after a build | Sign with a certificate, see [RELEASING.md](RELEASING.md) |
| A warning about App Intents | Install the full Xcode, or ignore it. Only the Shortcuts actions are missing. |
| `can't find crate for core` when building the plugin | Run `just setup`, which adds the WebAssembly target |
