# Magic-XKBD Gazell 主机协议核查

核查基线为相邻目录 `Magic-XKBD-gazell` 的 `e45c9ed`，以及 `gazell-pair-web` 的 `protocol.mjs`、`models.mjs`。本文只描述 Gazell 构建。ESB 数据包、Bootloader 和 Vial 标准改键命令不作为遥测来源。

## 已实现的 Raw HID

匹配 USB 总线、Usage Page `FF60` 和 Usage `61`。下表按 **去掉 Report ID 后** 的 32 字节负载、零起始下标描述，两端均补零。hidapi 写入前加一个 `00`，总计 33 字节。输入只接收 32 字节或以 `00` 开头的 33 字节，不接收其他 Report ID、长度不符或原样回显的数据。

| 请求前缀 | 接口 | 请求参数 | 有效回复及语义 |
| --- | --- | --- | --- |
| `FE F0` | USB 键盘 | 无 | 字节 0–7 是两个小端 FICR DEVICEID，8–31 全零。拒绝全 00、全 FF 地址 |
| `FE F1` | Gazell 接收器 | 字节 2–9 为原始键盘地址 | 设备回显请求，调度 EEPROM 保存并重启。回显不能证明已保存 |
| `FE F2` | Gazell 接收器 | 无 | 字节 0–7 为当前生效的两个小端 base_add，8–31 全零 |
| `FE F3` | 经接收器转发给 Gazell 键盘 | 无 | 字节 0 为电量百分比 0–100，1–31 全零。需要键盘启用 VBAT_MEASURE_ENABLE |

- 在 `porting/protocol/nrf5x/usb_main.c:1187–1272`，F0 由非 GZLL_HOST 处理，F1 和 F2 在接收器本地处理。F1 把保存任务放入调度队列并回显，任务写入 DONGLE_PAIR_ADDRESS，等待 100 ms 后复位。
- `porting/protocol/nrf5x/protocol_gzll_host.c:554` 只在内部连接标志有效时转发其余请求，断开时交给本地 VIA。键盘在 `protocol_gzll_device.c:448–462` 的调度回调中处理 F3。仓库的 `tests/test_gazell_recovery.py` 也有此命令的回归用例。三个目标键盘的 `rules.cmake` 启用了测量，各自的 `battery_service_get_vbat_level_user` 完成 ADC 到百分比的换算。
- F3 没有请求序号。一次格式正确的回复是近期无线通信的证据。超时、原样回显、固件不支持都不能证明休眠。接收器单独出现时显示“接收器已插入（键盘休眠或未连接）”。未发现 USB 直连 F3 处理器、原始毫伏、充电标志、独立在线/休眠查询或 Raw HID RSSI。不能用插线或电量回升推断充电，也不能用百分比反推电压。
- 配对只在显式操作时发生。先读两端完整地址，界面只显示末两字节。写前按接口和型号重新枚举、验证唯一接收器、重读地址，任一变化即停止。已一致时不写。每次确认至多发一次 F1，即使写入报错也只观察重启。必须先枚举到目标缺席，再枚举到身份匹配的唯一设备，最后用 F2 逐字节验证。18 秒超时或未能观测断开时要求人工重读，绝不自动重发。

## v0.2.1 主机识别与扫描范围

- 只枚举 USB FF60:61 作为候选。后台仅访问已登记的设备。未登记设备的产品名和 VID/PID 来自枚举，型号页“读取”只填表。两类设备使用同一 Raw HID 接口。接收器类型建议参考固件 `keyboards/xl_studio/dongle/keymaps/` 下的 `hmc_universal`（`584C:0020`）、`kraze67`（`584C:6721`）、`x80_g`（`584C:8021`）以及产品名线索。建议不代表固件兼容性，手动登记的类型优先。选择未登记候选并明确读取或绑定时才查询该键盘的 F0。F1 仍只发给通过身份与唯一性检查的已登记接收器。
- 每个已登记键盘实例在监控时尝试一次 F0，实例消失时清理缓存。配对操作单独重读。按回复的原始字节顺序将有效地址编码成 16 位大写十六进制，存入本机配置的 aliases，自动学习只填空缺。
- 各接收器独立请求 F3，收到电量后再用本地 F2 获取绑定地址。无法确认地址时仍保留电量，但不能改名或按地址合并。型号来自本机地址簿，蓝牙设备按 Windows 设备 ID 单独识别。
- `ble_mode` 支持 Auto、Manual 和 Off。没有该字段时，合并并去重旧 `ble` 与 `ble_devices`，有有效选择则迁移为 Manual，否则为 Auto。所有读数按稳定身份去重和独立告警，面板只取前三台。

