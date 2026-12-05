# NexBox CPU 占用优化 · 验证清单

> 用途：本文件是「无感降低 CPU 占用」的**待验证清单与修复方案**。每条包含证据行号、判定、验证方法、修复方案、风险。
> 状态：**全部条目已读代码查实**（判定列标注「确认」即已核对到具体实现；未发现问题的条目也如实标注）。
> 约定：改动不得改变用户可见行为；窗口被遮挡/最小化时允许降低后台负载，但必须保留后台音乐、远程控制、剪贴板同步等必要心跳。

---

## 0. 结构性前提（决定了所有优化只能靠应用自己做）

`src-tauri/src/lib.rs:118` 的 `MAIN_BROWSER_ARGS` 被**所有窗口**复用（main / dynamic-island / desktop-lyrics / vertical-overlay / sensor-monitor / 登录弹窗 / df_stats），其中包含：

```
--disable-background-timer-throttling
--disable-renderer-backgrounding
--disable-backgrounding-occluded-windows
--disable-features=...,CalculateNativeWinOcclusion
```

含义：**Chromium 永远不会替我们节流**。窗口被遮挡或最小化后，定时器与 `requestAnimationFrame` 仍按全速运行。任何「隐藏即停」都必须由应用层显式实现。

`lib.rs:110-113` 的注释已写明这三个 flag 不能删：托盘后台音乐播放（歌词推进 / 状态推送 / 轮询）依赖它们，且 Windows 上 wry 的 backgroundThrottling policy 未实现，flag 是唯一手段。**本轮不动这些参数。**

现状：只有主窗口有可见性总线（`lib.rs:286-310` `emit_main_visibility`：状态翻转时 emit `window-visibility-changed`、切 WebView2 内存等级、隐藏 3s 后开 EcoQoS）。独立窗口与绝大多数轮询页面**没有任何门控**。

---

## A. Rust 后台

### A1 · 传感器调试格式化在宏外白跑（确认）

- **证据**：`src-tauri/src/overlay_panel.rs:787-825`。`collect_hardware_data` 内 5 段调试 `log::debug!`，其参数（`Vec<String>` / `BTreeSet<String>`）在宏**外**提前构造：`memory_sensors`、`cpu_sensors`、`other_types`、`superio_sensors`、`gpu_sensors`。
- **为什么耗 CPU**：每秒对全部传感器做 5 次全量遍历 + `format!` 字符串构造，与当前日志级别无关——即使日志级别是 `info`，这些集合也照样构造。
- **验证方法**：把日志级别调到 `error` 后采样 NexBox 主进程 CPU，对比删除前后 60s 均值（该项单独收益较小，但属纯浪费）。
- **修复方案**：整段删除。
- **风险**：零。仅丢失调试输出。

### A2 · 硬件采集 1s 常驻主循环，无消费者也全速跑（确认）

- **证据**：`src-tauri/src/overlay_panel.rs:2803-2839` `start_hardware_poller()`，在 `src-tauri/src/lib.rs:474` setup 中**无条件**启动。循环体每轮：`collect_hardware_data()` → 写 `CURRENT_HARDWARE_DATA` → `hardware_report::push_snapshot`（`src-tauri/src/hardware_report.rs:132-149`，内存环形缓冲 + 攒批写 `hardware_data.jsonl`）→ `sleep(1000ms)`。退出条件仅 `stop_hardware_poller()`。
- **为什么耗 CPU**：单次 `collect_hardware_data()` 开销大——`sensor::read_lhm_sensors()`（`src-tauri/src/sensor.rs:75-122`）向 NexBoxMonitor 子进程写管道 + flush + 阻塞读（8s 超时），属跨进程往返；外加 `read_if_octets()` 的 `GetIfTable2` 全网卡表枚举（`overlay_panel.rs:109-143`）、FPS / ping / delta 密码缓存读取。
- **关键点**：悬浮框、竖排面板、硬件页**全部关闭**时，这个循环依然 1s 一轮。
- **验证方法**：关闭全部悬浮窗与硬件页，采样 NexBoxMonitor 子进程与 nexbox 主进程 CPU；应观察到子进程持续有 CPU 占用（现应常驻）。
- **修复方案**：生产者/消费者分离——`collect_hardware_data()` 拆为 `sample_hardware()`（仅 poller 调用）+ `current_hardware_data()`（读 `CURRENT_HARDWARE_DATA` 快照）；poller 按消费者存在与否在 **1s（有消费者）/ 5s（无消费者）/ 停采** 之间切换。前端消费者用租约制（轮询时 `invoke` 续 5s 租约，卸载不续即自然失效，避免页面崩溃泄漏）。
- **风险**：硬件录制（`hardware_report`）的样本密度会随 idle 降频变化 → 见「批 3 需决策项」。

