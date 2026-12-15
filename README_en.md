# HALogcat

[![CI](https://github.com/sophimp/HALogcat/actions/workflows/ci.yml/badge.svg)](https://github.com/sophimp/HALogcat/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

[简体中文](README.md) · **English**

HALogcat is a lightweight desktop log viewer built with Rust and egui for Windows, Linux and macOS. Stream Android, HarmonyOS, iOS and Flutter logs or open large log files without starting an IDE.

- **Compare live streams.** Connect devices over USB or Wi-Fi using ADB or HDC. View Android Logcat and HarmonyOS HiLog side by side.
- **Find issues.** Select an app and enter `package:mine level:WARN age:5m` to see its warnings and errors from the last five minutes.
- **Share findings.** Bookmark key lines and export filtered results. Recording continues while the preview is paused.

[Quick start](#quick-start) · [Wireless debugging](#wireless-debugging) · [Flutter and iOS](#flutter-and-ios) · [Build from source](#build)

Based on [LogFilter](https://github.com/laomou/LogFilter) under Apache-2.0. HALogcat stores settings and recordings in its own directories.

## Portable Windows x64 packages

Extract the entire ZIP to a writable folder. Keep `portable.flag` beside the EXE. Configuration and recordings live under `data/config` and `data/logs`. Share the clean ZIP, never your used data folder. The full package includes ADB and HDC and their notices. Check distribution rights before sharing SDK binaries. USB drivers and device authorization are still required.

Build with Rust MSVC and Visual Studio C++ tools using `.\scripts\package-portable.ps1`. Supply `-AdbPath` and `-HdcPath` to override PATH discovery, or use `-NoTools` for Lite. ZIP files and SHA-256 checksums are written to `target/dist`.

## Quick start

Select a source from the platform menu, a connected device and a command, then click **Run**. Make sure the selected tool is on PATH or set its connector's `bin`. Stop capture before switching platforms. Each platform remembers its device and command. Use **Ctrl+T** (macOS **Cmd+T**) or split the view to run independent captures side by side. Splitting Android opens HarmonyOS by default. Other sources open Android in the second pane. Pause freezes the preview while recording continues. Optional reconnect checks the original serial and starts a new recording, which may repeat buffered lines.

On Android and HarmonyOS, choose an app to add `package:mine` to the active query. Device tools include device information, battery, process list, app details and force-stop with confirmation. Use **Alt+Up/Down** to cycle through stack frames on the filtered page and **Enter** on a selected row for details.

Focus the query bar with **Ctrl+F** or **Cmd+F** and use **Ctrl+Space** for suggestions at the end of the query. Apply with **Enter**. Use **?** for examples, the star for favorites and History for the last 20 queries. Invalid input keeps the previous filter active. Queries combine with column and text filters in live views, paged files and exports.

```text
package:mine level:WARN age:5m
package=:com.example process:worker
bundle:example age:30s
(tag:OkHttp | tag:Network) & level:WARN
pid:1024 tid:2048 -message:heartbeat
domain:A06666 tag=:Demo
message~:"timeout|failed"
is:crash | is:stacktrace
```

Query text is case-insensitive. Use `line:` for raw lines, `uid:` for user IDs, or plain words for messages. Repeated positive keys are alternatives within a whitespace group. Use `&` for AND and `|` for OR. Quote values containing spaces, operators or parentheses. Crash and stack trace detection uses line patterns.

- `package:mine` refers to the app selected in this tab. Reselect it after switching devices or restarting. Live capture supplements log fields with a process snapshot about every five seconds. Short-lived processes, PID reuse and missing permissions can affect matches. Offline files never use a connected device's PID map.
- `age:` uses the host local clock and accepts positive integers with `s`, `m`, `h` or `d`. The time window advances roughly every second during live preview. Paused and offline views use a snapshot.
- Active recordings share the default 64 MiB preview budget with a minimum of 1 MiB each. Stopped tabs, file views, fonts and graphics resources consume additional memory. See [validation notes in Chinese](PLAN.md).

## Wireless debugging

Stop capture in the current tab and use a trusted LAN. With USB debugging authorized, select the device and click **USB → Wi-Fi**. Wait for the verified online target before unplugging, then click **Run**. Android reuses the TLS port when detected or starts TCP on 5555. HarmonyOS uses `tmode port 8710`. Changing mode can restart the device debugging service.

- **Android 11+** — Under **Wi-Fi**, enter the pairing dialog’s IPv4 address and port plus the six-digit code. The connection port on the main wireless debugging screen is different. Enter that address above or leave it blank for mDNS discovery. The PIN goes to ADB via standard input.
- **HarmonyOS** — Enable wireless debugging on the device and enter the displayed IP and port. Accept authorization on the phone when prompted.
- **Connect** uses a specified IPv4 address and port. **Disconnect** affects only the selected network target, including other clients using that connection. It does not close the device’s listening port. Disable wireless debugging when done.

## Flutter and iOS

- **Android** with `logcat -v threadtime` uses ADB alone. Choose **Flutter** in the toolbar to filter the running capture without restarting it. **Native** shows rows that do not match the Flutter heuristics. **All** restores the original view. The active mode combines with queries and filtered exports. Recordings keep the full connector output.
- **iOS** uses [libimobiledevice](https://github.com/libimobiledevice/libimobiledevice). Connect an unlocked, trusted iPhone via USB. Verify `idevice_id -l` and `idevicesyslog -u <UDID> --no-colors -x`. On Windows, check Apple mobile device drivers. If the tools are outside PATH, edit the existing `[transport.ios]` section in your config, setting `bin` to idevicesyslog and `list_bin` to idevice_id. See [defaults](config.default.toml). iOS privacy settings, OS and tool versions can limit visibility. This source targets physical devices.
- **Flutter SDK** is optional. Only this source calls [Flutter CLI](https://docs.flutter.dev/reference/flutter-cli) via `flutter devices --machine` and `flutter -d <ID> logs`. Select an Android or iOS device supported by the installed SDK and host. On Windows, `[transport.flutter].bin` can point to flutter.bat. SDK output may lack timestamps and PIDs.

Use `package:mine framework:flutter` on Android. For iOS, use `process=:Runner` or `pid:123`. The process list uses the latest 10,000 preview rows, and iOS has no app binding for `package:mine`. Use `framework:flutter & (is:crash | is:stacktrace)` to find Flutter errors and Dart frames. Tag and message detection can miss custom plugin tags and unprefixed continuation lines.

## Features

- Open local log files, including drag-and-drop and recent-file history.
- Browse large UTF-8 logs with an estimated-memory switch, a sparse disk index,
  and RAM-adaptive pages, without loading the complete file into memory.
- Stream logs from a device through configurable transports, with selectable platforms, devices, and per-command parsing rules.
- Automatically record original device output to disk, with a bounded live preview cache.
- Parse common Android logcat formats (`threadtime`, `time`, `brief`, kernel), HarmonyOS `hilog`, and custom formats defined by named-capture regexes.
- Filter by log level, PID, TID, tag, message text, bookmarks, and errors.
- Highlight matching words separately from filtering.
- Toggle bookmarks by double-clicking rows and navigate via the right-side indicator.
- Save the currently filtered result to a timestamped text file.
- Customize visible columns, font size, table font, language, colors, encoding, platforms, commands, and device transports.
- Supports English and Chinese UI text.

## Device recording and exports

Each Run/Restart creates a persistent, timestamped `.log` file in `logs/` under
the app's per-user data directory (for example `~/.local/share/halogcat/logs` on
Linux, `%LOCALAPPDATA%\halogcat\logs` on Windows). Files are not temporary and
are not deleted on Clear or application exit. The GUI shows both the directory
and current full file path.

The reader writes original stdout bytes to disk before the preview reads them.
Rendering and filtering do not hold up the writer. Pause freezes the preview while recording continues.
Resume catches up from disk in order.
Clear starts the preview at the current recording position and preserves the
entire file.
Older preview rows (and their in-memory bookmarks) are evicted at the cache budget.
The disk backlog is displayed when the preview is behind. Lines larger than 1 MiB
are retained in the raw file but omitted from the preview with a visible count.

The File menu provides **Export filtered results**, which scans the full recorded
snapshot using the current filter settings, including rows evicted from the preview.
Matching rows are copied byte for byte, preserving their original line endings,
invalid UTF-8 bytes and any BOM in the first row if it matches. Individual raw
lines over 64 MiB cause a reported export error; the original `.log` remains intact.
Bookmarks exist only in the current preview, so bookmarks-only mode exports the
cached bookmarked rows as decoded UTF-8 text with LF line endings. Local-file
exports likewise preserve original bytes in paged mode, but export decoded UTF-8
text with LF line endings in in-memory mode. Ctrl/Cmd+S invokes the same export
behavior.

Exports run in the background with bounded buffers. A filter change or continued
recording does not alter an export's snapshot. Write, flush and sync failures stop
the recording and report the error; a partially written file is retained. Stop
finalizes in the background, and normal window close waits for final synchronization.
Periodic synchronization occurs during writes; sudden power loss can still lose
data not yet synchronized. Disk capacity and write throughput remain finite.

Capture keeps a 1 GiB free-space reserve on the disk by default and uses a
64 MiB live preview budget by default. When the reserve is reached, capture stops
with an error and existing files remain intact. HALogcat does not silently
delete or overwrite old recordings.

Optional configuration:

```toml
[recording]
cache_mib = 64 # live preview only. Set to 0 for automatic sizing.
min_free_mib = 1024
```

The automatic cache budget is one fifth of the existing log-memory budget
(roughly 10% of available RAM where the platform reports it), capped at 2 GiB.
An explicit cache setting is constrained by the total log-memory budget.

## Build

Install a recent Rust toolchain, then run:

```sh
cargo build
```

For an optimized binary:

```sh
cargo build --release
```

The release executable is written under `target/release/`.

## Run

Start the application:

```sh
cargo run
```

Open a log file at startup:

```sh
cargo run -- path/to/log.txt
```

You can also open files from the File menu or drop a file onto the window.

### Large-file paging

Files under 256 MiB load normally. From 256 MiB to 4 GiB, HALogcat samples the
first and last 256 KiB and estimates full parsed memory from raw bytes, row count,
per-row structure/index overhead, and a 25% safety margin. The row-count estimate
uses the smaller average line length from the sampled regions, which biases the
decision toward paging but remains a heuristic, not a guarantee that every
in-memory load will fit. It enters paging when the estimate exceeds 60% of the
log-memory budget. Files at least 4 GiB always page.

Paged mode scans the file in the background and stores a byte-offset checkpoint
for each page. The parsed-row budget is half of the log-memory budget, clamped
to 32 MiB–8 GiB. Sampling selects a row cap of 20,000–5,000,000, but each page
also obeys a conservative byte budget, including invalid UTF-8 expansion and
row/index overhead. Long rows therefore produce smaller pages without skipping
source lines. Index memory grows with page count, not individual row count.
Pages become available progressively; Goto locates the page by its source-line
checkpoint. Superseded reads are cancelled, and only one page read per file
allocates at a time, alongside the currently displayed page.

Find, remove, level, PID, TID, and tag filters scan the complete file in the
background and build a separate sparse match index. Filtered pages preserve the
original source line numbers. Goto uses the source line number when no global
filter is active. Filtered export streams the complete file with a snapshot of
the current filters. Bookmarks are kept by source line across page changes;
bookmarks-only export includes bookmarked rows from every page and applies the
other filters too. Reopening or clearing the file resets bookmarks.
Column-picker counts and bookmark markers describe the loaded page; selecting a
column value still applies that value as a global disk filter.

Paged mode currently supports UTF-8. Files are treated as a snapshot: if they
change while indexed, reopen them. Page reads and exports validate the original
snapshot before and after reading; failed exports remove their partial output.
Source lines larger than 64 MiB, or too large for the page budget, produce an
explicit error. The budget estimates parsed data rather than total process RSS;
rendering, indexing, and bounded I/O buffers also use memory.

## Device streaming

HALogcat executes the selected platform command through its configured transport.
Bundled defaults include Android logcat presets (threadtime, time, radio, events,
brief, and kernel) and HarmonyOS hilog presets. If an executable is not on
`PATH`, set `bin` in the matching `[transport.NAME]` table. On Windows, the app
also checks the default Android Studio SDK location for the bundled adb connector
(`bin = "adb"`).

## HarmonyOS log compatibility

Bundled HDC commands include `shell` explicitly because the command runs on the
device. `hilog` and `hilogcat` are separate selectable presets; production
executes commands exactly as configured, without automatic fallback or shell
rewriting. The two domain presets filter by subsystem: `0x2F00` (Security) and
`0x2D00` (DFX), named after the OpenHarmony hilog domain table.

The default streaming presets deliberately do not use `-r`: per the official
hilog source, `-r` clears the device log buffer and exits, which would wipe the
very log being captured. Configs saved before the fix are migrated to safe
equivalents on load.

The bundled hdc transport treats `[Fail] …` lines on *stdout* as protocol
failures, records nothing, and reports the failure instead of an ordinary
"session ended".

## Filtering

The main Find, Remove, and Highlight fields accept `|` separated terms. Matching is case-insensitive.

- Find: keep rows whose message contains any term.
- Remove: exclude rows whose message contains any term.
- Highlight: visually mark matching text without changing the filtered row set.
- Column headers for level, PID, thread, and tag can open picker panels for value-based filtering.
- Alt-click a tag cell to show only that tag; Alt-right-click a tag cell to exclude it.

## Configuration

Configuration is stored using the platform config directory:

- Linux: `~/.config/halogcat/config.toml`
- Windows: `%APPDATA%/halogcat/config/config.toml`
- macOS: `~/Library/Application Support/halogcat/config.toml`

Custom fonts can be dropped into the `fonts` subdirectory under the same config directory. The app loads `.ttf`, `.otf`, `.ttc`, and `.otc` files at startup and exposes them in the Format > Font menu.

### Platforms, commands, and transports

The complete defaults are in [config.default.toml](config.default.toml) at the repository root;
the application embeds this file as its default rule source. For a new setup, copy it
to the config directory above as `config.toml`. For an existing setup, merge or edit
only the relevant sections rather than replacing your other settings. **Exit before
editing, then restart**: there is no live reload, and autosave may overwrite external
edits while the app is running.

Platforms and connectors are both data. Adding another device ecosystem normally
requires only configuration changes: a `[transport.NAME]` table describes how to enumerate
and launch devices, and a `[platform.NAME]` table owns one or more commands. Each command
has its own `cmd`, `columns`, and ordered `patterns`.

This abbreviated example adds an AOS connector and log format; do not declare an
existing section twice:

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

- `transport.bin` is the executable. Fixed `transport.args` are inserted before the device
  selector; `list_args` enumerates devices, and `device_flag` precedes the selected
  serial. `list_format` is `table` (serial/state tables such as adb), `lines`
  (one device ID per line) or `flutter` (SDK device JSON). When set, `list_bin` runs separately with only `list_args`. `stdout_error_prefixes` and `list_ignore_prefixes`
  handle connector-specific status lines.
- `platform.name` is the display name and `platform.transport` references a transport
  key. A command string is split into argv using shell quoting rules but is not run
  through a shell, so it must not repeat the transport executable. The default HDC
  commands include `shell` explicitly because they execute on the device.
- `columns` specifies names and display order. Named captures such as `(?P<host>...)`
  populate the corresponding column; missing captures stay blank. Standard names
  are `date`, `time`, `pid`, `tid`, `uid`, `level`, `tag`, and `message`;
  legacy `lv`/`msg` aliases are also accepted. Column names use ASCII letters,
  digits and underscores, cannot start with a digit, and must be unique. `line`
  and `bookmark` are viewer-reserved.
- Patterns run in array order; the first match wins. Keep one regex per line.
  Unmatched lines remain intact as the message. `level` recognizes common
  abbreviations and names such as `I/INFO`, `W/WARN`, and `E/ERROR`, plus
  numeric syslog priorities. Find/Remove use `message`; existing PID/TID/tag
  filters remain. Other custom fields support display and copy, not generic field
  filters.
- The toolbar always selects a concrete platform and command; only that command's
  patterns and columns are used, and the connector comes from `platform.transport`.
  There is no automatic cross-platform fallback. A missing or unknown saved platform
  falls back to Android, or to the first configured platform when Android is absent.
  Opening a local file uses the selected parser without executing the command or
  contacting a device.
- Switching platform or command reloads the local file or replays the recording
  preview, resetting row selection, bookmarks and column-value filters. It does not
  restart device capture or modify the recording. Paged and recording exports retain
  their parsing-rule snapshot. Invalid rules or columns are reported in the toolbar
  and kept in the configuration rather than silently discarded.
- Older top-level platform tables are no longer migrated; move them under
  `[platform.NAME]`. Legacy `device.adb_commands`/`device.hdc_commands` and
  `adb_path`/`hdc_path` are still migrated on load and rewritten in the new shape.
  Missing built-ins are added without overwriting edited commands or patterns.

## Development

Run the test suite:

```sh
cargo test
```

Check formatting:

```sh
cargo fmt --check
```

Enable tracing logs with `RUST_LOG`, for example:

```sh
RUST_LOG=halogcat=debug cargo run
```

## License

Apache-2.0, see [LICENSE](LICENSE).