主面板显示时约每 4 秒被动采集，F3 间隔 10 秒。隐藏后约每 6 秒被动采集，Windows 空闲满 20 秒或 Console 最近报告 `no packets` 时不自动发送 F3，否则后台间隔为 60 秒。跳过查询时保留最近的电量和地址。`connected=0` 直接转待机，恢复无线活动后在允许查询时补查一次。重新打开主面板有 3 秒防抖，手动刷新、绑定成功和恢复监控会立即查询。

## 可选 Console RSSI

`porting/protocol/nrf5x/usb_main.c:430–441,2152–2168` 定义独立的只读 Console 集合 `FF31:74`。在同时启用 `CONSOLE_ENABLE` 与 `GZLL_RSSI_CONSOLE_ENABLE` 时，`gazell/host/pl_gzll_hc.c:111–187` 将接收包的 RSSI 统计按最多 32 字节分片，输出带换行的 ASCII 文本。默认统计间隔是 2000 ms，可由固件覆盖。

工具在查询 F3 之前，为每只已登记的接收器分别匹配 VID/PID 和序列号。只有来源双向唯一时才读取，缺序列号且同型号多只、序列号重复或多个 Console 匹配时跳过。拼接分片并忽略填充零，取完整 `GZLL RSSI last=… avg=…` 行的 last 有符号值（dBm）。遇到 `GZLL RSSI no packets`、缺少本次有效样本或来源不明确时隐藏信号条。无任何 Console 写入。进入配对或暂停时关闭该句柄。调试日志可被关闭，不应将它视作所有接收器都具有的命令接口。

## BLE

`porting/protocol/nrf5x/ble/ble_bas_service.c` 使用 Nordic BLE BAS，支持读和通知，默认测量间隔 2000 ms。SDK 的 `components/ble/common/ble_srv_common.h` 定义 Battery Service `180F`、Battery Level `2A19`。

Windows 仅在已配对和已连接列表的交集中读取电量。Auto 通过 [BluetoothLEDevice.Appearance](https://learn.microsoft.com/en-us/uwp/api/windows.devices.bluetooth.bluetoothledevice.appearance) 读取标准外观，Keyboard（`0x03C1`）入选，Mouse（`0x03C2`）、音频、手柄等明确的其他类别排除。未知或通用 HID 外观时，复用 Bluetooth HID 枚举并按 48 位设备地址交叉匹配键盘集合（Usage Page 1、Usage 6）或已登记键盘 VID/PID。此时若同地址还声明了鼠标、游戏控制器等集合，会保守排除。若系统未暴露可核对的地址，或复合键盘漏识别，可用 Manual 按系统设备 ID 多选。Off 仅保留设置中的配对列表，不查询连接状态和电量。

先尝试系统电量属性，再使用标准 BAS 缓存读取，不订阅键盘输入、不写 CCCD、不启动配对或保持连接。系统缓存可能滞后，界面不显示蓝牙信号数值。可参照 [Microsoft GATT 客户端说明](https://learn.microsoft.com/en-us/windows/apps/develop/devices-sensors/gatt-client)。

## 建议的后续扩展（未实现，不发送）

建议在固件侧先注册两个只读操作 GET_CAPABILITIES 和 GET_TELEMETRY。**操作码待分配**，在核对全部 Vial、厂商及 Bootloader 命令空间前不要探测未知操作码。以固件发布清单明确声明支持的产品和版本为入口，旧设备继续使用原有 F0–F3。接收器本地截获扩展查询，直接读取无线侧缓存，不把未知操作透传给键盘。

下列布局仅为拟议的 v1，所有多字节整数均为小端，仍为 32 字节，预留位写零。

| 字节 | 建议字段 |
| --- | --- |
| 0–1 | 命令族与待分配的操作码 |
| 2–3 | 版本 1、请求序号。回复必须原样带回 |
| 4–5 | 响应签名 ASCII GL，避免把回显当成测量结果 |
| 6 | 结果码。0 成功，1 不支持，2 暂无样本，3 忙 |
| 7 | 能力位图。bit 0–5 依次表示连接态、电量、电压、充电、RSSI、样本年龄 |
| 8 | 本帧有效位图，与能力位图同序。缺失字段不参与显示，零电量仍然有效 |
| 9 | 链路态。0 未知，1 未连接，2 在线，3 键盘显式声明休眠 |
| 10 | 电量百分比，0–100 |
| 11–12 | 电池电压，uint16 毫伏 |
| 13 | 充电态。0 未知，1 放电，2 充电，3 已充满，4 外部供电未充电 |
| 14 | 接收器测得的最后一包 RSSI，int8 dBm |
| 15–18 | 采样至今的毫秒数，uint32 |
| 19–31 | 预留 |

能力查询只需返回公共头与能力位图。采样超时应清除有效位，单纯丢包不能标成休眠。只有收到已认证来源的明确睡眠事件才报告休眠。主机校验版本、签名、操作码、序号、结果码、有效位及数值范围。失败则回退旧路径，不触发写入。
