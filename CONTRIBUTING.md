# Contributing to Ferret

Thanks for helping. This page covers what to do before, during and after a change. For the setup and the layout of the code, read the [development guide](docs/DEVELOPMENT.md).

## Ways to help

- Report a bug with steps that show it.
- Go through a manual check in [STATUS.md](docs/STATUS.md) and report what you saw.
- Fix an [open issue](https://github.com/thisiskurubaran/Ferret/issues).
- Add a cleanup rule for an app that leaves junk behind.
- Write a [plugin](docs/PLUGINS.md).
- Correct or improve the documentation.

## Before you start

Small fixes can go straight to a pull request. For a new feature or a large change, open an issue first, so nobody spends a weekend on something that does not fit.

Some things will not be accepted, because they go against what Ferret is for:

- Telemetry, accounts, ads or cloud AI
- A "free up RAM" button
- File changes that skip the preview, the question or the journal
- Changing macOS settings without the user knowing

## Make the change

1. Fork the repository and create a branch from `main`.
2. Run `just setup`, then `just dev`.
3. Make the change. Keep it to one subject.
4. Add or update tests when the behavior changes.
5. Run `just lint` and `just test`. CI runs both, and `just build`.
6. Commit the files in `ui/src/bindings` if they changed. `just test` writes them.
7. Open a pull request. Say what changed, why, and how you checked it.

## Rules for the code

- Code that deletes or moves files is tested only in temporary folders. Never try it on real files.
- Every file change goes through the operations in `ferret-core`.
- `unsafe` is allowed only in `ferret-macos`, and each use needs a comment that says why it is safe.
- The interface never touches the file system. It asks through a command.
- Treat file contents, clipboard text and plugin output as untrusted.
- Errors have types (`thiserror`), and the user sees a message they can act on.
- Public Rust items need documentation.
- Controls need a name and a role for VoiceOver, and must work with the keyboard.
- A new dependency needs a license that is compatible with GPL-3.0. Add it to [THIRD_PARTY.md](THIRD_PARTY.md) and run `just licenses`.

A cleanup rule also needs a clear `reason` and a test. The development guide shows how.

## Commit messages

Write a short first line in the imperative, such as "Skip locked files in the junk scan". Add a paragraph below it if the reason is not obvious.

Sign off each commit with `git commit -s`. This adds a `Signed-off-by` line with your name, which confirms the [Developer Certificate of Origin](https://developercertificate.org): you wrote the change or may submit it, and you agree to share it under Ferret's license.

## License of your contribution

You keep the copyright in what you write, and you license it under GPL-3.0-only like the rest of Ferret. Changes to `plugins/example` are under MIT, and changes to `site` include the permission for GSAP in [site/LICENSE.md](site/LICENSE.md). See [COPYRIGHT.md](COPYRIGHT.md).

## Behavior

Be kind and stick to the subject. The [code of conduct](CODE_OF_CONDUCT.md) applies in issues, pull requests and reviews.