### A3 · Win32 悬浮框 500ms WM_TIMER 与 1s poller 叠加（确认）

- **证据**：`src-tauri/src/overlay_panel.rs:2193-2204`。`WM_TIMER` 每 500ms `SetTimer(hwnd, 1, 500, None)` 自重装 → `collect_hardware_data()` → 写 `CURRENT_HARDWARE_DATA` → 整窗 GDI 重绘（`draw_overlay_content` / `draw_overlay_content_dynamic_island`）。
- **为什么耗 CPU**：与 A2 叠加后每秒 2 次完整采集路径 + 2 次整窗 GDI 重绘。LHML 部分有 `overlay_panel.rs:684-692` 的 1000ms 时间戳缓存（`LAST_LHML_UPDATE`）兜底，但网络速率 / 网卡枚举 / FPS / ping / 密码缓存读取仍每秒 2 次。
- **验证方法**：打开 Win32 悬浮框，采样 CPU；对比改为读快照后的 60s 均值。
- **修复方案**：`WM_TIMER` 内 `collect_hardware_data()` 改为读快照 `current_hardware_data()`；去掉自重装 `SetTimer`（建窗时设一次）。GDI 重绘维持 500ms（数据 1s 才变，降频属产品决策，见批 3）。
- **风险**：低。数据刷新率不变（仍 1s），仅重绘次数不变。

### A4 · 竖排面板启动第二个常驻采集线程（确认）

- **证据**：`src-tauri/src/vertical_overlay.rs:101-117`。`DATA_THREAD_STARTED` 一旦置位不再退出，线程内 1s `collect_hardware_data()` + 写 `CURRENT_HARDWARE_DATA` + `emit("vertical-overlay-data")`。同文件 `:89-91` 还启动了 `game_ping::start_ping_thread()` / `game_fps::start_fps_monitor()` / `overlay_panel::start_net_time_sync()`。
- **为什么耗 CPU**：与 A2 完全重复的采集路径，且线程永不退出——用户开过一次竖排面板后永久多一路 1s 采集。
- **验证方法**：开一次竖排面板后关闭，采样 NexBoxMonitor CPU 是否仍常驻。
- **修复方案**：整段删除该线程，emit 移进 A2 的 poller：`if VERTICAL_OVERLAY_ACTIVE { emit("vertical-overlay-data", &data) }`；同时核对 `:89-91` 三个服务的 stop 是否与面板关闭对齐。
- **风险**：中。需确认关闭竖排面板后 ping/FPS/时间同步线程的停止路径（当前是否残留需一并核对）。

### A5 · `get_all_sensors` 无缓存（确认）

- **证据**：`src-tauri/src/sensor_monitor.rs:66-71`，每次调用直接 `spawn_blocking(read_lhm_sensors)`；前端 `src/pages/SensorMonitorPage.tsx:500/559` 以 `POLL_INTERVAL_MS`（`:44`，1000ms）轮询。
- **为什么耗 CPU**：1s 一次 NexBoxMonitor 子进程管道往返，无最小间隔保护。
- **验证方法**：打开传感器监控页采样 CPU；对比加缓存后的均值。
- **修复方案**：加 `Mutex<Option<(Instant, SensorsResponse)>>` 500ms TTL 缓存，命中直接返回，不进 `spawn_blocking`。
- **风险**：极低。页面取到 ≤500ms 旧值，且该页隐藏时已有守卫（`SensorMonitorPage.tsx:484-523`），用户无感。

