# NexBox 架构说明

> 本文描述 NexBox 桌面端的整体架构、模块边界、关键数据流与扩展方式。最后更新：2026-12-31。

## 1. 总览

NexBox 是基于纯 Rust 原生 GUI 框架 **Rune** 的 Windows 桌面应用，采用「Rune 原生界面 + Rust 服务层（`nexbox_lib`）+ Windows 原生能力」的分层结构。主界面、灵动岛、桌面歌词、悬浮框与托盘菜单全部由 Rune 原生窗口/图层渲染，不经过 WebView 或跨层 IPC；仅登录授权、战绩数据源等按需打开的辅助网页窗口使用原生 WebView2。硬件传感器由独立的 .NET 子进程采集，下载能力由独立 Rust crate 提供，安装器、卸载器与 MSIX 打包各自独立。

```
┌────────────────────────────────────────────────────┐
│ 表现层  Rune（纯 Rust 原生 UI）+ nexbox-rune-base     │
│ 主窗口 / 灵动岛 / 桌面歌词 / 悬浮框 / 竖排歌词        │
└────────────────────────┬───────────────────────────┘
                         │ cmd_bridge（JSON 命令分发）
                         │ AppContext EventBus（事件订阅）
┌────────────────────────▼───────────────────────────┐
│ 服务层  nexbox_lib（desktop/src，纯 Rust crate）      │
│ host 原生宿主层：AppContext / 热键 / 托盘 / 存储      │
└───────────┬───────────────────────────┬────────────┘
            │                           │
┌───────────▼────────────┐  ┌───────────▼────────────┐
│ Windows 原生接口        │  │ NexBoxMonitor.exe      │
│ 注册表 / WMI / NVML     │  │ .NET 4.8 + LHM         │
│ NVAPI / Win32 API       │  │ JSON over stdin/stdout │
└─────────────────────────┘  └────────────────────────┘
```

设计原则：

- **本地优先**：核心功能不依赖云端，不上传用户隐私数据。
- **故障隔离**：硬件监控放在独立子进程，崩溃或卡死不影响主进程，并支持自动重启。
- **按域拆分**：Rust 后端按硬件、优化、显示、游戏、音乐、存储等领域拆分模块；Rune 共享基础层与上层页面分离。
- **原生优先**：界面渲染、窗口、托盘、全局热键直接走原生能力，减少中间层开销。
- **启动快、分发稳**：CPU 首帧 Splash 先行绘制，硬件/透镜就绪后再切换 GPU 层；发布包采用薄壳 EXE + 应用 DLL，避免新大 EXE 触发 Defender 长时间预扫描。

## 2. 技术栈

| 层 | 技术 |
| --- | --- |
| 界面 | Rune（纯 Rust 原生 UI，GPU 渲染 + CPU 首帧回退）、`nexbox-rune-base`（主题 / 玻璃透镜 / 图标 / 字体 / i18n） |
| 多窗口与托盘 | Rune `SharedWindowSpec<AppState>` 原生窗口 + Win32 原生托盘与托盘菜单 |
| 后端 | Rust（2021 edition，`nexbox_lib`）、Tokio、reqwest、serde、serde_json |
| 命令与事件桥 | `nexbox_lib::cmd_bridge`（JSON 命令分发）、`host::AppContext` 事件总线（`mpsc` 订阅泵入 UI） |
| 按需网页窗口 | WebView2 COM（`webview2-com`，独立 STA 线程消息泵 `host::webview_service`） |
| 硬件监控 | .NET Framework 4.8、LibreHardwareMonitorLib |
| Windows 集成 | `windows` / `windows-sys`、winreg、WMI、NVML、NVIDIA NVAPI SDK |
| 下载引擎 | nx-dl-engine（独立 workspace crate，2024 edition） |
| 构建与测试 | Cargo workspace（`dev-fast` / `release-quick` / `release` profile）、npm 脚本入口、GitHub Actions |

## 3. 分层设计

### 3.1 表现层（`desktop/apps/desktop/src/` 与 `desktop/crates/nexbox-rune-base/`）

