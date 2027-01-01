**English** | [简体中文](README.zh-CN.md)

<p align="center"><img src="src-tauri/icons/icon.png" width="80" alt="KeebTray"></p>
<h1 align="center">KeebTray</h1>
<p align="center">A lightweight Liquid Glass tray companion for wireless mechanical keyboards.</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-16845b"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4">
  <img alt="Tauri v2 and Rust" src="https://img.shields.io/badge/Tauri-v2%20%2B%20Rust-263448">
</p>

| Dark | Light |
| :---: | :---: |
| ![Dark flyout](docs/screenshots/en-home-dark.png) | ![Light flyout](docs/screenshots/en-home-light.png) |

Captured on Windows 11 in demo mode. The scene picker is hidden in release builds.

## What you can do

- **Check battery at a glance.** The emerald tray gauge adapts to the taskbar theme. Amber and red mark low and critical levels. Click for the translucent Windows 11 panel, with a solid fallback on older systems.
- **Monitor up to three keyboards** over 2.4G Gazell, Bluetooth LE and USB. KeebTray automatically detects connected, paired BLE keyboards. A plugged-in receiver alone shows standby.
- **Let the keyboard sleep.** With the panel hidden, KeebTray pauses automatic 2.4G battery checks during inactivity so the keyboard can enter light and deep sleep.
- **Pair a Gazell receiver** even before registering a keyboard. The local address book learns model names and keeps your aliases. KeebTray reads the binding back after the receiver restarts.
- **Open [Vial Web](https://vial.rocks)** in one click. KeebTray stops polling and releases its HID handles before launching the browser.
- **Switch between English and Simplified Chinese.** Auto follows the system UI language, using English outside Chinese locales.

The portable ZIP is about **1.8 MiB**. Rust, Tauri v2 and plain HTML, CSS and ES modules use the system WebView2 runtime. No Electron, Node.js or frontend build step is required.

## Download for Windows x64

Open [**Releases**](https://github.com/Hiiwwy/KeebTray/releases) on this repository's GitHub page and choose a Windows 10 or 11 build.

| Download | When to choose it |
| --- | --- |
| **Installer** · `*-setup.exe` | Recommended for [Windows low-battery notifications](https://v2.tauri.app/plugin/notification/). Run the NSIS installer. |
| **Portable** · `*-portable.zip` | Extract the entire archive and run `keebtray.exe`. Keep `WebView2Loader.dll` beside it if included. |

These builds are unsigned. If [Microsoft Defender SmartScreen](https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/) warns on first launch, check the release tag and its [**Actions → Release**](https://github.com/Hiiwwy/KeebTray/actions/workflows/release.yml) build log. Compare `Get-FileHash .\your-download.zip -Algorithm SHA256` in PowerShell with `SHA256SUMS.txt` from the same release, substituting the actual filename. Only if you trust the download and the hashes match, choose **More info → Run anyway** when available.

**Upgrading from 0.2.x** · Quit the old app first. If `%APPDATA%\io.keebtray.app\config.json` is missing, KeebTray imports the previous settings and address book once, leaving the original intact. Startup registration is specific to the application. Check **Startup** after upgrading and disable the previous startup entry if needed.

## First connection

Click the battery icon to toggle the panel. Right-click for pairing, startup and quit. Launch with `--background` to start with the panel hidden. The default alert thresholds are **20%** and **10%**.

| Three devices | Pairing |
| :---: | :---: |
| ![Three keyboard connections](docs/screenshots/en-triple-dark.png) | ![Pair an unregistered keyboard](docs/screenshots/en-pair-dark.png) |

1. **Add a model.** Kraze65 (`584C:65A5`) and the Magic-XKBD Gazell Receiver (`0833:0220`) are built in. Connect another compatible wired keyboard or receiver via USB. Select **Settings → Models → Read**, check the type, name and VID/PID, then select **Add**. You can choose the type before or after reading. To correct a saved model, click **Keyboard** or **Receiver** beside its name. Changes save immediately. Register receivers before pairing.
2. **Pair if needed.** Switch the keyboard to wired mode and leave only the target receiver of that model plugged in. Select **Pair Receiver → Read Both**. Check the ID endings before choosing **Bind Receiver**. **Binding replaces the receiver's address.** Only use compatible Gazell firmware. Wait for restart verification. If it times out, read both IDs again before attempting another write.
3. **Name your keyboard.** Double-click the 2.4G name, edit it and press Enter. Automatic detection keeps the alias.
4. **Remap keys.** Select **Open Vial**. When finished, disconnect the web device or close the tab, then select **Resume Monitoring** from the panel or tray.

| General | Models |
| :---: | :---: |
| ![Language and BLE detection](docs/screenshots/en-general-light.png) | ![Built-in and custom models](docs/screenshots/en-models-dark.png) |

Under **Settings → General**, select individual Bluetooth devices if auto-detection misses a keyboard. Choose **Auto**, **ZH** or **EN** under **Language**, then **Save**. The panel and tray update immediately. Model changes save automatically.

USB can show **Connected** without a battery reading. Wireless battery and signal availability depend on firmware. See the [firmware protocol and extension proposal](docs/firmware-telemetry-protocol.md) (Chinese).

## USB firmware updates in v0.4.1

Open **Settings → Firmware** or **Flash Firmware** in the tray. Disconnect other bootloaders. For a verified wired keyboard, confirm **Enter Bootloader** and hold the indicated matrix keys if locked. If wired identity cannot be established, follow the board's physical bootloader procedure.

**Gazell receivers** have a separate entry in the device list. Leave just the target receiver plugged in. Turn the keyboard off or switch it to USB or BLE and keep 2.4G off until reboot. KeebTray checks for duplicate VID:PID, Console activity, battery replies and a local Vial identity before showing a receiver confirmation. It repeats the checks before the jump. The firmware routes each packet separately, so reconnecting at the last moment could still forward the jump to the keyboard. When in doubt, enter the bootloader physically.

Match the original PID and chip. Three nRF52820 receivers share a UID. The two universal receivers share `584C:0020` but require different images for **nRF52820** and **nRF52833**. Production HMC bootloaders require the corresponding encrypted image. Update the receiver first, then unplug it before updating the wired keyboard.

Choose a trusted local `.vfw`. KeebTray checks the container, payload SHA-256, one USB vibl (version 0 or 1) and all eight UID bytes. **A matching UID does not prove board or encryption compatibility.** Compare the USB name, VID:PID, UID, file and byte count. Check the board variant, partition size and plain/encrypted build before confirming. A wrong image can brick the device.

Keep USB connected. Progress counts bytes sent. After reboot, KeebTray checks the responding Vial application's UID. Standard vibl has no on-chip verification. If interrupted, unplug the target, click refresh while disconnected, then follow the board's recovery instructions to start a fresh bootloader session. Never probe or retry an interrupted session. See the [protocol and limitations](docs/vibl-flashing-protocol.md).

![Firmware in the Windows demo](docs/screenshots/firmware-en.png)

## Build and test

On Windows, install stable Rust with the MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++** and the Windows SDK, and WebView2 Runtime. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). From the repository root run

```sh
cd src-tauri
cargo test --lib --locked
cargo check --locked
cargo run --locked -- --mock
```

Quit any running instance before starting the demo. The debug-only `--mock` switch simulates devices and keeps changes in memory. It skips hardware access, notifications, startup changes and browser launches. Release builds exit when passed `--mock`. In the firmware picker, **Receiver · 2.4G online** demonstrates blocking and **Receiver · 2.4G offline** demonstrates the confirmed jump. In the demo, enter the bootloader, choose a simulated file, toggle **Mismatch** to test rejection, then **Match** to rehearse the confirmation and transfer.

To build the [NSIS installer](https://v2.tauri.app/distribute/windows-installer/) from `src-tauri`, run

```sh
cargo install tauri-cli --version "^2" --locked
cargo tauri build --bundles nsis
```

Find the installer in `target/release/bundle/nsis/`. For the executable alone, run `cargo build --release --locked --features custom-protocol`. Linux checks cover the portable core. macOS support is experimental and lacks BLE monitoring.

<details>
<summary>Optional hardware checks and macOS builds</summary>

On Windows, close KeebTray and other HID clients first. These opt-in probes access real devices. The BLE probe reports counts. The USB probe reads keyboard and receiver data without changing the binding.

```sh
cargo test --bin keebtray windows_ble_probe -- --ignored --nocapture
cargo test --bin keebtray windows_probe -- --ignored --nocapture
```

On macOS, install Xcode Command Line Tools and stable Rust, then use the same Tauri CLI with `cargo tauri build --bundles app,dmg`. This target needs on-device testing.

</details>

[CI](.github/workflows/ci.yml) checks Linux and Windows MSVC on pushes and pull requests. Push a matching version tag such as `v0.4.1` to run [Release](.github/workflows/release.yml), or supply an existing tag via **Run workflow**. It tests the tagged code and publishes the installer, portable ZIP, SHA-256 hashes and generated release notes.

## License

[MIT](LICENSE) © 2026 KeebTray Contributors.