### A6 · 网络速率采样窗口抖动（确认，属"变正确"而非 bug）

- **证据**：`src-tauri/src/overlay_panel.rs:152-179`。`get_net_speed_kbs` 共用全局基线 `NET_SAMPLE_LAST`，且要求 `dt >= 0.5s` 才计算速率，否则返回 `None`。
- **问题**：A2（1s）+ A3（500ms）+ A4（1s）三个调用者交错采样，采样窗口在 0.5~1s 间抖动，偶发返回 `None`（表现为悬浮框网速数字偶尔空一帧）。
- **修复方案**：A2/A3/A4 收敛为单生产者后，采样窗口恒为 1s，数值变稳定。
- **风险**：显示数值会变化，需**人工与任务管理器网络页对照确认"更准"而非"变错"**。

---

## B. 前端

### B1 · 灵动岛窗口永不停止的诊断 rAF（确认，零风险）

- **证据**：`src/pages/DynamicIslandWindowPage.tsx:174-194`。一个常驻 `requestAnimationFrame` 循环，仅用于在帧间隔 >500ms 时 `console.warn` 探测渲染停摆；`:186-189` 另挂 `visibilitychange` 的 `console.warn`。注释自述「闪烁诊断（验证后可移除）」。
- **修复方案**：整段删除（含 `:186` 的 warn 监听）。
- **风险**：零。

### B2 · 灵动岛 60ms 双 IPC 轮询（确认）

- **证据**：`src/pages/DynamicIslandWindowPage.tsx:405` `setInterval(tick, 60)`；每 tick 执行 `invoke("get_cursor_position")` + `win.outerPosition()` + `getBoundingClientRect()`（`:377-382`）。约 **16.7 次/秒** Tauri IPC 往返，**无 `document.hidden` 早退**。
- **为什么耗 CPU**：岛窗口常驻可见且禁用了 Chromium 遮挡节流，该轮询永不降速。
- **验证方法**：岛开启 + 主窗最小化场景采样；对比改后 60s 均值。
- **修复方案**：合并两次 IPC 为一次 Rust 侧命中测试（返回 `{inside, through}`）；`getBoundingClientRect()` 改用缓存 rect（仅 resize / 展开态变化时更新）；tick 放宽到 100ms + `document.hidden` 早退。
- **风险**：岛 hover 唤醒最坏延迟 +40ms；穿透切换抖动由 `lockThroughUntilRef`（400ms 锁定期，`:368`）+ 2s 强制复述（`:392`）兜底。保留 60ms 参数便于异常回退。

### B3 · 灵动岛 2s 定位兜底每次三连 IPC（确认）

- **证据**：`src/pages/DynamicIslandWindowPage.tsx:220` `setInterval(() => void place(), 2000)`；`place()`（`:201-217`）每轮 `availableMonitors()` + `primaryMonitor()` + `outerPosition()`，直到 `:212` 才判断偏差是否 ≤1px。
- **修复方案**：先读缓存的 `outerPosition`，偏差 ≤1px 直接 return，仅在偏差时再枚举显示器。
- **风险**：极低。

### B4 · 灵动岛音量条每帧 setState（确认）