- `desktop/apps/desktop/`（包名 `nexbox-rune`）：
  - `pages/`：67 个业务页面模块，`pages/mod.rs` 统一按路由路径分发 `view`（渲染）与 `poll`（帧轮询）。
  - `shell/`：主布局、侧栏、标题栏、全局搜索、灵动岛与灵动岛桥接、模态弹窗、Splash 启动层、更新弹窗。
  - `views/`：独立窗口视图（桌面歌词、竖排歌词、心境、传感器监控等）。
  - `comp/`、`ui/`、`widgets/`：业务组件、基础控件（开关、滑块、颜色选择器等）与跨页通用组件。
  - `windows.rs`：`SharedWindowSpec<AppState>` 多窗口规格、窗口属性与位置管理；多窗口共享同一份 `AppState` 自动同步。
  - `state.rs`：全局 `AppState` 定义。
  - `app.rs`、`bootstrap.rs`：应用启动入口（UAC 提权检查、日志与 panic 钩子、MSIX 包 AUMID 设置、工作目录切到 exe 目录）、后端服务生命周期与主循环钩子。
  - `tray.rs`、`tray_menu.rs`：原生托盘图标事件与托盘菜单窗口。
- `desktop/crates/nexbox-rune-base/`（包名 `nexbox-rune-base`，共享基础层）：
  - `theme.rs`、`glass.rs`、`icons.rs`、`images.rs`、`fonts.rs`：主题色、液态玻璃/透镜合成、矢量图标、图片缓存解码与字体加载。
  - `i18n.rs`、`i18n_data.rs`：i18n 扁平键运行时（仅支持 `zh` / `zh-TW` / `en`；`zh` 内嵌于二进制，其余 2 种语言从 exe 旁 `i18n/<lang>.txt` 按需读取并校验长度与 FNV-1a 哈希，缺失回退中文）。
  - `api.rs`：Rune 侧访问后端与设置的入口（`call` / `call_bg` 走 `cmd_bridge`，`drain_events` 将后端事件泵入 Rune 帧循环，`read_setting` / `write_setting` 封装设置存储）。
  - 分层约束：基础层不得引用 `state`、`pages`、`ui`、`comp`、`widgets`、`views`、`shell`、`app`、`windows` 等上层模块，由 `scripts/check-rune-arch.py` 静态检查。

主界面与原生辅助窗口统一在 `windows.rs` 中以 Rune 原生窗口创建，主要标签如下：

| 窗口标签 | 用途 |
| --- | --- |
| `main` | 主窗口（默认 1230×771） |
| `dynamic-island` | 灵动岛 |
| `desktop-lyrics` | 桌面歌词 |
| `vertical-overlay` | 竖排歌词/竖排叠加面板 |
| `overlay-native` | 悬浮框（原生叠加面板） |
| `mood` | 心境窗口 |
| `sensor-monitor` | 全量传感器监控窗口 |
| `tray-menu-popup` | 托盘菜单弹窗 |

需要展示网页内容时（如音乐登录 OAuth、三角洲战绩采集），通过 `AppContext::open_webview_window` 交给原生 `webview_service` 在专用 STA 线程创建按需 WebView2 窗口，并配合 `eval_with_callback` 执行自包含采集脚本。

### 3.2 宿主与桥接层（`desktop/src/host/` 与 `desktop/src/cmd_bridge.rs`）

- `host/mod.rs` 定义原生宿主上下文 `AppContext`、`HostWindow`（`WindowHandleOps`）、几何类型、`AppStore`（原生 `JsonStore` 落盘）以及事件总线（`emit` / `emit_to` / `subscribe_all_events`）。
- `host/native_hotkey.rs`、`native_tray.rs`、`native_sys.rs`、`win_clipboard.rs` 分别实现 Win32 全局热键、原生托盘、Shell/系统区域设置与剪贴板能力。
- `host/webview_service.rs` 与 `webview_types.rs` 提供按需 WebView2 窗口服务：独立 STA 线程 + COM 消息泵，支持导航、脚本执行回调、Cookie 读取、弹窗策略与清理浏览数据。
- `cmd_bridge.rs` 是 `invoke(ctx, window, cmd, args)` 形式的 JSON 命令分发器（`match cmd`），负责参数名兼容（snake_case / camelCase / 下划线前缀）与类型反序列化，将命令直接调用到 `nexbox_lib` 的 Rust 函数并序列化返回值，全程同进程原生调用。

