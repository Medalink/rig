# Rig

Native Windows hardware discovery, live PCIe/USB/storage change monitoring, local part photo cache, and interactive motherboard map

Run `cargo run --manifest-path desktop/Cargo.toml` for the desktop app.

## Checks

```sh
roster app check
cargo fmt --manifest-path desktop/Cargo.toml -- --check
cargo clippy --manifest-path desktop/Cargo.toml --all-targets -- -D warnings
```

Import new modules through ui/app.mjs and use the pinned Signal stylesheet in ui/index.html. Ship missing UI in signal-design first. Keep ui/packages and ui/signal pinned. See AGENTS.md.

Development builds skip updates by default. To try a signed sample, enable plugins.updater.active in desktop/tauri.conf.json, set plugins.updater.pubkey to the sample's public key and set `RIG_UPDATE_BASE` for that run. Serve release/latest.json under that base. Check the offer without installing.

Before shipping, configure plugins.fleet-updater.feedBase with a readable HTTPS URL, choose the directory or github layout, and set the app's public key. Keep the updater active. Commit desktop/Cargo.lock and replace the Signal example icons. Only publish signed installers.

Prepare the first release with `roster app release 0.1.0 --note "Describe what changed."`. For later versions use `roster app release 0.2.0 --since v0.1.0 --dry-run`. Review the notes before shipping. Never publish a package to a public registry.