- **证据**：`src/components/ui/dynamic-island.tsx:804-837` `useSongLevels`。播放时每帧 `setLevels(next)`（新数组）→ 每帧触发 `MusicIslandContent` 重渲染；**无 hidden 判断**。
- **硬约束**：**岛不得锁帧**。必须保持显示器原生刷新率（120 / 144 / 165Hz 高刷屏都要满帧），任何限帧都会让岛的动效掉档。
- **修复方案**：保持满帧 rAF，改为**绕开 React state**——用 ref 直接写 `style.transform` / `style.height`，使每帧不再触发组件重渲染（参考 `src/components/KaraokeLyricLine.tsx:88-134`、`src/components/desktop-lyrics/LyricsCanvas.tsx:122-139` 的既有做法）；另加 `document.hidden` 早退。相位 `t` 仍按帧推进，若要保证不同刷新率下波动速度一致，改为按真实 dt 推进（不改变帧率）。
- **风险**：低。需确认 ref 直写与 React 渲染不打架（暂停/卸载时归零）。

### B5 · 沉浸歌词波纹挂载即永动（确认）

- **证据**：`src/components/ImmersiveLyricsView.tsx:568-614`。递归 `setTimeout(spawn, 1080 - intensity * 580)`，每次推 2 个全屏 `radial-gradient` 节点 + CSS `transform: scale()` / `opacity` 动画，并发上限 `MAX_RIPPLES`（`:539`）；`:569` 注释明说「挂载即启动，不随播放状态停止」，**无 `document.hidden` 判断**。同文件 `:225` 另有 250ms `checkActive`。
- **修复方案（可立即做）**：`spawn` 与 `checkActive` 加 `document.hidden` 早退。
- **需决策**：「随播放暂停而停止」会改变当前刻意设计的行为（注释明确写了「暂停后波纹依旧存在，不消失」），列入批 3。
- **风险**：hidden 早退零风险；随播放停止需产品确认。

### B6 · 更新进度 50ms 定时器挂载即启动（确认，零风险）

- **证据**：`src/contexts/update-context.tsx:93-105`。`setInterval` 无条件启动，50ms 一轮；值不变时不 `setState`，但定时器恒跑。
- **修复方案**：改为「目标值变化才启动、进度到位自停」。
- **风险**：零。

### B7 · 秒级轮询页面无可见性门控（确认）

以下均只有卸载时的 `clearInterval`，**无 `document.hidden` / `window-visibility-changed` 门控**：

| 位置 | 周期 | 内容 |
|---|---|---|
| `src/pages/NetworkOptimizerPage.tsx:380` | 1000ms | `probeAll`（每 DNS 预设一次 `test_dns_latency`） |
| `src/pages/TimeSyncPage.tsx:81` | 1000ms | `setNow(new Date())` 整页重渲 |
| `src/pages/TimeSyncPage.tsx:166` | `POLL_INTERVAL_MS` | `fireBatch`（每服务器 `ntp_query`） |
| `src/pages/OverlayPanelPage.tsx:369` | 1000ms | `get_overlay_hardware_data` |
| `src/pages/VerticalOverlayPage.tsx:338` | 1000ms | `setTick`（竖排面板） |
| `src/pages/CpuSchedulerPage.tsx:217` | 3000ms | `get_process_list` + 每进程图标 |
| `src/pages/MemoryCleanupPage.tsx:142` | 2000ms | `fetchMemoryData` |
| `src/pages/HardwarePage.tsx:501` | 2000ms | `fetchSensorData` |
| `src/pages/GameProcessOptimizePage.tsx:814` | 3000ms | `loadStatus` |
| `src/pages/AntiCheatOptimizePage.tsx:213` | 3000ms | `poll` |
| `src/pages/AudioEqPage.tsx:581` | — | 状态轮询 |
| `src/components/QqFeedbackCards.tsx:218` | 4000ms | `refresh`（3 个 invoke 并发） |
| `src/pages/DesktopLyricsPage.tsx:149` | 200ms | 2 次 `isCursorInWindow()` IPC |
| `src/components/ImmersiveLyricsView.tsx:225` / `src/components/KaraokeLyricsView.tsx:124` | 250ms | `checkActive` |