### 3.3 服务层（`desktop/src/`）

服务层编译为 Rust 库 `nexbox_lib`，主要领域模块如下：

| 领域 | 主要模块 |
| --- | --- |
| 硬件与传感器 | `hardware.rs`、`sensor.rs`、`sensor_monitor.rs`、`smart.rs`、`jedec.rs`、`nvapi.rs`、`wmi_query.rs`、`game_fps.rs`、`game_ping.rs` |
| 系统优化 | `optimization.rs`、`startup_manager.rs`、`service_manager.rs`、`power_settings.rs`、`network_optimize.rs`、`disk_optimize.rs`、`runtime_repair.rs`、`vtx_virtualization.rs`、`shader_cache.rs`、`pso_cache.rs`、`mouse_poll.rs` |
| 显示与叠加 | `display_filter.rs`、`display_cache.rs`、`crosshair.rs`、`overlay_panel.rs`、`vertical_overlay.rs`、`island_window.rs`、`game_filter.rs` |
| 游戏与社区 | `delta_force.rs`、`df_stats.rs`、`game_launcher.rs`、`steam.rs`、`anticheat.rs`、`cpu_scheduler.rs`、`game_process_optimize.rs`、`game_tunnel/` |
| MC 启动器 | `minecraft/`（`config.rs` 配置与账号存储、`auth.rs` Microsoft OAuth / Xbox / Minecraft 认证、`meta.rs` 版本元数据与规则、`download.rs` 并发下载与镜像、`install.rs` 原版与加载器安装、`launch.rs` 启动参数与进程跟踪、`java.rs` Java 检测、`servers.rs` SLP 服务器查询） |
| 音乐与音频 | `music.rs`、`music_api/`、`music_player/`、`audio_engine.rs`、`audio_eq.rs`、`spectrum.rs`、`smtc.rs`、`netease_lyrics.rs`、`external_player.rs` |
| 存储与下载 | `storage_scan/`、`storage_clean.rs`、`downloader.rs`、`download_accelerator.rs`（配合 `crates/nx-dl-engine`） |
| 应用基础 | `main_window.rs`、`tray.rs`、`hotkey.rs`、`auto_start.rs`、`context_menu.rs`、`feature_flags.rs`、`announcement.rs` |

模块之间通过 Rust 函数调用协作；耗时任务使用 Tokio 任务或 `spawn_blocking` 在原生多线程运行时（`nexbox-native-tokio`）执行，避免阻塞 UI 主线程。后端进度与状态变化通过 `AppContext` 事件总线推送，Rune UI 在帧循环中 drain 事件并更新 `AppState`。

### 3.4 系统集成层

- 注册表读写：`winreg`，用于系统优化、启动项、GPU 改名、上下文菜单等。
- WMI 查询：`wmi`，用于主板、BIOS、内存、显卡等硬件信息（物理硬盘介质类型使用 MSFT_PhysicalDisk 权威判定）。
- 显卡监控：NVML 读取 NVIDIA GPU 状态；NVAPI（`R560-developer/`）用于更底层的显卡能力（构建期链接 `nvapi64.lib` 并延迟加载 `nvapi64.dll`，非 N 卡机器启动不加载 NVIDIA DLL）。
- Win32 API：`windows` / `windows-sys`，用于窗口、显示器、电源、外设、鼠标轮询率、ETW 网络统计等。
- 底层驱动：部分硬件读写通过 PawnIO 驱动完成，安装包内置 `PawnIO_setup.exe`。
- 需要管理员权限的操作在命令入口处校验，并通过系统 API 执行；注册表类优化配套 `aq_registry_restore/` 恢复脚本。

### 3.5 硬件监控子进程（`monitor/`）

`NexBoxMonitor.exe` 是基于 .NET Framework 4.8 与 LibreHardwareMonitorLib 的独立传感器进程：

