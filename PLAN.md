# HALogcat 0.8.0 无线调试计划与验收

| 场景 | 操作与验收标准 | 本轮验证 |
|---|---|---|
| Android 插线 | 选择已授权 USB 设备，读取 WLAN 地址，优先复用已开启的 TLS 端口，旧版切到 5555。无线目标在线后自动选中 | 模拟工具通过，已在 Android 真机只读检查 WLAN 地址 |
| 鸿蒙插线 | 用所选 USB 设备运行 tmode port 8710，重试 tconn，核对设备列表 | 模拟工具通过 |
| Android 无线配对 | 支持六位码、独立配对和连接端口、mDNS 自动发现、手动补充地址、错误信息脱敏 | 模拟工具通过 |
| 鸿蒙无线调试 | 输入手机显示的 IP 和端口，通过 tconn 连接，按设备提示授权 | 模拟工具通过 |
| 断开 | 仅对当前指定的无线地址执行 disconnect 或 tconn -remove，核对设备列表 | 两端模拟工具通过 |

在 Windows x64 运行了 395 项常规测试，全部通过。另有 10 项按需运行的测试和辅助进程，其中无线模拟与截图专项已单独通过。格式、全目标 Clippy 严格检查通过。分页书签测试已改为等待索引完成后再验证导出。

验证期间 Android 已通过 TCP 连接，鸿蒙 USB 离线。未对真实设备执行端口切换、配对、断开或拔线测试。未在 Linux 和 macOS 运行。本次支持 IPv4。实际可用方式取决于设备系统、调试权限、局域网和 ADB / HDC 版本。

模拟测试在独立临时目录编译连接器，校验命令参数、标准输入、在线状态与目标选择。复现命令为 `cargo test --locked wifi_mock_connectors -- --ignored --nocapture`。详细步骤见 [无线调试说明](README_zh.md)。

## HALogcat 0.7.0 移动端日志接入与验收

沿用 Rust + egui 和现有日志引擎。优先用 Android 原生采集通道，iOS 和 Flutter SDK 按所选日志来源独立启用。外部 SDK、设备工具及真机日志均未打包。

| 优先级 | 交付内容 | 验收状态 |
|---|---|---|
| P0 | Android 复用 ADB，提供全部、Native、Flutter 三种模式 | 通过。点击切换保留原始流和已有查询，Android 真机抽样解析 40/40 条。设备近期样本未见 flutter 标签，分类使用构造样本验证 |
| P0 | `framework:flutter`、`framework:native`、Dart 堆栈导航和异常识别 | 样本通过。按日志行识别，未做跨行聚合或源码跳转 |
| P0 | iOS USB 真机连接器，独立配置 `idevice_id` 和 `idevicesyslog` | 模拟工具通过。校验双设备选择、启动参数、进程筛选、时间和等级解析、原始录制与筛选导出 |
| P1 | 可选 Flutter SDK 来源 | 模拟工具通过。验证移动设备 JSON、带空格路径的 Windows 批处理启动、指定设备和日志解析 |
| P1 | Windows x64 回归 | 393 项常规测试通过，9 项默认忽略。格式、全目标 Clippy 严格检查、中文字体、界面截图与模拟连接器专项通过 |

本轮系统没有可用的 iPhone 工具链或 Flutter SDK，尚未实测这两条外部命令链。HDC 在专项回归期间报告 USB Offline，依赖 Android 与鸿蒙同时在线的设备采样、双端应用及进程、并行暂停和补读三项测试未通过。Linux 和 macOS 尚未实测。下方 0.6.0 的历史指标仅适用于对应版本。

### 复现新功能验证

```sh
cargo test --locked -- flutter ios_syslog optional_connectors
cargo test --locked mobile_connector_smoke_test -- --ignored --nocapture
```

模拟测试用 rustc 将 `tests/fixtures/mobile_connector.rs` 编译到独立临时目录，运行完成后清理。真实环境的工具设置与筛选示例见 [中文说明](README_zh.md)。

## HALogcat 0.6.0 核心体验计划与验收

本轮场景是同时排查 Android 和 HarmonyOS 应用，保留原始日志，在不同设备上独立缩小范围、定位堆栈、导出结果。验收环境为 Windows x64，日期为 2026-12-14。

