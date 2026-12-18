# Rig

Rig shows the hardware in your Windows PC and where it connects to the motherboard. It tracks changes to PCIe, USB, and storage devices while it runs.

## Install on Windows 10 or 11

Download the signed `Rig_*_x64-setup.exe` installer from [GitHub Releases](https://github.com/Medalink/rig/releases) and run it. To get a newer version, open **Settings** and select **Check for updates**. Rig verifies the update signature before installation.

## Inspect your hardware

Rig includes a verified layout for the ASUS ROG Crosshair X870E Extreme. On other boards, **Auto-layout** estimates pin positions.

- Zoom and pan the motherboard and rear I/O maps. Select a pin to inspect a slot or port. If the layout differs from your board, use **Calibrate pins** or **Calibrate rear pins** to move and resize pins. Select **Save layout** to keep changes to both maps.
- Watch live CPU, RAM, GPU, network, and storage readings in the status bar.
- Open **Cooling** to see fans, controllers, and available sensor readings. For motherboard fan speeds, enable **Shared Memory Support** in the optional HWiNFO64 app and leave it running. Rig shows Super I/O fan RPMs when the sensor labels match your board's headers.
- Open **Systems** to inspect PCIe connections, audio devices, firmware, security settings, and UPS devices. The internal headers table lists the connectors your firmware reports through SMBIOS Type 8.

## Photos and local data

Rig looks up product photos online using hardware model names. It checks the image format, file size, and dimensions before caching a photo. Use **Set photo / link** to upload or paste a photo, enter an image URL, or save a product page.

| Folder | Contents |
| --- | --- |
| `%LOCALAPPDATA%\Rig\cache\photos` | Validated photos and the index of product links |
| `%LOCALAPPDATA%\Rig\layouts` | Pin positions and sizes for each board |
| `%APPDATA%\com.medalink.rig` | Window size and position |

In **Settings**, you can clear the photo cache or reset the board pin calibration.

## Build on Windows

Install the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows) and Rust with rustup. Cargo needs access to [Medalink/fleet-kit](https://github.com/Medalink/fleet-kit) for the pinned `fleet-media` and `fleet-updater` crates.

Build the executable from the repository root.

```powershell
cargo build --locked --release --manifest-path desktop/Cargo.toml
```

To build an NSIS installer, install the Tauri 2 CLI and [configure updater signing](https://v2.tauri.app/plugin/updater/#signing-updates). For a fork, set your own `plugins.updater.pubkey` and `plugins.fleet-updater.feedBase` in `desktop/tauri.conf.json`. Keep the private key outside the repository.

```powershell
cd desktop
cargo tauri build --bundles nsis
```

The source version stays at `0.0.0-dev`. Development builds skip update checks by default. The [release script](scripts/release.ps1) sets the version in an exported copy and signs the Windows app, installer, and update.

## License

Rig is licensed under [GPL-3.0-only](LICENSE).