- 启动：Rust 端 `sensor::start_sensor_process` 在主进程就绪后拉起子进程。
- 协议：Rust 通过 stdin 写入 JSON 读取命令，子进程通过 stdout 按行输出 JSON 结果。
- 生命周期：Rust 端负责超时保护、异常重启（带冷却与最大重试次数）、退出时终止子进程。
- 隔离原因：LibreHardwareMonitorLib 依赖 .NET 运行时与底层驱动访问，独立进程可避免其崩溃、GC 或驱动异常拖垮主应用。

### 3.6 下载引擎（`desktop/crates/nx-dl-engine/`）

- 作为独立 crate 加入 Cargo workspace，使用 2024 edition，隔离新语法对主工程的影响。
- 负责分片调度、分片建议、代理配置、限速与下载状态管理。
- 主工程通过 `download_accelerator.rs` / `downloader.rs` 调用，Rune 界面只负责展示进度与控制。

### 3.7 交付层与薄壳发布形态

| 目录 / 脚本 | 职责 |
| --- | --- |
| `desktop/` | 主程序 Cargo workspace（`nexbox_lib` 后端 + Rune UI + 薄壳/DLL 打包 crate） |
| `desktop/apps/desktop-library/` | `cdylib` crate（库名 `NexBox`），把 Rune UI 与后端编译为 `NexBox.dll` |
| `desktop/apps/desktop-thin/` | 薄壳启动器 crate（生成 `nexbox-rune-thin.exe`，重命名分发为 `NexBox.exe`），通过 `LoadLibraryW` 加载同目录 `NexBox.dll` |
| `scripts/build-rune-thin.ps1` | 一键编译 `-p nexbox-rune-app-lib -p nexbox-rune-thin` 并 staging `NexBox.exe` + `NexBox.dll` + `i18n/` + `fonts/` + `streamer-data/` + `power-plans/` + `resources/` 到 `desktop/target/dist-release/`（`-Store` 为 `dist-store/`） |
| `installer/` | 安装程序（独立安装器工程），`pack-payload.ps1` 收集 Rune 薄壳对、监控器、资源与卸载器生成 `payload.zip` 后构建安装器 |
| `uninstaller/` | 卸载程序（独立卸载器工程） |
| `msix/` | Microsoft Store 的 MSIX 打包脚本（直接从 Rune Store staging 打 `nexbox.exe` + `nexbox.dll`） |
| `monitor/` | 硬件监控子进程（C#） |
| `power-plans/`、`aq_registry*/` | 内置电源方案与注册表优化/恢复脚本 |

薄壳拆分原因：Windows Defender 会在 `CreateProcess` 中按体积扫描新大 EXE（约 30ms/MiB）；使用 `/Brepro` 固定资源版本的极小 `NexBox.exe`（跨版本字节不变）加载旁边的 `NexBox.dll` 可显著降低启动预扫描开销。同时薄壳链接选项与 DLL 的延迟加载列表分离配置，保证 DLL 加载前不同步拉起驱动/COM 栈。

## 4. 关键数据流

### 4.1 硬件监控

```
Rune 页面/轮询 → api::call("get_cpu_load") → cmd_bridge::invoke → hardware.rs / sensor.rs
        → NexBoxMonitor.exe stdin → LibreHardwareMonitorLib
        → stdout JSON → sensor.rs → JSON 返回 Rune → AppState 更新
```

传感器数据按需读取，Rust 端带超时；子进程异常时自动重启，连续失败后返回可读错误而不是卡死界面。

### 4.2 系统优化

```
Rune 页面 → api::call("optimize_*") → cmd_bridge → 对应 Rust 模块 → 注册表 / WMI / 系统服务 / Win32 API
        → 返回执行结果 → Rune 页面提示（Toast/弹窗）
```

写操作前校验权限与参数；注册表类操作保留恢复脚本，支持一键还原。

### 4.3 音乐播放

```
Rune 页面 → api::call("music_*") → cmd_bridge → music_api / music_player
        → 播放地址 / 歌词 / 歌单 → Rust 音频内核解码与输出 → 桌面歌词窗口（AppContext 事件同步）
```

音乐登录态与歌单/播放状态由 Rune `AppState` 与 Rust 服务层共同维护；桌面歌词是独立原生窗口，通过后端事件与共享 `AppState` 同步。