- **修复方案**：统一加「隐藏时跳过本轮」早退（**不降频、不销毁定时器**），恢复可见时立即补一次。
- **风险**：零（页面不可见时本就没有用户在看）。注意 `DesktopLyricsPage` / `VerticalOverlayPage` 是独立常驻窗口，`document.hidden` 对它们几乎恒为 false，需配合 Rust 侧多窗口可见性事件（见批 2）。

### B8 · 必要心跳（不动，仅加早退）

| 位置 | 周期 | 用途 |
|---|---|---|
| `src/components/ui/island-remote-bridge.tsx:293` | 1000ms | `syncAlive` watchdog |
| `src/components/ui/island-remote-bridge.tsx:304` | 500ms | 音乐进度推送 |
| `src/lib/rust-playback/audio-facade.ts:134` | 250ms | 播放 ticker |
| `src/pages/DynamicIslandWindowPage.tsx:291` | 1000ms | `island:alive` 心跳 |
| `src/pages/DynamicIslandWindowPage.tsx:311` | 200ms | 合成 `timeupdate` 派发 |
| `src/stores/music-store.ts:611` | 200ms | 已门控（`desktopLyricsVisible && !paused`） |

- **约定**：这些**不降频**，只允许在确认窗口不可见时早退。

### B9 · 音乐页每 5s 打印 JS 堆（确认，零风险）

- **证据**：`src/pages/MusicPage.tsx:3734-3744`，注释标「内存诊断（临时）」，每 5000ms `console.log('[mem] JS heap …')`。
- **修复方案**：删除。
- **风险**：零。

### B10 · mousemove 未节流（确认，收益中等）

- **证据**（均无 rAF 合帧）：`src/components/ui/dynamic-island.tsx:1029`、`:1695`、`src/pages/MusicPage.tsx:767`、`src/pages/CustomPage.tsx:312`、`:580`、`src/pages/AudioEqPage.tsx:308`、`src/pages/DisplayFilterPage.tsx:1772`、`src/components/GameLauncher.tsx:341`、`src/components/special/custom-color-picker.tsx:90`、`:124`、`src/pages/DynamicIslandWindowPage.tsx:150`。
- **正面范例**：`light-c-main/src/hooks/useGlassSpecular.ts:42` 用 rAF 合帧。
- **修复方案**：统一 `useRafThrottle`。
- **例外**：`dynamic-island.tsx:1029` 的拖拽必须每帧同步，**不节流**。
- **风险**：低。需逐个确认拖拽类交互不受影响。

### B11 · CSS infinite 动画无可见性门控（确认）

- **证据**：`src/components/VinylDisc.tsx:78`、`:98`（`vinylGlowBreath` 5s + `vinylSpin` 24s）、`src/components/ui/border-beam.tsx:28`、`src/pages/CustomPage.tsx:102`、`src/pages/HardwarePage.tsx:129`、`src/pages/MusicPage.tsx:970`（`dynamicBg` 8s 渐变）、`:1327`。
- **修复方案**：由 `body[data-window-hidden]` 切换 `animation-play-state: paused`（`main-layout.tsx:175-217` 已有 `contentVisibility` 先例）。
- **风险**：零（隐藏时本就不可见）。

---

## C. 已有可复用范例（不另造轮子）

| 范例 | 位置 | 可复用点 |
|---|---|---|
| WebGL rAF 暂停/恢复 | `src/components/ui/MRBackground.tsx:256-336` | `stopLoop/startLoop/handlePause/handleResume` + `pauseOffset` 时间轴补偿；双事件源（`visibilitychange` + Rust 事件） |
| 轮询隐藏暂停 | `src/pages/SensorMonitorPage.tsx:484-523` | 隐藏时 `clearInterval` + `body.contentVisibility:hidden` + `visibleRef` 守卫，恢复时重拉并重建轮询 |
| 遮挡误判防护 | `src/components/ui/main-layout.tsx:175-217` | 隐藏前先向 Rust 核实 `isVisible/isMinimized` |
| rAF 早退 | `src/components/SpectrumScene.tsx:631-637` | `if (!activeRef.current \|\| document.hidden) { raf = 0; return; }` |
| 轮播跳过 | `src/contexts/background-context.tsx:519-521` | interval 内 `if (document.hidden) return` |
| 按 label 设内存等级 | `src-tauri/src/lib.rs:319-352` `set_webview_memory_level(app, label, low)` | **已是泛化实现**，可直接给灵动岛 / 竖排窗口复用 |
| 播放态启停 rAF | `src/components/KaraokeLyricLine.tsx:88-134`、`src/components/desktop-lyrics/LyricsCanvas.tsx:122-139`、`src/hooks/useDesktopLyricsSync.ts:187-202` | 直接写 `style` 不走 React state |

