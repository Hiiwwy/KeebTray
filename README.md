**English** | [简体中文](README.zh-CN.md)

<p align="center"><img src="src-tauri/icons/icon.png" width="80" alt="KeebTray"></p>
<h1 align="center">KeebTray</h1>
<p align="center">See your keyboard’s battery level in the Windows taskbar and get a reminder when it’s time to charge.</p>
<p align="center"><a href="https://github.com/Hiiwwy/KeebTray/releases/latest"><strong>Download KeebTray</strong></a> · Windows 10 and 11 (64-bit)</p>

| Dark | Light |
| :---: | :---: |
| ![Dark panel](docs/screenshots/en-home-dark.png) | ![Light panel](docs/screenshots/en-home-light.png) |

Click the battery icon in the system tray to see how much charge you have left and whether you’re using 2.4G, Bluetooth or USB. You can keep an eye on up to three keyboards at once.

KeebTray works with Magic-XKBD Gazell keyboards and receivers. It can also show battery levels for Bluetooth LE keyboards that report them. If the receiver is plugged in but the keyboard is offline, you’ll see **Standby**. With the panel closed, KeebTray pauses 2.4G battery checks when you’re idle so the keyboard can sleep.

## Which file should I download?

Pick one file from the [latest release](https://github.com/Hiiwwy/KeebTray/releases/latest).

- **Installer** (`*-setup.exe`) is the best choice if you want Windows notifications when your battery runs low.
- **Portable** (`*-portable.zip`) runs without installation. Extract the ZIP and open `keebtray.exe`. Keep `WebView2Loader.dll` in the same folder.

Windows may show a warning the first time you open KeebTray because the app is unsigned. Download it from the release page above. You can check the file against `SHA256SUMS.txt` on the same page.

## Getting started

Connect your keyboard and click the battery icon in the system tray. By default, KeebTray alerts you at **20%** and **10%**. Click the gear and open **General** to change those levels, start KeebTray with Windows or switch between English and Simplified Chinese.

**Bluetooth keyboards** appear automatically once you pair and connect them in Windows. If yours is missing, select it under **Settings → General → Bluetooth** and click **Save**.

**Kraze65 and the Magic-XKBD Gazell Receiver** are recognized out of the box. For another compatible model, plug the keyboard or receiver into USB and choose **Settings → Models → Read**. Check the name and type, then click **Add**. If a receiver shows up as a keyboard, click **Keyboard** next to its name and change it to **Receiver**.

| General settings | Adding or editing a model |
| :---: | :---: |
| ![Bluetooth devices and battery alerts](docs/screenshots/en-general-light.png) | ![Keyboard and receiver models](docs/screenshots/en-models-dark.png) |

Some keyboards only show **Connected** over USB. Battery and signal readings depend on the [keyboard and receiver firmware](docs/firmware-telemetry-protocol.md) (in Chinese).

## Pairing a Gazell receiver

If you can already type over 2.4G, skip this step. **Pairing replaces the receiver’s existing binding.**

1. Switch the keyboard to wired mode and connect it with a USB cable. Plug in only the receiver you want to pair. Add the receiver model first if needed. You can pair the keyboard without adding its model.
2. Click **Pair Receiver → Read Both**. Check the devices and the last digits of each address, then click **Bind Receiver**.
3. Wait for the receiver to restart. KeebTray checks the pairing automatically. If it times out, read both addresses again before trying another write.

| Multiple keyboards | Receiver pairing |
| :---: | :---: |
| ![Three connected keyboards](docs/screenshots/en-triple-dark.png) | ![Reading the keyboard and receiver addresses](docs/screenshots/en-pair-dark.png) |

Have two keyboards of the same model? Double-click a 2.4G keyboard’s name, type something like “Home” or “Office” and press Enter.

## Remapping keys with Vial

Click **Open Vial**. KeebTray pauses monitoring so [Vial Web](https://vial.rocks) can connect to the keyboard. When you’re done, disconnect the keyboard in Vial or close the tab, then click **Resume Monitoring** in KeebTray.

## Updating keyboard or receiver firmware

You’ll need a device that uses the Vial `vibl` bootloader and a matching `.vfw` file. **The wrong firmware can prevent your device from starting.** Check the model, chip and firmware version first. Files for nRF52820 and nRF52833 are not interchangeable, even if they pass the file checks. If your device requires encrypted firmware, use the encrypted version.

1. Connect only the device you’re updating. If you need to update both, do the receiver first. Unplug it before connecting the keyboard by USB.
2. Before updating a receiver, turn the keyboard off or switch it to Bluetooth or USB. Keep 2.4G disconnected until the receiver restarts.
3. Open **Settings → Firmware**, select the device and click **Enter Bootloader**. Hold the unlock keys if prompted. Skip this step if the device is already in bootloader mode.
4. Click **Choose .vfw**. Check the device name and filename, then click **Flash Firmware**. Once you confirm, leave the device plugged in until it restarts.

If the transfer stops unexpectedly, unplug the device and click Refresh while it’s unplugged. Follow the instructions for your model to enter bootloader mode again. See [firmware compatibility and recovery](docs/vibl-flashing-protocol.md) (in Chinese).

## License

[MIT](LICENSE) © 2026 KeebTray Contributors