### 4.4 多窗口与悬浮叠加

- 灵动岛、桌面歌词、悬浮框、竖排歌词均为 Rune `SharedWindowSpec<AppState>` 原生窗口，与主窗口共享同一份 `AppState`。
- 窗口属性：按需设置透明、无边框、置顶、鼠标穿透、跳过任务栏（`WindowOptions` 与 Win32 扩展样式）。
- 显隐控制：全局热键（`native_hotkey`）、托盘菜单或主界面开关触发，Rust/Rune 窗口管理代码负责创建、定位与层级。
- 数据更新：后端通过 `AppContext` 事件总线推送指标，帧循环 drain 后写入共享状态，跨窗口自动同步。

### 4.5 MC 启动器

```
Rune 页面 pages/minecraft（启动 / 下载 / 联机 / 设置）
  → api::spawn_call("mc_*") → cmd_bridge → minecraft/*
  → 配置与账号写入 <data_dir>/minecraft/（config.json / accounts.json / servers.json）
  → 进度与状态经 AppContext 事件 mc-download / mc-auth / mc-launch / mc-accounts 回推 UI
  → 房间联机复用 game_tunnel_* 命令与 game-tunnel-state 事件（EasyTier 虚拟网络）
```

正版登录使用系统浏览器 OAuth2 授权码 + PKCE（loopback 回调）或设备代码流，随后依次调用 Xbox Live、XSTS、Minecraft Services 并校验游戏拥有状态；下载器按 SHA1 校验文件并在官方源失败时回退 BMCLAPI 镜像；启动器解析版本 JSON（含 `inheritsFrom` 合并）、解压 natives、拼接 JVM/游戏参数并拉起 Java 进程。详见 `docs/minecraft-launcher.md`。

## 5. 目录结构

```
NexBox/
├── desktop/
│   ├── src/                      # Rust 服务层 nexbox_lib 与 host 原生宿主层、cmd_bridge
│   ├── apps/
│   │   ├── desktop/              # Rune 前端 crate（nexbox-rune）
│   │   ├── desktop-library/      # NexBox.dll cdylib 打包 crate
│   │   └── desktop-thin/         # 薄壳启动器 crate
│   ├── crates/
│   │   ├── nexbox-rune-base/     # Rune 共享基础层（主题/玻璃/图标/字体/i18n/api）
│   │   └── nx-dl-engine/         # 独立下载引擎 crate
│   ├── assets/                   # Rune 编译期内嵌图片与图标资源
│   ├── locales/                  # 三语言 JSON 源（zh / zh-TW / en，构建期生成内嵌/外置 i18n 表）
│   ├── resources/                # 打包运行资源（icc-presets、binaries 等）
│   ├── icons/                    # 应用图标
│   └── Cargo.toml                # Cargo workspace 配置
├── public/                       # 外置公共静态资源（fonts、streamer-data 等）
├── monitor/                      # .NET 硬件监控子进程
├── installer/                    # 安装程序（独立工程）
├── uninstaller/                  # 卸载程序（独立工程）
├── msix/                         # Microsoft Store 打包
├── power-plans/                  # 电源方案
├── aq_registry/                  # 优化注册表脚本
├── aq_registry_restore/          # 注册表恢复脚本
├── scripts/                      # Rune 开发、构建、架构守卫与清理脚本
├── docs/                         # 功能与架构文档
└── .github/workflows/            # CI（ci.yml）与签名发布（build-and-sign.yml）
```

## 6. 状态与持久化

- **运行时状态**：全局 `AppState`（`desktop/apps/desktop/src/state.rs`）；多个 `SharedWindowSpec<AppState>` 窗口共享该状态实现自动跨窗同步，后端事件经 `api::drain_events` 在帧循环合并处理。
- **持久化设置**：`AppContext::store("settings.json")` 使用原生 `JsonStore` 写入应用数据目录下的 `settings.json`；Rune 侧通过 `api::read_setting` / `api::write_setting`（及内存暂存接口）读写。
- **命名约定**：设置键使用 kebab-case，例如 `island-liquid-glass-enabled`。
- **多语言持久化**：语言选择保存在设置中，`i18n` 运行时启动时读取（`system` 模式跟随系统语言）。

