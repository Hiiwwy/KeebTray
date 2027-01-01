# Vial vibl 与 Magic-XKBD 烧录协议核查

**v0.4.1 在标准 vibl 烧录基础上增加 Gazell 接收器独立断链检查。** 已核实标准报文和容器格式。标准 vibl 没有逐块写入应答、设备端摘要查询或 Flash 读回命令。实际样本还存在跨设备共享 UID 和明文、加密包共用容器头的情况。仅凭设备唯一、UID 相等、文件 SHA-256 正确，无法确认目标板、固件变体和引导加载器所需的镜像类型。

## 核查基线

- [vial-gui，aef8222](https://github.com/vial-kb/vial-gui/tree/aef8222a2d0429a183b2ed692d5f9efcfd383f08/src/main/python) 中的 `util.py`、`vial_device.py`、`protocol/constants.py`、`protocol/keyboard_comm.py`、`unlocker.py` 和 [firmware_flasher.py](https://github.com/vial-kb/vial-gui/blob/aef8222a2d0429a183b2ed692d5f9efcfd383f08/src/main/python/editor/firmware_flasher.py#L21-L100)。
- [vibl，0b9d1b0](https://github.com/vial-kb/vibl/tree/0b9d1b0f5027cbf1860ef08ac091818b501cd4c7) 的 [HID 描述符与命令处理](https://github.com/vial-kb/vibl/blob/0b9d1b0f5027cbf1860ef08ac091818b501cd4c7/bootloader/src/hid.c#L102-L118)、[USB 字符串](https://github.com/vial-kb/vibl/blob/0b9d1b0f5027cbf1860ef08ac091818b501cd4c7/bootloader/src/usb.c#L39-L44) 和 [CLI](https://github.com/vial-kb/vibl/blob/0b9d1b0f5027cbf1860ef08ac091818b501cd4c7/cli/main.c)。
- 相邻 `Magic-XKBD-gazell` 工作树，HEAD 为 `9bf7d767678c689c218b56d3bac086f6b0421d40`。核查本地 `components/vial-qmk/quantum/{via,vial}.{c,h}`、`util/vial_generate_vfw.py`、nRF5x USB/Gazell 路由、板级回调、编译规则和现有构建样本。该仓库记录的 vial-qmk 子模块指针为 `27f0980b71ba6b52afc281bc0c90dba9bc4af904`，本地目录无独立检出信息。
- Gazell 工作树中的 nRF52 Bootloader 子模块为空。依照 `docs/hmc-production-ids-and-bootloaders.md`，只读核对相邻 `Magic-XKBD` 中的独立检出，提交 `dc21efc6998ca48442936e0895e07a59db725fad` 与子模块指针一致。依据为 `src/usb/vibl/{usb_descriptors,usb,vibl_handler}.c`。未将 BLE 引导程序当成 USB 实现。

## HID 设备身份

偏移均从零开始，下表报文不含 hidapi 写入所需的前导 Report ID `00`。

| 模式 | Usage Page / Usage | 序列号包含 | 主机输出 / 设备输入 |
| --- | --- | --- | --- |
| Vial 应用 | `FF60:0061` | `vial:f64c2b3c` | 32 / 32 字节 |
| Gazell 接收器应用 | `FF60:0061` | `lgstudio:dongle` 或已识别的接收器型号，仍需核对 `FE F2` 与本地身份 | 32 / 32 字节 |
| vibl 引导 | `FF00:0001` | `vibl:d4f8159c` | 64 / 8 字节 |

应用和引导的 hidapi 写入分别为 33、65 字节。官方 GUI 按序列号子串 `VIAL_SERIAL_NUMBER_MAGIC` 和 `VIBL_SERIAL_NUMBER_MAGIC` 识别两种模式。表中引导集合及长度来自官方 STM32 和本地 nRF52 的 USB 报告描述符。序列号魔数只标识协议，不能唯一标识物理设备。不能借用应用的 32 字节解析器读取引导应答。

## 有线应用、解锁与跳转

应用请求右侧补零至 32 字节。以下信息来自本地 `quantum/vial.c:87–100,139–190`、`quantum/via.c:433–465` 及官方 GUI。

| 请求 | 返回与状态变更 |
| --- | --- |
| `FE 00` | 字节 0–3 为小端 Vial 协议版本，4–11 为原序 8 字节 UID。字节 12 的 bit 0 表示 VialRGB，并非 vibl 支持标志。 |
| `FE 05` | 字节 0 为已解锁标志，1 为解锁进行中标志。2–31 最多 15 对矩阵行列，未用位置为 `FF`。 |
| `FE 06` | 启动解锁并重置计数器。处理器未写入新的完成标志，不能把返回的请求内容视作解锁成功。 |
| `FE 07` | 字节 0、1 同状态查询，2 为剩余计数。GUI 每 200 ms 查询。本地计数初值 50，组合键全部按下且经过超过 100 ms 才递减，否则重置。计数不是秒数。仅字节 0 等于 1 表示已解锁。 |
| `0B` | 标准安全构建要求已解锁，先回送报文，等待 100 ms 再跳转。板级重置可能先于回包。回显本身不能证明已进入引导，需观察重新枚举和目标 UID。 |

官方 GUI 使用键盘定义中的 `vial.vibl` 判断是否展示固件更新器。标准 `id_bootloader_jump` 分支只在启用 Vial 且未定义 `VIAL_INSECURE` 时编译。启用 `VIAL_INSECURE` 只说明默认已解锁，不能据此推断支持跳转。

本地的 `keyboards/xl_studio` 下，`kraze65_nxf5x.c:163`、`nrf5x_80.c:142`、`nrf52840_75.c:246` 及 `dongle.c:40` 各自有 `raw_hid_receive_kb` 的 `0B` 分支。75 另检查 USB 模式。平台 `porting/platforms/nrf5x/bootloaders/plum_bl.c:24` 检查 USB 已配置。

## v0.4.1 接收器路由与断链守卫

以下路径均相对同一份 Magic-XKBD-gazell 源码。核对了本地 dongle 构建的 GZLL_HOST、VIAL_INSECURE 与序列号编译定义。

1. `keyboards/xl_studio/dongle/rules.cmake:46–48` 启用 VIA、Vial 并强制 VIAL_INSECURE。`porting/cmake/common_features.cmake:179–182,215–217` 为无线 host 指定 `lgstudio:dongle`，键盘使用 Vial 序列魔数。不能只用键盘序列号筛选接收器。
2. `porting/protocol/nrf5x/usb_main.c:1203–1271` 在 host 本地处理 F1/F2，F2 返回原序绑定地址。其余交给 `protocol_gzll_host.c:554–563`。每个请求单独判断连接状态，在线时转发并返回，断链时才调用本地 `raw_hid_receive`。F2 不证明断链。
3. 本地 `quantum/via.c:210–224,433–465` 先限制解锁中的命令，再分发。FE 前缀由 `vial_handle_cmd` 处理，FE 00 读本地 UID，05 读状态。当前 dongle 的 `quantum/vial.c:30–36,139–190` 初始已解锁，无需 06/07，尤其不能在免解锁构建中无条件发送 06。安全构建如报告锁定才走 06/07，锁定或解锁中不允许 0B。安全构建的 VIA 直接接管 0B，未解锁时跳过，绝不回落到板级处理。当前免解锁构建没有这个 case，0B 才经 default 进入 `keyboards/xl_studio/dongle/dongle.c:40`，先回显后跳转。
4. `protocol_gzll_device.c:450–461` 中仅启用 VBAT_MEASURE_ENABLE 的键盘必答 F3 电量。有效 0–100% 一律拦截。断链时本地 Vial 对未知 F3 原样返回。超时或异常包不能证明断链；回显也可能来自不测电的键盘，必须结合接收器身份。Console 有真实包或 connected=1 时拦截。只有启用了 RSSI 日志的构建才周期输出，单有 FF31:74 不表示支持此日志。
5. 应用在显示确认前、确认后及跳转前复核同 VID:PID 的 USB Raw HID 唯一性、绑定地址与本地 UID。依据 `docs/hmc-production-ids-and-bootloaders.md:8–21,70`，584C:8021、6721、0020 的 nRF52820 接收器共用 584C91828B020082，0020 另有 nRF52833 版 584C91828B020083。nRF52833 通用版和无已知型号映射的接收器必须取得新的 `no packets connected=0`。`FF31:74` 缺失或没有该行时，请按板型说明物理进入引导。nRF52820 量产版未开 RSSI 日志时用已核实的 USB 型号与接收器 UID 交叉判定。旧 0833:0220 的 UID 和键盘可能相同，额外核对本地 Vial 设备定义。按 `quantum/vial.h` 和 `vial.c:102–120`，FE 01 返回前四字节小端长度，FE 02 的字节 2–3 为小端页号，每页 32 字节，仅取定义长度。构建样本 `build/xl_studio/dongle/src/vial_generated_keyboard_definition.h` 与 `keymaps/{default,hmc}/vial.json` 用官方生成器压缩的结果均为 188 字节，SHA-256 为 `e833278f77ac62cfb170ce9a9aa60b8326573a0937dc6b04fa4d8dc53d44e134`。这是区分同 UID 应答的设备定义指纹，不限制待刷固件的摘要。
6. **请先关掉无线键盘或切换至 USB / BLE，直至接收器重启完成都不要重新连接 2.4G。** 固件没有原子化的“仅本地跳转”，最后一次检查和 0B 之间仍可能重连。无法确认时使用板型规定的物理引导方式。确认一次有效，最长 60 秒；插拔或更换选择后需重新检查。量产升级先接收器后键盘，逐一连接并核对角色、原应用 PID、芯片及明文/加密要求。通过本工具跳转时保存原应用身份，重启后校验角色、原 VID:PID 和完整应用 UID。仅检测到手动进入的 vibl 时不推测原应用角色。

## .vfw 文件

| 字节范围 | 内容 |
| --- | --- |
| 0–7 | ASCII `VIALFW00` 或 `VIALFW01`，官方 GUI 接受两种，本地生成器写入后者 |
| 8–15 | 8 字节键盘 UID，保持原始顺序 |
| 16–23 | 小端无符号 64 位 Unix 构建时间戳 |
| 24–31 | 本地生成器填零，官方 GUI 不解析此区，没有可依赖的长度、板型或加密标志 |
| 32–63 | SHA-256 的 32 字节二进制摘要 |
| 64 至文件末尾 | payload，长度等于文件大小减 64 |

摘要只覆盖原始 payload，不含头、UID 和传输补零。头不足 64 字节、空 payload、无效 UID、摘要错误或分块计数越界均应拒绝。UID 要与引导返回值逐字节相同。按 64 字节向上取整，块数必须为 1–65535，最大可表示 4,194,240 字节。这个上限只来自计数字段，不能代替具体硬件的应用分区上限。文件摘要不认证来源。

## vibl 命令与应答边界

依据 [官方处理器状态机](https://github.com/vial-kb/vibl/blob/0b9d1b0f5027cbf1860ef08ac091818b501cd4c7/bootloader/src/hid.c#L236-L325) 与 GUI 的 `cmd_flash`。下列命令都右补零至 64 字节，`56 43` 表示 ASCII `VC`。

| 顺序 | 主机输出 | 设备端行为 |
| --- | --- | --- |
| 1 | `56 43 00` | 返回 8 字节，首字节为版本。官方 GUI 接受 0、1。两份核查的引导实现均以 1 开头，其余字节为零。 |
| 2 | `56 43 01` | 返回原序 8 字节 UID。不能把回显、短包、全零或全 FF 当作有效身份。 |
| 3 | `56 43 02 LL HH` | 从偏移 3 读取小端 16 位块数，切换到数据态。没有应用层 ACK。 |
| 4 | 连续原始 64 字节块 | 最后一块不足时补零。无命令头、序号和逐块 ACK。收满指定块数后返回命令态。 |
| 5 | `56 43 03` | 请求重启。没有确认已成功写入或已启动应用的应答。 |

官方 GUI 另有可选的 `56 43 04`，用于首次启动恢复布局。它不提供校验，不应作为验证步骤发送。标准实现没有设备端 SHA-256 比对、Flash 读回、写入进度或状态查询命令。

应用查询与 GUI 的引导 UID 枚举读取使用 500 ms 超时。烧录器的版本、UID 读取未显式传入非零超时，包装函数默认值为 0。官方没有定义页 ACK 等待时长。GUI 以 hidapi 写入长度 65 判断完整发送，不能将其当作 Flash 落盘证明。官方工具存在发送重试，不能照搬到要求破坏性操作不重发的实现中。nRF52 USB 代码中的 60 秒定时器是引导退出计时器，不是 ACK 超时。

**中断恢复风险。** 数据态会把后续 64 字节全部当成镜像数据，即使它看起来是版本或 UID 查询。发生中断后不得在原会话发送探测、重启或补写命令。需要先按板型恢复说明重新进入一个确定的新引导会话。重启后重新查到应用 UID 仅能证明应用响应，不能证明镜像与文件逐字节相同。

## 共享 UID 与包类型风险

对相邻仓库现有构建样本做了只读检查。以下三份的 payload SHA-256 均符合各自头内摘要，魔数均为 `VIALFW01`，且 UID 均为 `CD09030220F52833`。

| 样本 | 文件字节数 |
| --- | ---: |
| `xl_studio_dongle_default.vfw` | 88,868 |
| `xl_studio_dongle_default_encrypt.vfw` | 88,880 |
| `Magic-XKBD-kraze65_nxf5x-VIAL6-VIA9-20261204_encrypt.vfw` | 123,152 |

前两份的前 32 字节完全相同，第三份是历史键盘包。共享 UID 的接收器和键盘文件都可能通过相同的 UID 门槛。`keyboards/CMakeLists.txt:246–271` 对明文和加密输入使用同一个容器生成器。文件名可改，不能用后缀证明加密方式。

量产文档 `docs/hmc-production-ids-and-bootloaders.md` 还记录了 Kraze67 和 Kraze65 Tri-Mode 共享 `584C91828B010284`，多个接收器型号共享 `584C91828B020082`。量产引导要求对应的加密包。现有引导应答未提供可核实的板型变体、加密要求或可写分区大小。

**采用的安全边界**：不锁定设备白名单或发布摘要。键盘跳转必须排除接收器并取得正向 F0 身份；接收器跳转必须独立通过上述断链守卫和二次确认。无法证实直连时请按板型说明手动进引导。写入必须满足唯一 USB vibl、受支持版本、文件完整性与完整 UID 匹配。发送 56 43 02 前必须由用户再次核对 USB 名称、VID:PID、完整 UID、文件名、大小、板型和明文或加密版本。即使 UID 相同，选错也可能变砖。数据态中断后禁止重试或探测原会话。成功提示只覆盖发送完成和应用重新枚举后的 UID 应答，标准协议无法校验芯片内 Flash。