> 现状缺口：`src/hooks/` 下**不存在**统一的可见性 hook——`main-layout.tsx` / `MRBackground.tsx` / `SensorMonitorPage.tsx` 各自手写了三份重复实现。

---

## D. 明确不做（收益不抵风险）

| 项 | 理由 |
|---|---|
| 改 `MAIN_BROWSER_ARGS` 的后台节流 flag / 遮挡计算 | `lib.rs:110-113` 注明托盘后台音乐播放依赖；删除后隐藏窗口定时器被节流到 1s，歌词推进 / 远程控制 / 剪贴板心跳全部受影响 |
| 降频 7 处进程枚举循环 | `game_mode.rs:540`(3s)、`game_filter.rs:865`(2s)、`game_win_key.rs:162`(2s)、`optimization.rs:1994`(2s)、`optimization.rs:2191`(5s)、`game_process_optimize.rs:616`(5s)、`anticheat.rs:395`(5s)；多数仅功能启用时运行，降频会让游戏模式 / 滤镜 / ACE 检测滞后 |
| `autoclicker.rs:170` 8ms 自旋、`audio_engine.rs:820` 1ms 忙循环 | 仅功能开启时存在；自旋本身是点击精度语义 |
| 降低可见页面的轮询频率（1s → 2~3s） | 用户正在看时刷新率下降属可见行为变化 |
| 移除玻璃模式 `url(#filter) blur(2px)`（`dynamic-island.tsx:1773`） | 视觉差异明显，属产品决策而非性能优化 |

---

## E. 分批实施

### 批 1 · 零风险（纯删除 / 加 hidden 早退）—— 已完成

1. A1 删除 5 段调试采集 ✅
2. B1 删除诊断 rAF 与 warn；B9 删除 5s heap log ✅
3. B6 更新进度定时器改为按需启停 ✅
4. B7 各页轮询加 hidden 早退（不降频、不销毁定时器）✅
5. B11 CSS infinite 动画隐藏时 `paused` ✅
6. A5 `get_all_sensors` 加 500ms TTL 缓存 ✅

验证：`cargo check` 通过、`npm run typecheck` 通过、改动文件 `eslint` 无新增问题。

### 批 2 · 低风险架构项 —— 已完成（含 3 处偏离，见下）

1. 新建 `src/hooks/use-window-visible.ts`：模块级单例 store（`useSyncExternalStore` + 同步读值 `isWindowVisibleNow()`）；双源 = `visibilitychange` + Rust `window-visibility` 事件；只在 hidden 方向向 Rust 核实 ✅
2. Rust `lib.rs` 新增 `emit_window_visibility(app, label, visible)`（状态翻转才 emit，payload `{label, visible}`），复用 `set_webview_memory_level`；`window-visibility-changed` 保持不动。调用点：`island_window.rs` show/hide、`vertical_overlay.rs` show/destroy、`set_lyrics_webview_memory_level` ✅
3. A2/A3/A4 单一生产者：`WM_TIMER` 改读快照（去掉自重装 `SetTimer`）、删除 `vertical_overlay.rs` 的第二个 1s 采集线程、竖排数据推送改由 poller 统一 emit ✅
4. B2 灵动岛 tick 合并为单次 IPC（新增 Rust 命令 `island_cursor_probe`）+ `isWindowVisibleNow()` 早退；B3 定位兜底常规周期只花 1 次 IPC ✅
5. B4 `useSongLevels` 改 ref 直写（**保持满帧，不锁帧**）+ hidden 早退 ✅
6. B10 新建 `src/lib/raf-throttle.ts`，应用到 7 处 mousemove ✅

