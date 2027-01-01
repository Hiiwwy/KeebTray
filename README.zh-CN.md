[English](README.md) | **简体中文**

<p align="center"><img src="src-tauri/icons/icon.png" width="80" alt="KeebTray"></p>
<h1 align="center">KeebTray</h1>
<p align="center">在 Windows 任务栏看键盘电量，电量低了会提醒你充电。</p>
<p align="center"><a href="https://github.com/Hiiwwy/KeebTray/releases/latest"><strong>下载 KeebTray</strong></a> · Windows 10 / 11（64 位）</p>

| 深色 | 浅色 |
| :---: | :---: |
| ![深色主面板](docs/screenshots/en-home-dark.png) | ![浅色主面板](docs/screenshots/en-home-light.png) |

点一下任务栏里的电池图标，就能看到键盘还剩多少电、现在用的是 2.4G、蓝牙还是 USB。最多可以同时看三把键盘。

KeebTray 支持 Magic-XKBD Gazell 2.4G 键盘和接收器，也能读取蓝牙键盘上报的电量。只插着接收器、键盘没连上时，面板会显示「待机中」。收起面板后，如果一段时间没操作，KeebTray 会暂停查询 2.4G 键盘的电量，让键盘正常休眠。

## 该下载哪个文件？

在[下载页](https://github.com/Hiiwwy/KeebTray/releases/latest)选一个就行。

- **安装版** `*-setup.exe` 适合日常使用。想收到 Windows 低电量通知，推荐用这个。
- **便携版** `*-portable.zip` 解压后双击 `keebtray.exe`。把同目录的 `WebView2Loader.dll` 一起留着。

程序没有数字签名，Windows 首次打开时可能会提示。请从上面的下载页获取文件，可用同页的 `SHA256SUMS.txt` 核对文件。

## 第一次用

默认情况下，键盘电量降到 **20%** 和 **10%** 时，KeebTray 会各提醒一次。点面板右上角的齿轮，在 **常规** 里可以调整提醒的电量、设置开机自启或切换中英文。

**蓝牙键盘** 在 Windows 里配对并连接后，通常就能在面板里看到。如果没出现，到 **设置 → 常规 → 蓝牙设备** 手动选中它，再点 **保存**。

**Kraze65 和 Magic-XKBD Gazell 接收器** 插上就能识别。用其他兼容型号时，先把键盘或接收器接到电脑的 USB 口，打开 **设置 → 型号 → 读取**，检查名称和类型后点 **添加**。如果接收器被认成了键盘，点型号旁的 **键盘**，改成 **接收器** 就行。

| 常规设置 | 添加或修改型号 |
| :---: | :---: |
| ![蓝牙选择和提醒电量](docs/screenshots/en-general-light.png) | ![型号列表](docs/screenshots/en-models-dark.png) |

有些键盘插线后只显示「已连接」。能否看到电量和信号，取决于[键盘和接收器固件](docs/firmware-telemetry-protocol.md)。

## 配对 Gazell 接收器

已经能用 2.4G 打字的话，可以跳过这一步。**重新绑定会覆盖接收器原来的配对。**

1. 把键盘切到有线模式，用 USB 线连上电脑。只插入要配对的那只接收器。接收器型号需要先添加，键盘可以不添加。
2. 点 **配对接收器 → 读取两端**，核对设备和地址尾号，再点 **绑定接收器**。
3. 等接收器重启，KeebTray 会自动检查配对结果。如果等待超时，先重新读取两端，别急着再绑定一次。

| 多把键盘 | 接收器配对 |
| :---: | :---: |
| ![同时查看三把键盘](docs/screenshots/en-triple-dark.png) | ![读取键盘和接收器地址](docs/screenshots/en-pair-dark.png) |

如果有两把同型号的键盘，可以双击面板上的 2.4G 键盘名称，分别改成「家里」和「办公室」，按回车保存。

## 用 Vial 改键

点 **Vial 改键**，KeebTray 会暂停监控，让[网页版 Vial](https://vial.rocks)连接键盘。改完后，先在网页里断开键盘或关掉标签页，再回到面板点 **恢复状态监控**。

## 更新键盘或接收器固件

只支持使用 Vial `vibl` 的设备和对应的 `.vfw` 文件。**刷错固件可能导致设备无法启动。** 请先核对型号、芯片和固件版本。即使文件检查通过，nRF52820 和 nRF52833 的固件也不能混用，要求加密固件的设备要用对应的加密版。

1. 一次只接要更新的设备。两者都要更新时，先刷接收器，拔下后再用 USB 线连接键盘。
2. 刷接收器前，先关闭键盘或切到蓝牙、有线模式。接收器重启前保持 2.4G 断开。
3. 打开 **设置 → 固件**，选中设备，点 **进入 Bootloader**。如果提示解锁，按住指定的组合键。设备已经进入刷机模式时可以跳过这一步。
4. 点 **选择 .vfw**，核对设备名和文件名，再点 **开始烧录**。确认后等设备重启，中途不要拔线。

如果发送中断，先拔掉设备，在断开状态下点刷新，再按设备说明重新进入刷机模式。详见[固件兼容性与恢复说明](docs/vibl-flashing-protocol.md)。

## 许可证

[MIT](LICENSE) © 2026 KeebTray Contributors