| 顺序 | 工作 | 验收步骤 | 结果 |
|---|---|---|---|
| 1 | 设备与应用 | 选择设备，加载包名与进程，切换设备后检查旧结果是否失效 | 通过。真机读到 Android 376 个应用和 HarmonyOS 215 个应用。离线文件与在线进程表分离 |
| 2 | Logcat 查询 | 用 `package:mine level:WARN age:5m` 缩小范围，组合进程、正则、排除条件，检查补全、跨年边界、无效输入与分页导出 | 通过。实时、文件、导出共用查询逻辑 |
| 3 | 同时采集 | 分屏运行 ADB 和 HDC，暂停左侧、等待右侧进来日志，恢复左侧，比较预览读到的字节位置与各自录制长度 | 通过。两端各解析 80 条，ADB 另有 2 行缓冲区标题。预览均读到文件末尾，录制文件相互独立 |
| 4 | 定位问题 | 在过滤结果里用 Alt+↑ / ↓ 循环查找堆栈，按 Enter 查看整行 | 通过。跳过隐藏行，定位后停止自动跟随。导航范围为当前页 |
| 5 | 设备工具 | 查看设备信息、电池、应用和进程，校验强停参数及重连时的目标 | 只读真机检查与自动化测试通过。强停及物理拔插留作人工验收 |
| 6 | 性能与布局 | 压测日志解析、匹配与预览淘汰，检查窄屏、深浅色和分屏，启动并正常关闭 Windows 程序 | 通过。指标和重现步骤见下文 |

## 如何试用

1. 将 `adb` 和 `hdc` 放入 PATH，也可以在设置文件中为各传输方式配置 `bin`。只用一个平台时仅需对应的工具。
2. 点击 **左右分屏**。只有一个标签时会自动创建另一个平台的标签。两侧分别选设备并点击 **运行**。拖动分隔线调整比例。窄窗口会切换到上下排列。
3. 点击 **选择应用**，搜索包名。用 **Ctrl+F** 聚焦，**Ctrl+空格** 补全，**Enter** 应用查询。按 **Ctrl+T** 新开标签。macOS 用 Cmd+F 和 Cmd+T。
4. 查看崩溃上下文时可先暂停，再用 `is:crash | is:stacktrace` 定位。暂停期间原始日志持续写入磁盘。关闭时会等待录制和导出收尾。

## 资源实测

| 检查 | 本机样本 | 解读 |
|---|---|---|
| Windows 原生窗口 | 单标签未采集，启动约 6 秒后，专用字节 66.6 MiB，工作集 157.5 MiB | 单次采样。工作集包含驻留的共享页，专用字节衡量私有提交量。运行时还会受字体、显卡、窗口大小和数据量影响 |
| 日志处理 | Release 构建，20 万条合成 Android 日志约 0.261 秒，约 76.8 万条/秒，10 万条命中 | 解析、组合查询与分批写入预览。未计入真机传输、磁盘录制或 GUI 绘制 |
| 缓存压力 | 压测用 8 MiB 预算，验证淘汰和再次缩容 | 默认 64 MiB 按活动录制数分配，每个至少 1 MiB。只约束预览数据估算量。已停止的标签、打开的文件等单独占用内存 |

## 自动化回归

常规测试通过 388 项，失败 0 项，默认忽略 8 项。其中 6 项专项检查另行运行通过，另外 2 项由 Windows 进程树测试作为子进程调用。格式和全目标 Clippy 严格检查通过。

在仓库根目录运行以下命令。以下真机用例需要各连接一台已授权的 Android 和 HarmonyOS 设备。双采集用例写入独立临时目录并在结束时清理。

```sh
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked connected_device_samples -- --ignored --nocapture
cargo test --locked two_live_sources -- --ignored --nocapture
cargo test --locked simultaneous_device_captures -- --ignored --nocapture
cargo test --locked system_font_provider_fills -- --ignored
cargo test --locked capture_ui_screenshots -- --ignored --test-threads=1
cargo test --locked --release measure_logcat_throughput -- --ignored --nocapture
```

本地交付使用 Rust 1.97 和 Release 优化，构建时设置 `CARGO_PROFILE_RELEASE_LTO=false`、`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`。保留仓库的正式发布配置。界面截图采用示例数据，未打包设备日志。

## 限制与待验收项

- `package:mine` 绑定当前标签手动选择的应用。重启或换设备后需要重新选择。实时进程表约每 5 秒更新一次，短命进程、PID 复用、权限限制都会影响归属。单独抽查进程映射时，两端分别有 79 和 47 条记录能匹配进程名。遇到遗漏可去掉包名条件，按 PID、Tag 或消息检索。
- `age:` 根据电脑本地时间判断，设备时间偏差会影响结果。滚动时间窗口重算时选中行会清空，可先暂停再复制或定位。
- 自动重连默认关闭。重连前检查原设备序列号，重新采集会新建文件，可能包含设备缓冲区里的重复日志。尚未实测拔插。强停需要二次确认，本轮未在真机执行。
- Linux 和 macOS 共用同一套源代码。本轮未在这两个平台构建或运行。后续验收还需覆盖长时间双设备采集、内存峰值以及 IDE 源码跳转等差异。
