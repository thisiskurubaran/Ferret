# Getting help

## Look here first

- [README.md](README.md) covers installing and permissions.
- [STATUS.md](docs/STATUS.md) lists what is tested and what is not.
- [Open and closed issues](https://github.com/thisiskurubaran/Ferret/issues?q=is%3Aissue) may already have the answer.

## Common problems

### macOS will not open Ferret

The build is not notarized yet. Try to open it once, then go to System Settings › Privacy & Security and choose Open Anyway.

### ⌘Space still opens Spotlight

Turn off Spotlight's shortcut in System Settings › Keyboard › Keyboard Shortcuts › Spotlight, or choose another shortcut in Ferret's settings. Ferret does not change this by itself.

### Folders look empty or access is refused

Give Ferret Full Disk Access in System Settings › Privacy & Security, then reopen it. If you built Ferret yourself, the permission can stop working after each build. [RELEASING.md](docs/RELEASING.md) explains how to avoid that.

### There are no AI features

Install [Ollama](https://ollama.com/download/mac), start it, and choose a model in Ferret's settings. Ferret hides these features when Ollama or a suitable model is missing.

### A file is not found by its contents

Check that its folder is not excluded in Settings. Generated code, and the insides of apps and photo libraries, are left out on purpose.

## Ask or report

Open an [issue](https://github.com/thisiskurubaran/Ferret/issues/new/choose). For a bug, include the Ferret version, the macOS version, your Mac model and the steps.

To get more detail, quit Ferret and start it from Terminal:

```bash
FERRET_LOG=debug /Applications/Ferret.app/Contents/MacOS/ferret
```

Read the output before you share it, because it can contain file names.

Report security problems as described in [SECURITY.md](SECURITY.md).
