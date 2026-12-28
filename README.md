# Ferret
An open source, local-first Finder and Spotlight replacement for macOS, with cleanup tools.

**Status:** in development. [What works and what still needs a manual test](docs/STATUS.md).

## Develop
Needs Xcode Command Line Tools, Rust, Node.js, pnpm and `just`. The actions for Apple Shortcuts need the full Xcode; without it, everything else is built.

    cargo install just
    just setup
    just dev

`just test`, `just lint` and `just build` do what they say.

The website is in `site/`, made with React, GSAP and Motion. Open it with `just site`.

See the [changelog](CHANGELOG.md), [architecture](docs/ARCHITECTURE.md), [plugins](docs/PLUGINS.md), [releasing](docs/RELEASING.md) and [contributing](CONTRIBUTING.md).

## Privacy
No telemetry. AI runs locally.

## License
MIT
