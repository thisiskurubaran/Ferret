# Security

## Supported versions

Fixes go into the latest release. Older versions get none.

## Report a problem

Please do not describe a security problem in a public issue.

1. Open the [Security page](https://github.com/thisiskurubaran/Ferret/security) of the repository and choose "Report a vulnerability".
2. If you do not see that button, open an issue titled "Security contact" without any details. The maintainer will arrange a private way to talk.

Include:

- The Ferret and macOS versions
- Steps to reproduce it, or a small example
- What an attacker could do, or which files could be lost

Remove private file names and contents from logs and screenshots.

Ferret is maintained by one person in their own time, so there is no promised response time. Please give the maintainer a fair chance to fix the problem before you publish it. You will be named in the release notes if you want.

## What counts

- Losing or damaging files, even without an attacker
- A plugin that gets more access than the user approved
- File contents, clipboard text, plugin output or AI answers that trigger an action
- A cleanup rule that reaches outside its folder, for example through a link
- Private clipboard entries that end up in the history
- File names or contents that leave the Mac

Problems in Ollama, ClamAV or macOS belong with those projects, unless Ferret uses them in an unsafe way.

## Known limits

- Releases are notarized by Apple from version 0.2.0. Version 0.1.0 is signed but not notarized.
- Ferret is not sandboxed, because a file manager must reach the files you choose.
- The malware scan uses ClamAV and finds only what ClamAV knows.
