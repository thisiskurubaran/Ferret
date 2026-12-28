# Plugins

A plugin adds commands to the launcher. It is a WebAssembly module that Ferret runs in `wasmtime`. It has no file, network, clock or environment access. It can only call the functions below, and only with permissions the user approved.

[`plugins/example`](../plugins/example) is a complete plugin in Rust. Build it with `just plugin`, then choose Plugins › Install from Folder and pick `plugins/example`.

## Files

A plugin is a folder with `plugin.toml` and one `.wasm` file in binary format.

```toml
id = "org.example.words"        # lower case, unique
name = "Words"
version = "1.0.0"
api = 1
description = "Counts words."
wasm = "plugin.wasm"

[[command]]                     # at least one
name = "count"                  # sent to the plugin
title = "Count words"
keyword = "wc"                  # typed in the launcher, followed by the input

[[permission]]                  # none by default
kind = "read_files"
folders = ["~/Documents"]
reason = "To count the words of a file you name."
```

| Permission | Allows |
|---|---|
| `read_files` | `read_text` and `list_folder` inside `folders`. Links that lead outside are refused. |
| `search` | `search`, for names in the user's search folders |
| `read_clipboard` | `clipboard_text`. Entries marked as private are never returned. |

`reason` is shown to the user. There is no permission to change files. A plugin can only suggest an action, and the user chooses it.

Approval belongs to the exact files. If the manifest or module changes, Ferret asks again.

## What the module exports

| Export | Meaning |
|---|---|
| `memory` | Its memory |
| `ferret_alloc(len: u32) -> u32` | Returns space for `len` bytes. Ferret writes messages there. |
| `ferret_run(ptr: u32, len: u32) -> u64` | Runs a command. The answer is `pointer << 32 \| length`. |

`ferret_run` receives JSON:

```json
{ "command": "count", "input": "text after the keyword" }
```

It returns JSON. `action` is optional.

```json
{ "items": [
  { "title": "2 words", "subtitle": "7 characters", "action": { "type": "copy", "text": "2" } },
  { "title": "notes.txt", "subtitle": "", "action": { "type": "reveal", "path": "/Users/me/notes.txt" } }
] }
```

## What the module can import

`ferret.call(ptr: i32, len: i32) -> i64` takes a JSON request and returns a packed pointer and length, like `ferret_run`. The answer is `{"ok": value}` or `{"error": "text"}`.

| Request | `ok` value |
|---|---|
| `{"fn": "read_text", "path": "~/Documents/a.txt"}` | The text |
| `{"fn": "list_folder", "path": "~/Documents"}` | List of `path`, `name`, `is_dir`, `size`, `modified` |
| `{"fn": "search", "query": "lease", "limit": 20}` | List of paths, at most 200 |
| `{"fn": "clipboard_text"}` | The text, or `null` |

## Limits

A command may run for five seconds and use 64 MB of memory. Each run starts with fresh memory. Ferret shows at most 100 items, removes control characters and never treats plugin output as markup.
