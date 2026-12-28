# Releasing

`just build` makes `target/release/bundle/macos/Ferret.app` and a disk image beside it. By default the app has an ad-hoc signature. It runs on the Mac that built it, but other Macs block it, and macOS forgets its permissions after every build.

## Keep permissions between builds

macOS ties Full Disk Access and Accessibility to the signature. With an ad-hoc signature every build counts as a new app: the switch in System Settings still looks on, but access is refused. Any certificate from Xcode avoids this on your own Mac. It puts your name in the app's signature.

```
APPLE_SIGNING_IDENTITY="Apple Development: Name (ID)" just build
```

## Sign and notarize

You need a paid Apple Developer account and a **Developer ID Application** certificate in your keychain. An "Apple Development" certificate is not enough for other Macs.

1. Find the name of the certificate:

   ```
   security find-identity -v -p codesigning
   ```

2. Create an app-specific password at account.apple.com.
3. Set these in your shell. Do not put them in a file in this repository.

   ```
   export APPLE_SIGNING_IDENTITY="Developer ID Application: Name (TEAMID)"
   export APPLE_ID="you@example.com"
   export APPLE_PASSWORD="app-specific password"
   export APPLE_TEAM_ID="TEAMID"
   ```

4. Run `just build`. Tauri signs with the hardened runtime, sends the app to Apple and attaches the ticket.
5. Check the result:

   ```
   codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/Ferret.app
   spctl --assess --type execute --verbose target/release/bundle/macos/Ferret.app
   xcrun stapler validate target/release/bundle/macos/Ferret.app
   ```

Ferret needs no entitlements: plugins run in an interpreter, so nothing needs executable memory. It is not sandboxed, because a file manager must reach the files the user chooses, so it cannot be sold in the Mac App Store.

## Before a release

1. Set the version in `Cargo.toml`, `src-tauri/tauri.conf.json` and `ui/package.json`, and describe it at the top of `CHANGELOG.md`. The website shows that file. After publishing the disk image, set its address and checksum in `site/src/shared.jsx`, and the version, date and facts in `Install.jsx`, `App.jsx` and `Legal.jsx` beside it.
2. Run `just licenses` if a dependency changed. `just build` puts the license texts into the app. Then run `just lint`, `just test` and `just bench`.
3. Go through the manual tests in [STATUS.md](STATUS.md).
4. Check that the models in `config/models.toml` still exist: `cargo test -p ferret-ai -- --ignored`.
