# HALogcat

[![CI](https://github.com/sophimp/HALogcat/actions/workflows/ci.yml/badge.svg)](https://github.com/sophimp/HALogcat/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**简体中文** · [English](README_en.md)

HALogcat 是一款用 Rust 和 egui 开发的轻量级桌面日志查看器。无需启动 IDE，就能在 Windows、Linux 和 macOS 上查看 Android、鸿蒙、iOS 和 Flutter 日志，也能直接打开大型日志文件。

- **实时对照**　通过 ADB 或 HDC 连接设备，用分屏同时查看 Android Logcat 和鸿蒙 HiLog。两端都支持无线调试。
- **定位问题**　选中应用后，输入 `package:mine level:WARN age:5m`，查看该应用最近 5 分钟的警告和错误。
- **分享结果**　给关键日志加书签，导出筛选结果。暂停预览时，后台仍会继续录制。

[快速上手](#快速上手) · [无线调试](#android-和鸿蒙无线调试) · [Flutter 与 iOS](#flutter-与-ios) · [从源码构建](#构建)

本项目基于 [LogFilter](https://github.com/laomou/LogFilter) 开发，沿用 Apache-2.0 许可。HALogcat 独立保存配置和录制文件。

## Windows x64 便携版

请完整解压到可写目录，保留 `portable.flag`，双击 `HALogcat.exe`。完整版从同目录的 `tools/adb` 和 `tools/hdc` 加载工具。Lite 版不带设备工具，使用已安装的工具或手动指定路径。两版均静态链接应用的 MSVC 运行库。连接真机仍需要电脑已安装适用的 USB 驱动，手机已授权。

HALogcat 配置位于 `data/config`，原始日志位于 `data/logs`。ADB 和 HDC 自己的服务及授权仍由系统用户环境管理。分享时使用原始 ZIP，避免泄露个人设置或日志。对外分发含 SDK 二进制的版本前需确认相应许可，工具附带的 NOTICE 文件位于各自目录。

### 重新打包

在 Windows 上安装 Rust MSVC 和 Visual Studio C++ 构建工具，在仓库根目录执行以下任一命令。默认从 PATH 查找 adb 和 hdc。可传入包含配套 DLL 与 NOTICE.txt 的原始 SDK 工具目录。

```powershell
.\scripts\package-portable.ps1
.\scripts\package-portable.ps1 -AdbPath 'D:\Android\sdk\platform-tools' -HdcPath 'D:\harmony-os\sdk\default\openharmony\toolchains'
.\scripts\package-portable.ps1 -NoTools
```

输出在 `target/dist`，含 ZIP 和 SHA-256 校验文件。iOS 和 Flutter SDK 工具需另行安装。

## 快速上手

1. 只安装所需的工具。将可执行文件加入 PATH，或在配置文件中填写路径。Android 使用 `adb`，HarmonyOS 使用 `hdc`，iOS 和 Flutter 见下表。
2. 在平台下拉框中选择日志来源、设备和命令，点击 **运行**。同一标签内切平台前先停止采集。用 **Ctrl+T** 新开标签，或点击 **左右分屏**。只有一个标签时，Android 分屏默认新开 HarmonyOS，其他平台默认新开 Android。各标签独立运行、暂停、筛选和录制。
3. 在 Android 和 HarmonyOS 上点击 **选择应用**，搜索包名或 Bundle。选择后自动加上 `package:mine`，保留已应用的其他查询。选择 **全部应用** 可移除自动添加的条件。**设备工具** 可查设备信息、电池、进程和应用详情。强停应用需再次确认。
4. 用 **Ctrl+F** 聚焦查询栏，**Ctrl+空格** 展开补全，点击建议填入末尾，再按 **Enter** 应用。macOS 用 **Cmd+T** 和 **Cmd+F**。点击 **?** 试用示例，星号收藏。本机保存最近 20 条有效查询。无效输入保留上次筛选。
5. **暂停** 只冻结预览，后台继续录制。**恢复** 会补读暂停期间的日志。**停止** 结束录制。可选的 **自动重连** 会检查原设备是否重新上线，重启采集时创建新文件，设备缓存中的旧日志可能重复。
6. **Alt+↑ / ↓** 在当前页已筛选结果中循环定位堆栈帧。选中一行后按 **Enter** 查看完整行。点击分屏中的目标区域可切换快捷键作用范围。

| 查询 | 用途 |
| --- | --- |
| `package:mine level:WARN age:5m` | 所选应用在最近 5 分钟的警告及更高级别日志 |
| `package=:com.example process:worker` | 按完整包名和进程名片段筛选 |
| `bundle:example age:30s` | 查看最近 30 秒的鸿蒙应用日志 |
| `(tag:OkHttp \| tag:Network) & level:WARN` | 两个标签之一，且达到警告及以上级别 |
| `pid:1024 tid:2048 -message:heartbeat` | 指定进程和线程，排除心跳 |
| `domain:A06666 tag=:Demo` | 按鸿蒙 Domain 和完整标签筛选 |
| `message~:"timeout\|网络异常"` | 正则匹配消息 |
| `is:crash \| is:stacktrace` | 按常见崩溃和堆栈特征逐行匹配 |

查询也支持 `line:`、`uid:` 和直接搜索消息。默认忽略大小写。空格表示同时满足，同一字段重复的正向条件任选其一。显式 `&` 优先于 `|`。含空格、括号或逻辑符的值请用双引号包裹。查询、下方文本过滤和列过滤同时生效，支持实时预览、大文件分页和导出。

- `package:mine` 指当前标签手动选择的应用，换设备或重启后需要重新选择。优先使用日志自带字段，实时采集还会约每 5 秒读取进程表，按 PID 推断应用名。短命进程、PID 复用和设备权限可能影响结果。离线文件不会套用在线设备的进程表。
- `age:` 接受正整数和 `s`、`m`、`h`、`d`。使用电脑本地时间，运行时约每秒更新，暂停或离线时使用查询快照。设备与电脑的时区和时钟应一致。
- 实时预览默认预算 64 MiB，按活动录制数均分，每个至少 1 MiB。已停止的标签、文件视图、字体和图形资源另占内存。详细测试条件见[计划与验收表](PLAN.md)。

## Android 和鸿蒙无线调试

电脑与手机连接同一可信局域网。先停止当前标签的采集，再操作设备栏的 **Wi-Fi**。连接成功后工具会核对在线设备并选中无线目标，点击 **运行** 即可看日志。支持 IPv4 地址。

| 场景 | 操作 |
|---|---|
| USB 转 Wi-Fi | 插线并授权，在设备列表中选中目标，点 **USB → Wi-Fi**。只有一台已授权 USB 设备时可直接点按钮。出现“无线设备已在线”后再拔线 |
| Android 11 及以上，首次无线配对 | 开发者选项 → 无线调试 → 使用配对码配对设备。在下方填配对弹窗的 `IP:配对端口` 和六位码，点 **配对并连接**。上方连接地址可留空，工具会尝试用 mDNS 发现同一 IP 的连接服务 |
| Android 已配对或已开启 TCP | 在上方填无线调试主页的 `IP:连接端口`，点 **连接**。也可点 **发现设备** 选择对应服务。网络屏蔽 mDNS 时请手动填写 |
| 鸿蒙无线调试 | 在开发者选项开启无线调试，输入手机显示的 `IP:端口`，点 **连接**，按手机提示授权。HDC 使用 `tconn`，无需输入 Android 配对码 |
| 断开 | 在 **Wi-Fi** 窗口选中无线设备，点 **断开无线连接**。只断开指定目标，其他使用该连接的标签也会受影响 |

Android 配对端口和连接端口不同，配对码通过标准输入传递，不保存到设置。USB 转无线会尝试读取 WLAN 地址，Android 优先使用已启用的 TLS 端口，否则调用 `adb tcpip 5555`。鸿蒙调用 `hdc tmode port 8710`。部分系统限制切换模式或读取地址，可改用手机无线调试页。

旧版 TCP 模式会开放调试端口并可能重启设备调试服务。仅在可信网络使用，断开连接不会关闭监听。结束后在设备端关闭无线调试。使用旧版 TCP 时可在仍连接时按设备支持情况执行 `adb -s <IP:端口> usb` 或 `hdc -t <IP:端口> tmode port close`。

参考 [Android 无线调试](https://developer.android.com/tools/adb#wireless) 和 [华为 HDC 指南](https://developer.huawei.com/consumer/cn/doc/HarmonyOS-Guides/hdc/)。

## Flutter 与 iOS

| 使用场景 | 操作 | 需要的工具 |
|---|---|---|
| Android 上的 Flutter 应用 | 选 **Android** 和 `logcat -v threadtime`，点击 **运行**，在工具栏切到 **Flutter** | 只需 ADB |
| iPhone 真机 | 选 **iOS**，选择设备，点击 **运行**。用 **全部进程** 搜索应用进程，也可切换到 **Flutter** | [libimobiledevice](https://github.com/libimobiledevice/libimobiledevice) 的 `idevice_id` 和 `idevicesyslog` |
| 已安装 Flutter SDK，希望查看其命令行输出 | 选 **Flutter SDK**，选择 SDK 已识别的 Android 或 iOS 设备，点击 **运行** | [Flutter CLI](https://docs.flutter.dev/reference/flutter-cli) 及对应平台工具链 |

**全部 / Native / Flutter** 在现有日志流上按标签和消息特征分类。切换时保持录制，原始文件保留采集命令输出的全部日志。Native 显示未识别为 Flutter 的行。插件自定义标签、没有前缀的续行等可能归类不准。查询和模式同时生效，排查漏行时切回 **全部**。

- `framework:flutter & (is:crash | is:stacktrace)` 可定位未处理异常、Flutter 错误标题和 Dart 堆栈帧。按 **Alt+↑ / ↓** 跳转。
- `package:mine framework:flutter` 匹配 Android 所选应用的 Flutter 日志。
- `process=:Runner level:WARN` 筛选 iOS 指定进程。进程列表来自预览最近 10,000 行，`Runner` 仅为示例。iOS 进程名可能重名，可用 `pid:` 进一步筛选。iOS 不提供应用列表或 `package:mine` 绑定。
- Flutter SDK 来源按需调用 `flutter devices --machine` 和 `flutter -d <ID> logs`，只列出移动设备。无时间、PID、等级的原始行无法按缺失字段精确查询。仅使用 ADB 或 iOS 真机工具时无需安装 SDK。

**iPhone 连接检查**　通过 USB 连接，解锁并信任电脑。先在终端验证 `idevice_id -l` 能列出 UDID，再验证 `idevicesyslog -u <UDID> --no-colors -x`。Windows 还需可用的 Apple 移动设备驱动。日志可见性受 iOS 版本、隐私保护和工具版本影响。多设备时必须选定目标。当前 iOS 来源针对 USB 真机，不包含模拟器专用连接器。

工具未放入 PATH 时，退出程序并修改配置文件**已有**的 `[transport.ios]` 中的 `bin` 和 `list_bin`，分别指定 `idevicesyslog` 和 `idevice_id` 完整路径。`[transport.flutter]` 的 `bin` 可指向 Windows 的 `flutter.bat`。其余字段保留默认值，参见 [config.default.toml](config.default.toml)。

## 功能特性

- 打开本地日志文件，支持拖放和最近文件历史。
- 大型 UTF-8 日志根据预计内存自动切换到稀疏磁盘索引和按 RAM 自适应的分页浏览，
  无需把完整文件载入内存。
- 通过可配置的传输方式流式获取设备日志，支持选择平台、设备和命令预设。
- 设备原始输出自动录制到磁盘，界面只保留有容量限制的预览缓存。
- 解析常见 Android logcat 格式（`threadtime`、`time`、`brief`、内核）、HarmonyOS `hilog`，以及通过命名捕获正则定义的自定义格式。
- 按日志级别、PID、TID、标签、消息文本、书签和错误进行过滤。
- 独立于过滤条件的高亮关键词标记。
- 双击行切换书签，通过右侧指示器快速导航。
- 将当前过滤结果保存为带时间戳的文本文件。
- 自定义可见列、字体大小、表格字体、界面语言、颜色、编码、平台、命令和设备传输方式。
- 支持英文和中文界面。

## 设备录制与文件导出

每次运行或重启采集都会在用户数据目录下的 `logs/` 中创建新的时间戳 `.log` 文件
（例如 Linux 的 `~/.local/share/halogcat/logs`、Windows 的
`%LOCALAPPDATA%\halogcat\logs`）。
这是持久文件，不是临时文件；清空预览和退出程序都不会删除它。GUI 同时显示
`logs` 目录和当前文件的完整路径。

原始 stdout 字节先写入磁盘，预览再从文件读取。过滤和绘制不会阻塞录制线程。
暂停只冻结预览，设备数据继续写入磁盘。恢复后按顺序读取积压日志。
Clear 从当前录制位置重新开始预览，完整录制文件保持不变。缓存到达
预算后淘汰较早的预览行及其内存书签；预览落后时，积压保留在磁盘并显示积压大小。
超过 1 MiB 的单行仅从预览中略去并显示计数，原始录制仍保留完整内容。

“文件”菜单提供 **导出过滤结果**：按当前过滤条件快照扫描全部录制历史，包含已经
淘汰的预览行。匹配行按原始字节复制，保留原有换行符、无效 UTF-8 字节，以及首行
匹配时的 BOM。原始单行超过 64 MiB 会报告导出失败，原始 `.log` 文件仍保持完整。
书签只存在于当前预览中，因此“仅书签”模式导出当前缓存里的书签行，输出解码后的
UTF-8 文本并使用 LF 换行。本地文件的导出同样区分模式：分页模式保留匹配行的原始
字节，内存模式输出解码后的 UTF-8 文本并使用 LF 换行。Ctrl/Cmd+S 使用相同逻辑。

导出在后台使用有限缓冲区完成，后续追加日志或修改过滤条件不会改变本次快照。
磁盘写入、flush 或同步失败会停止录制并显示错误，已写入的部分文件会保留。
Stop 在后台完成收尾，正常退出会等待录制文件同步完成。写入过程中周期同步，
突然断电仍可能丢失尚未同步的数据；磁盘容量和写入速度也有上限。

默认至少保留 1 GiB 磁盘空间；达到该条件会停止采集并报错，已有文件保持不变。
HALogcat 不会静默删除或覆盖历史录制文件。

也可以在配置文件中设置：

```toml
[recording]
cache_mib = 64 # 默认实时预览预算为 64 MiB，设为 0 自动计算
min_free_mib = 1024
```

此预算仅用于实时预览，进程还需字体、渲染和索引等内存。设为 0 时，自动缓存预算取现有日志内存预算的五分之一（能查询可用内存的平台上约为可用内存
的 10%），自动模式最高 2 GiB；手动设置仍受总日志内存预算限制。

## 构建

安装最新的 Rust 工具链，然后运行：

```sh
cargo build
```

构建优化的发布版本：

```sh
cargo build --release
```

可执行文件位于 `target/release/` 目录下。

## 运行

启动应用：

```sh
cargo run
```

启动时直接打开日志文件：

```sh
cargo run -- 路径/到/日志.txt
```

你也可以通过文件菜单打开文件，或将文件拖放到窗口上。

### 大文件分页浏览

小于 256 MiB 的文件正常完整加载。256 MiB～4 GiB 的文件会抽样文件开头和结尾各 256 KiB，
根据原始字节、预计行数、每行结构／索引开销和 25% 安全余量估算完整解析内存；
行数估算采用抽样区域中较小的平均行长，使判定更偏向分页，但这仍是启发式估算，
并不能保证每次内存加载都能放得下。预计成本超过日志内存预算的 60% 时进入分页。
达到 4 GiB 的文件强制分页。

分页模式在后台扫描文件，为每页保存一个字节偏移检查点。解析行的内存预算为
日志内存预算的一半，限制在 32 MiB～8 GiB。抽样会选出 20,000～5,000,000 行的
每页行数上限；每页同时受字节预算约束，计入无效 UTF-8 的替换膨胀及行和索引开销。
长行会让页面容纳的行数减少，后续行仍可连续翻页查看。索引内存随页数增长，
无需为每行保存偏移。页面逐步可用，跳转通过检查点定位原始行号。
切换页面或过滤条件会取消旧读取，同一文件每次只进行一个页面读取，
读取期间保留当前显示页。

查找、排除、级别、PID、TID 和标签过滤会在后台扫描完整文件，并建立独立的稀疏
匹配索引。过滤后的页面保留原始文件行号。没有启用全局过滤时，跳转使用原始行号。
过滤导出会按当前过滤条件快照流式扫描完整文件。书签按原始行号保留，翻页不会丢失；
“仅书签”导出包含当前文件所有页的书签，并同时应用其他过滤条件。重新打开或清空文件会清除书签。
列选择器计数和书签标记只描述当前页；选择某个列值后，该值仍会作为全文件过滤条件。

分页模式目前仅支持 UTF-8。文件按快照处理；索引后文件发生变化时需要重新打开。
翻页和导出均会在读取前后校验打开时的快照；导出失败会移除不完整的输出文件。
源文件单行超过 64 MiB 或页面内存预算时会明确报错。预算约束的是解析数据的估算
内存，界面渲染、索引和有界读写缓冲区还会占用额外内存。

## 设备流式日志

HALogcat 通过所选平台配置的传输方式执行命令。内置默认值包含 Android logcat
预设（threadtime、time、radio、events、brief、内核）和 HarmonyOS hilog 预设。
如果可执行文件不在 `PATH` 中，可在对应的 `[transport.NAME]` 表中设置 `bin`。
在 Windows 上，应用还会为内置 adb 连接器（`bin = "adb"`）检查默认 Android Studio SDK 路径。

## HarmonyOS 日志兼容性

内置 HDC 命令显式包含 `shell`，因为命令需要在设备上执行。`hilog` 与
`hilogcat` 是可分别选择的预设；生产环境严格按配置执行命令，不会自动回退或
改写 shell。两个域预设按子系统过滤：`0x2F00`（Security，系统安全）与
`0x2D00`（DFX，调测框架），名称取自 OpenHarmony hilog 官方域表。

默认流式预设刻意不带 `-r`：按官方 hilog 源码，`-r` 会清空设备日志缓冲区并退出，
等于把正在采集的日志删掉。修复前保存的配置会在加载时自动迁移到安全等价命令。

内置 hdc 传输会将 **stdout** 中的 `[Fail] …` 行识别为协议错误：不写入任何数据，
并报告失败，而不是当成普通的“会话结束”。

## 过滤功能

主要的查找、排除和高亮输入框支持以 `|` 分隔的多个关键词。匹配时忽略大小写。

- **查找**：保留消息中包含任一关键词的行。
- **排除**：排除消息中包含任一关键词的行。
- **高亮**：在视觉上标记匹配的文本，不影响过滤结果集。
- 级别、PID、线程和标签的列头可以打开选择器面板，进行基于值的过滤。
- 按住 Alt 点击标签单元格可以仅显示该标签；按住 Alt 右键点击标签单元格可以排除该标签。

## 配置

配置文件保存在平台对应的配置目录中：

- **Linux**：`~/.config/halogcat/config.toml`
- **Windows**：`%APPDATA%/halogcat/config/config.toml`
- **macOS**：`~/Library/Application Support/halogcat/config.toml`

自定义字体可以放入配置目录下的 `fonts` 子目录。应用在启动时加载 `.ttf`、`.otf`、`.ttc` 和 `.otc` 文件，并在 格式 > 字体 菜单中列出。

### 平台、命令与传输

完整默认值见仓库根目录的 [config.default.toml](config.default.toml)，程序将它作为内置默认规则来源。
首次使用可将它复制到上述配置目录并命名为 `config.toml`；已有配置只合并或编辑相关段，勿覆盖其他设置。
**退出程序后编辑，重启生效**：没有实时重载，运行中的自动保存可能覆盖外部修改。

平台与连接器都由配置描述。新增设备生态通常只需修改配置：`[transport.NAME]` 说明如何枚举设备和
启动命令，`[platform.NAME]` 拥有一个或多个命令。每个命令独立配置 `cmd`、`columns` 和有序
`patterns`。以下缩减示例新增 AOS 连接器和日志格式（不要重复声明已有段）：

```toml
[transport.aos]
bin = "aos"
args = []
list_args = ["devices"]
device_flag = "-s"
list_format = "table"
stdout_error_prefixes = []
list_ignore_prefixes = []

[platform.aos]
name = "AOS"
transport = "aos"

[[platform.aos.commands]]
cmd = "log --format=json"
columns = ["host", "level", "message"]
patterns = [
    '^(?P<host>\S+) (?P<level>INFO|WARN|ERROR) (?P<message>.*)$',
]
```

- `transport.bin` 是可执行文件。固定参数 `transport.args` 放在设备选择器之前；`list_args`
  用于枚举设备，`device_flag` 放在所选设备序列号之前。`list_format` 为 `table`（adb 等
  序列号/状态表）、`lines`（每行一个设备 ID）或 `flutter`（SDK 设备 JSON）。可选 `list_bin` 独立执行设备枚举，只接收 `list_args`。`stdout_error_prefixes` 与
  `list_ignore_prefixes` 处理连接器特有的状态行。
- `platform.name` 是显示名称，`platform.transport` 引用一个传输键。命令字符串按 shell 引号
  规则拆成参数，但不通过 shell 执行，因此不要重复写传输可执行文件。默认 HDC 命令显式包含
  `shell`，因为它们要在设备上执行。
- `columns` 指定列名和显示顺序。`(?P<host>...)` 等命名捕获填入同名列；未捕获的列留空。
  标准名称是 `date`、`time`、`pid`、`tid`、`uid`、`level`、`tag`、`message`；
  也接受旧名 `lv`/`msg`。列名使用 ASCII 字母、数字和下划线，不能以数字开头，不能重复；
  `line` 和 `bookmark` 由查看器保留。
- `patterns` 按数组顺序匹配，第一条成功即停止；一行一条正则。都不匹配时保留整行原文作为消息。
  `level` 识别 `I/INFO`、`W/WARN`、`E/ERROR` 等常见缩写和名称，以及数字 syslog 优先级。
  查找/排除使用 `message`；现有 PID/TID/标签过滤保留。其他自定义字段支持显示和复制，
  暂不增加通用字段过滤器。
- 工具栏始终选择一个具体平台和命令，只使用该命令的正则和列；连接器由
  `platform.transport` 决定。不存在跨平台的自动格式回退。保存的平台缺失或不存在时，
  默认回退到 Android；没有 Android 时使用第一个配置的平台。打开本地文件使用所选解析器，
  不执行命令，也不连接设备。
- 切换平台或命令会重新读取本地文件或重新播放录制预览，重置行选择、书签和列值过滤；
  不会重启设备采集，也不会修改录制文件。分页和录制导出保留本次解析规则快照。
- 正则或列配置错误会在工具栏显示具体平台和原因，不会静默删除配置中的规则。
- 旧版顶层平台表不再迁移，请改用 `[platform.NAME]`。`device.adb_commands`/
  `device.hdc_commands` 与 `adb_path`/`hdc_path` 仍会在加载时迁移，保存时改写为新结构。
  缺失的内置项会自动补齐，不覆盖已编辑的命令或正则。

## 开发

运行测试套件：

```sh
cargo test
```

检查代码格式：

```sh
cargo fmt --check
```

使用 `RUST_LOG` 环境变量启用追踪日志，例如：

```sh
RUST_LOG=halogcat=debug cargo run
```

## 许可协议

Apache-2.0，详见 [LICENSE](LICENSE)。
