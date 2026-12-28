# Lists the recipes.
default:
    @just --list

# Installs everything needed. Xcode Command Line Tools, Rust, Node.js and pnpm must be there.
setup:
    rustup component add rustfmt clippy
    rustup target add wasm32-unknown-unknown
    pnpm --dir ui install --frozen-lockfile
    pnpm --dir site install --frozen-lockfile
    cargo fetch --locked
    cargo tauri --version || cargo install tauri-cli --version "^2" --locked

# Runs the app with live reload.
dev:
    cargo tauri dev

# Runs all tests. This also writes the TypeScript types in ui/src/bindings.
[parallel]
test: test-rust test-ui

test-rust:
    cargo test --workspace

test-ui:
    pnpm --dir ui test

# Checks search speed with 500,000 names. The limit is 50 ms.
bench:
    cargo test --release -p ferret-core --test index -- --ignored --nocapture

[parallel]
lint: lint-rust lint-ui lint-licenses

lint-rust:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

lint-ui:
    pnpm --dir ui lint

# Checks that the license texts match the libraries in use.
lint-licenses:
    python3 licenses/generate.py --check

# Collects the license texts of all libraries again. Run it after changing a dependency.
licenses:
    python3 licenses/generate.py

# Builds the example plugin, so plugins/example can be installed in Ferret.
plugin:
    cd plugins/example && cargo build --release --target wasm32-unknown-unknown
    cp plugins/example/target/wasm32-unknown-unknown/release/ferret_example_plugin.wasm plugins/example/plugin.wasm

# Shows the website with live reload.
site:
    pnpm --dir site install --frozen-lockfile
    pnpm --dir site dev

# Builds Ferret.app and the disk image in target/release/bundle.
build:
    rm -rf ui/dist
    cargo tauri build
    # The app must hold the interface that was just made, not an older one.
    test -s target/release/bundle/macos/Ferret.app/Contents/Resources/THIRD_PARTY_LICENSES.txt
    strings target/release/bundle/macos/Ferret.app/Contents/MacOS/ferret | grep -qF "$(basename ui/dist/assets/index-*.js)"