**偏离说明**

- **tick 仍为 60ms**（计划是放宽到 100ms）：岛刚被要求不得降帧，hover 判定放宽会增加「光标已到但仍穿透」的窗口。IPC 已从每 tick 2 次降为 1 次 + 窗口隐藏时整体停表，收益已拿到。要再省可改 `DynamicIslandWindowPage.tsx` 的 `setInterval(..., 60)` 常量。
- **未缓存 `getBoundingClientRect()`**：岛体矩形随展开/收起动画变化，缓存会让 hover 判定读到旧矩形；该调用无 IPC 开销，收益小于风险。
- **poller 自适应间隔未做**：录制器（`hardware_report::start_recording`）在 `lib.rs` setup 中无条件启动且无开关，只要录制保持 1s 采样，poller 就无法降频。该项取决于批 3 的录制决策。
- **B10 跳过 3 处拖拽几何 handler**：`GameLauncher.tsx:341`（卡片缩放）、`CustomPage.tsx:312/580`（卡片拖动）、`dynamic-island.tsx:1029`（岛拖动，需每帧同步）——rAF 合帧会让松手瞬间的最终位置差一帧。

验证：`cargo check` 通过、`npm run typecheck` 通过、改动文件 `eslint` 无新增问题。

### 批 3 · 需产品决策 —— 已决策并落地

| 项 | 决策 | 落地 |
|---|---|---|
| 硬件录制是否跟随空闲降频 | **维持 1s** | 不改。poller 恒 1s，A2 的自适应间隔因此不做（录制器无开关且常驻） |
| 沉浸波纹是否随播放暂停而停 | **保持现状** | 不改。仅保留批 1 加的「窗口隐藏时不生成」 |
| EcoQoS 是否改为「所有常驻窗口均不可见才开」 | **改** | `lib.rs` 新增 `RESIDENT_WINDOWS` + `any_resident_window_visible` + `refresh_efficiency_mode`；`emit_main_visibility` / `emit_window_visibility` 都改调它。开启方向保留 3s 延时，关闭方向立即生效 |
| Win32 悬浮框 500ms GDI 重绘降到 1s | **降到 1s** | `overlay_panel.rs` 建窗 `SetTimer(hwnd, 1, 1000, None)`，与 poller 采集周期对齐 |

验证：`cargo check` 通过。

---

## F. 验收方法

### 基线采集（改动前后各一次，场景固定）

| 场景 | 说明 |
|---|---|
| ① 主窗最小化 + 桌面岛开 + 播歌 | 最典型的高负载后台场景 |
| ② 主窗最小化 + 全部悬浮窗关 | 验证 A2 无消费者降频 |
| ③ 主窗可见停在音乐页 | 验证前台路径无回归 |

采样命令（PowerShell，60s 取均值）：

```powershell
Get-Counter '\Process(nexbox)\% Processor Time' -SampleInterval 1 -MaxSamples 60
Get-Process nexbox, msedge, NexBoxMonitor | Select-Object Name, Id, CPU
```

### 行为回归清单（每批必跑）

- 歌词推进与桌面歌词同步
- 岛 hover / 穿透 / 展开 / 拖拽
- 剪贴板同步
- 远程控制（安卓端）
- 硬件页与悬浮框数字刷新率
- `hardware_data.jsonl` 曲线连续性

### 编译验证

```bash
cargo check          # 在 src-tauri/
npm run typecheck
npm run lint
```

### A6 副作用确认

单生产者后网络速率数值会变化，需与任务管理器网络页对照，确认「更准」而非「变错」。