## 7. 安全与权限

- 主界面为原生 Rune 渲染，不暴露 WebView 桥接 / 任意 JS 调用后端命令的攻击面；按需 WebView2 窗口仅加载指定外部页面并配置独立用户数据目录与弹窗策略。
- 启动入口检测管理员权限（`ensure_elevation`），非提权时通过 UAC `runas` 重新拉起自身（支持 `--no-elevate` 参数或 `NEXBOX_RUNE_NO_UAC=1` 跳过）。
- Release 构建链接参数启用 `/DELAYLOAD` 延迟加载非必要系统/驱动 DLL，降低启动期攻击面与加载开销。
- 核心功能离线可用；联网功能包括音乐平台、公告、更新检查、网速测试与匿名版本统计。
- 需要管理员权限的系统优化操作在命令入口校验，失败时返回明确错误。
- 项目使用 GPL-3.0 许可证，源码可审计。

## 8. 测试与质量

- 内置 Rust 单元测试，覆盖下载分片调度与代理配置、Winapp2 规则解析/检测/路径展开/深度扫描、音乐平台 API、特性开关、BSOD 日志、JEDEC、显示缓存、显示滤镜等核心逻辑。
- 运行全部单元测试与编译检查：

```bash
cargo test --workspace --manifest-path desktop/Cargo.toml
cargo check --workspace --manifest-path desktop/Cargo.toml
```

- 架构守卫：`python scripts/check-rune-arch.py` 纯静态检查 Lane C 基础层不反向依赖上层 UI 模块（秒级完成，不调用 cargo/rustc）。
- CI（`.github/workflows/ci.yml`）在 push / PR 时于 `windows-latest` 执行 `npm run build:monitor`、`python scripts/check-rune-arch.py`、`cargo check --workspace` 与 `cargo test --workspace`。
- 签名发布流水线（`.github/workflows/build-and-sign.yml`）执行 `npm run build:monitor` 与 `npm run rune:build`，上传薄壳 `NexBox.exe` + `NexBox.dll` 提交 SignPath 签名。
- 本地发布包验证可运行 `npm run build` 后从 `desktop/target/dist-release/` 启动薄壳 `NexBox.exe` 验证 EXE/DLL 配对加载。

## 9. 扩展指引

1. **新增后端能力**：在 `desktop/src/` 新建模块并在 `desktop/src/lib.rs` 声明 `pub mod`；在 `desktop/src/cmd_bridge.rs` 的 `match cmd` 中增加命令名分支，用 `req` / `opt` 解析 JSON 参数、调用对应 Rust 函数并 `serde_json::to_value` 返回（同步阻塞函数使用 `tokio::task::spawn_blocking` 包裹）。
2. **新增页面**：在 `desktop/apps/desktop/src/pages/` 新建模块并在 `pages/mod.rs` 声明，在 `pages/mod.rs` 的路由分发（`view` 与需要的 `poll`）中注册路径；同步侧栏/工具索引（如 `sidebar.rs`、`global_search.rs` 或 `builtin_tools` 索引）以及 `desktop/locales/` 三套语言包（`zh`、`zh-TW`、`en`）。
3. **新增设置项**：使用 kebab-case 键名，通过 `api::read_setting` / `api::write_setting`（`settings.json`）持久化；需要即时生效或跨窗口同步的走 `AppContext` 事件通知或共享 `AppState` 字段，不重启应用。
4. **新增原生窗口**：在 `desktop/apps/desktop/src/windows.rs` 中为新标签添加 `SharedWindowSpec<AppState>` 构建分支与标题/尺寸映射（参考 `main`、`desktop-lyrics`、`sensor-monitor` 分支），并通过 `WindowOptions` 配置透明、置顶、鼠标穿透等属性；托盘弹窗类窗口参考 `tray_menu.rs`。
5. **提交前检查**：运行 `cargo check --workspace --manifest-path desktop/Cargo.toml`、`cargo test --workspace --manifest-path desktop/Cargo.toml` 与 `python scripts/check-rune-arch.py`。
