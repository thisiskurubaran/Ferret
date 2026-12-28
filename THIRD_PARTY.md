# Third-party software

Ferret is built on the work of others. Each project below keeps its own copyright and license. The tables list what Ferret uses directly. The exact versions, and everything these depend on, are in `Cargo.lock` and `ui/pnpm-lock.yaml`.

## Rust crates

| Crate | License |
|---|---|
| [blake3](https://github.com/BLAKE3-team/BLAKE3) | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception |
| [block2](https://github.com/madsmtm/objc2) | MIT |
| [chrono](https://github.com/chronotope/chrono) | MIT OR Apache-2.0 |
| [dispatch2](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [drag](https://crates.io/crates/drag) | Apache-2.0 OR MIT |
| [flate2](https://github.com/rust-lang/flate2-rs) | MIT OR Apache-2.0 |
| [globset](https://github.com/BurntSushi/ripgrep/tree/master/crates/globset) | Unlicense OR MIT |
| [ignore](https://github.com/BurntSushi/ripgrep/tree/master/crates/ignore) | Unlicense OR MIT |
| [libc](https://github.com/rust-lang/libc) | MIT OR Apache-2.0 |
| [notify](https://github.com/notify-rs/notify.git) | CC0-1.0 |
| [notify-debouncer-full](https://github.com/notify-rs/notify.git) | MIT OR Apache-2.0 |
| [nucleo](https://github.com/helix-editor/nucleo) | MPL-2.0 |
| [objc2](https://github.com/madsmtm/objc2) | MIT |
| [objc2-app-kit](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-application-services](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-foundation](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-graphics](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-services](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-text](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-foundation](https://github.com/madsmtm/objc2) | MIT |
| [objc2-image-io](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-io-kit](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-pdf-kit](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-quick-look-thumbnailing](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-quick-look-ui](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-service-management](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-uniform-type-identifiers](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-user-notifications](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [objc2-vision](https://github.com/madsmtm/objc2) | Zlib OR Apache-2.0 OR MIT |
| [parking_lot](https://github.com/Amanieu/parking_lot) | MIT OR Apache-2.0 |
| [plist](https://github.com/ebarnard/rust-plist/) | MIT |
| [quick-xml](https://github.com/tafia/quick-xml) | MIT |
| [rayon](https://github.com/rayon-rs/rayon) | MIT OR Apache-2.0 |
| [regex](https://github.com/rust-lang/regex) | MIT OR Apache-2.0 |
| [rusqlite](https://github.com/rusqlite/rusqlite) | MIT |
| [rustix](https://github.com/bytecodealliance/rustix) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [serde](https://github.com/serde-rs/serde) | MIT OR Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | MIT OR Apache-2.0 |
| [starship-battery](https://github.com/starship/rust-battery) | ISC |
| [sysinfo](https://github.com/GuillaumeGomez/sysinfo) | MIT |
| [tantivy](https://github.com/quickwit-oss/tantivy) | MIT |
| [tar](https://github.com/composefs/tar-rs) | MIT OR Apache-2.0 |
| [tauri](https://github.com/tauri-apps/tauri) | Apache-2.0 OR MIT |
| [tauri-build](https://github.com/tauri-apps/tauri) | Apache-2.0 OR MIT |
| [tauri-plugin-dialog](https://github.com/tauri-apps/plugins-workspace) | Apache-2.0 OR MIT |
| [tauri-plugin-global-shortcut](https://github.com/tauri-apps/plugins-workspace) | Apache-2.0 OR MIT |
| [tauri-plugin-single-instance](https://github.com/tauri-apps/plugins-workspace) | Apache-2.0 OR MIT |
| [tempfile](https://github.com/Stebalien/tempfile) | MIT OR Apache-2.0 |
| [thiserror](https://github.com/dtolnay/thiserror) | MIT OR Apache-2.0 |
| [toml](https://github.com/toml-rs/toml) | MIT OR Apache-2.0 |
| [tracing](https://github.com/tokio-rs/tracing) | MIT |
| [tracing-subscriber](https://github.com/tokio-rs/tracing) | MIT |
| [ts-rs](https://github.com/Aleph-Alpha/ts-rs) | MIT |
| [ureq](https://github.com/algesten/ureq) | MIT OR Apache-2.0 |
| [uuid](https://github.com/uuid-rs/uuid) | Apache-2.0 OR MIT |
| [wasmtime](https://github.com/bytecodealliance/wasmtime) | Apache-2.0 WITH LLVM-exception |
| [wat](https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wat) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [xattr](https://github.com/Stebalien/xattr) | MIT OR Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2) | MIT |

## Interface packages

| Package | License |
|---|---|
| [@tanstack/react-virtual](https://github.com/TanStack/virtual) | MIT |
| [@tauri-apps/api](https://github.com/tauri-apps/tauri) | Apache-2.0 OR MIT |
| [lucide-react](https://github.com/lucide-icons/lucide) | ISC |
| [react](https://github.com/facebook/react) | MIT |
| [react-dom](https://github.com/facebook/react) | MIT |
| [zustand](https://github.com/pmndrs/zustand) | MIT |

## Website

These are used only by the website in `site`, not by the app.

| Package | License |
|---|---|
| [GSAP](https://gsap.com) | [GSAP Standard License](https://gsap.com/standard-license), which is not a free software license. [site/LICENSE.md](site/LICENSE.md) permits the combination. |
| [Motion](https://github.com/motiondivision/motion) | MIT |
| [React and React DOM](https://github.com/facebook/react) | MIT |

## Fonts

| Font | License |
|---|---|
| Inter, by The Inter Project Authors | [SIL Open Font License 1.1](https://openfontlicense.org) |
| Instrument Sans, by The Instrument Sans Project Authors | [SIL Open Font License 1.1](https://openfontlicense.org) |

## Notes

- Where a project offers a choice of licenses, Ferret uses one that is compatible with GPL-3.0.
- Crates under MPL-2.0, such as `nucleo`, are used unchanged. Their source code is at the links above or on [crates.io](https://crates.io).
- Ollama and ClamAV are separate programs that the user installs. They are not part of Ferret.

The full license texts of everything that is shipped are in [licenses/THIRD_PARTY_LICENSES.txt](licenses/THIRD_PARTY_LICENSES.txt), which is also inside the app, and in [site/public/licenses.txt](site/public/licenses.txt) for the website. After changing a dependency, run:

```bash
just licenses
```
