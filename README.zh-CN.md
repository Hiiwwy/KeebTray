[English](README.md) | **简体中文**

<p align="center"><img src="src-tauri/icons/icon.png" width="80" alt="KeebTray"></p>
<h1 align="center">KeebTray</h1>
<p align="center">轻量的无线机械键盘托盘工具，在液态玻璃面板里查看电量、连接状态和配对信息。</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-16845b"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4">
  <img alt="Tauri v2 and Rust" src="https://img.shields.io/badge/Tauri-v2%20%2B%20Rust-263448">
</p>

| 深色 | 浅色 |
| :---: | :---: |
| ![深色主面板](docs/screenshots/en-home-dark.png) | ![浅色主面板](docs/screenshots/en-home-light.png) |

截图来自 Windows 11 模拟模式，正式版隐藏底部的场景选择器。

## 核心功能

- **在托盘看电量**。翡翠绿电池图标随任务栏深浅色自动反色，低电量变为琥珀色，紧急时变红。单击打开 Windows 11 原生磨砂面板，系统不支持时使用实色背景。
- **同时查看最多三台键盘**，支持 2.4G Gazell、蓝牙 BLE 和 USB 有线。自动发现已配对且在线的蓝牙键盘。只有接收器插入时显示待机。
- **让键盘自然休眠**。面板隐藏后，空闲时自动暂停 2.4G 电量探测，让键盘正常进入浅睡和深度休眠。
- **免登记配对 Gazell 接收器**。本地地址簿自动学习型号、保留自定义别名。接收器重启后会回读地址，确认绑定成功。
- **一键打开 [Vial 网页版](https://vial.rocks)**。打开浏览器前自动停止轮询并释放 HID 句柄，避免与网页争用通道。
- **简体中文和英文双语**。默认跟随系统界面语言，简繁中文系统显示简体中文，其他语言显示英文。

便携 ZIP 约 **1.8 MiB**。应用使用 Rust、Tauri v2 和原生 HTML、CSS、ES 模块，复用系统 WebView2 运行时。无需 Electron、Node.js 或前端打包工具。

## 下载 Windows x64 版

进入本仓库 GitHub 首页的 [**Releases**](https://github.com/Hiiwwy/KeebTray/releases)，选择适用于 Windows 10 或 11 的版本。

| 下载文件 | 使用方式 |
| --- | --- |
| **安装版** · `*-setup.exe` | 运行 NSIS 安装程序。需要 [Windows 低电量桌面通知](https://v2.tauri.app/plugin/notification/)时推荐使用。 |
| **便携版** · `*-portable.zip` | 完整解压后运行 `keebtray.exe`。若包含 `WebView2Loader.dll`，请将它与主程序放在同一目录。 |

当前构建未签名。首次启动若遇到 [Microsoft Defender SmartScreen](https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/) 提示，可先核对版本标签，在 [**Actions → Release**](https://github.com/Hiiwwy/KeebTray/actions/workflows/release.yml) 查看对应的源码和构建记录。用 PowerShell 运行 `Get-FileHash .\下载文件名.zip -Algorithm SHA256`，将文件名换成实际下载的文件，与同一版本的 `SHA256SUMS.txt` 对照。确认来源可信且哈希一致后，若系统提供该选项，可点击 **更多信息 → 仍要运行**。

**从 0.2.x 升级**时，请先退出旧程序。若 `%APPDATA%\io.keebtray.app\config.json` 不存在，KeebTray 会自动导入原配置和地址簿，原文件保持不变。系统自启项按应用分别登记，升级后请检查“自启”开关，必要时关闭旧程序的自启项。

## 第一次连接

左键单击电池图标打开或收起面板，右键可以配对、切换自启或退出。加上 `--background` 参数启动时只显示托盘图标。默认低电量和紧急提醒阈值分别为 **20%** 和 **10%**。

| 三台设备 | 接收器配对 |
| :---: | :---: |
| ![三种连接方式](docs/screenshots/en-triple-dark.png) | ![免登记配对](docs/screenshots/en-pair-dark.png) |

1. **添加型号**。内置 Kraze65（`584C:65A5`）和 Magic-XKBD Gazell 接收器（`0833:0220`）。将其他兼容键盘切到 USB 有线模式，或插入接收器。点 **设置 → 型号 → 读取**，核对类型、名称和 VID/PID 后点 **添加**。读取前后均可手选类型。若已添加为错误类型，点击列表中该型号旁的 **键盘** 或 **接收器** 即可修改，立即保存。接收器需先登记才能配对。
2. **按需配对**。键盘切到有线模式，同型号接收器只插入目标一只。点 **配对接收器 → 读取两端**，核对地址尾号后再点 **绑定接收器**。**绑定会覆盖接收器原地址**，请先确认键盘固件支持 Gazell。等待重启回读校验，若超时，先重新读取两端再决定是否重试。
3. **自定义别名**。双击 2.4G 设备名，修改后按回车保存。自动学习会保留已有别名。
4. **网页改键**。点 **Vial 改键**。完成后先断开网页中的设备或关闭标签页，再从面板或托盘选择 **恢复状态监控**。

| 常规 | 型号 |
| :---: | :---: |
| ![蓝牙自动发现与语言切换](docs/screenshots/en-general-light.png) | ![内置和自定义型号](docs/screenshots/en-models-dark.png) |

蓝牙键盘未被自动识别时，可在 **设置 → 常规** 手动勾选指定设备。“语言”提供 **自动、中文、EN**，保存后面板与托盘同步更新。型号增删即时保存。

USB 有线模式下可能只显示“已连接”。无线电量和信号的可用性取决于固件，详见[固件协议核查与扩展提案](docs/firmware-telemetry-protocol.md)。

## v0.4.1 有线固件烧录

从 **设置 → 固件** 或托盘菜单 **固件烧录** 进入。请先断开其他引导设备。已确认直连的有线键盘可点击 **进入 Bootloader**，确认后按提示长按对应矩阵行列的解锁键。无法确认直连时，请按板型说明手动进入引导。

**Gazell 接收器** 有独立的设备选项。只插入目标接收器，关闭键盘或切至 USB / 蓝牙，直到刷完重启都不要恢复 2.4G。软件会检查同 VID:PID 唯一性、Console 活动、电量应答与本地 Vial 身份，通过后才显示接收器确认页，跳转前再次核验。固件逐包决定路由，若恰在最后一刻重连，跳转仍可能转发到键盘。无法确认时请按板型说明物理进入引导。

请核对原应用 PID 和芯片。三款 nRF52820 接收器共用 UID。两款通用接收器均为 `584C:0020`，**nRF52820 与 nRF52833 不能混刷**。HMC 量产引导使用对应加密包。先更新接收器，拔掉后再接线更新键盘。

选择可信的本地 `.vfw`。软件检查容器、数据 SHA-256、USB vibl 唯一性、版本 0 或 1 及完整 8 字节 UID。**相同 UID 可能对应不同板型、明文或加密版本。** 请在确认页核对 USB 名称、VID:PID、UID、文件名与字节数，确认固件符合板型、分区大小和引导的加密要求。误刷可能导致设备变砖。

操作期间请勿拔线。进度表示主机已发送的数据比例，重启后核对 Vial 应用应答的 UID。标准 vibl 无法校验芯片内 Flash。若发送中断，请先拔下目标设备，在断开状态下点击刷新，再按板型恢复说明进入全新的引导会话。不要在原会话中重试或探测。详见[协议与安全边界](docs/vibl-flashing-protocol.md)。

![Windows 模拟模式下的固件页](docs/screenshots/firmware-zh.png)

## 开发与构建

Windows 需要稳定版 Rust MSVC 工具链、Visual Studio Build Tools 的“使用 C++ 的桌面开发”组件、Windows SDK 和 WebView2 运行时。可参考 [Tauri 环境准备](https://v2.tauri.app/start/prerequisites/)。在仓库根目录运行

```sh
cd src-tauri
cargo test --lib --locked
cargo check --locked
cargo run --locked -- --mock
```

运行前请先退出已有实例。`--mock` 仅供调试构建使用，底部可以切换模拟场景。设置只在内存中生效，模拟模式不会访问硬件、发送通知、修改自启或打开浏览器。正式版收到此参数会直接退出。固件页选择“接收器 · 2.4G 在线”演练拦截，选择“接收器 · 2.4G 断开”演练确认跳转。进入引导并选择模拟文件，点击“模拟不匹配”验证拦截，再切回匹配状态即可演练二次确认和发送流程。

在 `src-tauri` 下运行以下命令生成 [NSIS 安装包](https://v2.tauri.app/distribute/windows-installer/)

```sh
cargo install tauri-cli --version "^2" --locked
cargo tauri build --bundles nsis
```

安装包位于 `target/release/bundle/nsis/`。只需主程序时运行 `cargo build --release --locked --features custom-protocol`。Linux 用于验证跨平台核心逻辑。macOS 适配处于实验阶段，暂不支持 BLE 监控。

<details>
<summary>可选的硬件检查与 macOS 构建</summary>

在 Windows 上先退出 KeebTray 和其他 HID 客户端。以下操作会访问真实硬件。第一条命令汇总蓝牙设备数量，第二条读取键盘和接收器数据，不会修改绑定。

```sh
cargo test --bin keebtray windows_ble_probe -- --ignored --nocapture
cargo test --bin keebtray windows_probe -- --ignored --nocapture
```

macOS 需要 Xcode Command Line Tools 和稳定版 Rust。安装相同的 Tauri CLI 后可用 `cargo tauri build --bundles app,dmg` 打包，仍需实机验证。

</details>

[CI](.github/workflows/ci.yml) 在推送和拉取请求时检查 Linux 与 Windows MSVC。推送与项目版本对应的标签（如 `v0.4.1`）即可触发 [Release](.github/workflows/release.yml)，也可在 **Run workflow** 中指定已有标签。工作流测试该标签的代码，发布安装包、便携 ZIP、SHA-256 校验文件和自动生成的变更说明。

## 许可证

[MIT](LICENSE) © 2026 KeebTray Contributors。
