# 视频背景帧解码 → 侧边栏透镜折射 方案

日期：2026-12-31
状态：待评审（未开始实现）

## 1. 目标

视频背景（`bg_mode == "dynamic"`）下，侧边栏选中/拖拽透镜（`MARK_NAV_LENS`）的表现与图片背景一致：

- 透镜体折射**真实视频帧**（不是程序化色块、不是上一帧透镜的反馈拖影）；
- 图标主题色染色、色散边缘与图片背景一致；
- 不引入明显卡顿（CPU/GPU 增量可控），不花屏。

非目标：不改图片/预设壁纸路径；不改 Rune 框架本身。

## 2. 为什么现在做不到

- 图片背景：`sync_lens_bg` 把壁纸像素转成 `LensBgTex`，`glass.rs` 上传为 `lens_bg` 纹理，shader 走 raw 路径（`glass()`）折射。
- 视频背景：`main_layout.rs` 用 `rune::Player` 播视频，经 `el().video(&player, SurfaceFit::Fill)` 走 Rune 原生视频 surface（独立 swapchain），**画面不进 Rune render target**：
  - `site.backdrop` / `MARK_NAV_BG_PROBE` 拷贝拿不到视频帧，只能读到 retained paint 里上一帧透镜自己的输出 → 反复折射成粉色涂抹反馈；
  - `capture_subtree_with("bg-dynamic-video")` 抓帧太贵且抓不到正确画面（已试，回退）。

## 3. 方案选型

### 方案 A（推荐）：独立第二路低开销解码 → `lens_bg`

- 由应用自己用 Windows Media Foundation `IMFSourceReader` 打开同一视频文件，**单独**解出低分辨率、低帧率帧序列，写入 `s.lens_bg`。
- 透镜无需改 shader：`lens_bg` 有值 → `bg_valid=true` → 自动走图片背景同一套 `glass()` 折射 + 内容染色。
- 与 Rune `Player` 播放互不干扰（同一文件只读共享，解码参数独立）。

### 方案 B（不推荐）：替换 Rune 视频播放器

自解码同时负责背景显示 + 透镜帧源，彻底统一但改动大、要重写视频播放/滤镜/淡入生命周期，风险高。

### 方案 C（兜底）：静态首帧/缩略图

用 `dynamic_bg_thumb` 当 `lens_bg`：零开销但透镜内是静止图，运动视频下明显穿帮，只适合作为 A 失败时的降级。

## 4. 方案 A 详细设计

### 4.1 新模块 `video_frame_feed`（放在 `desktop/apps/desktop/src/shell/`）

职责：管理一路 MF 解码线程，持续产出最新 RGBA 帧。

- 接口：
  - `start(path: String, max_edge: u32, target_fps: f32)`
  - `stop()`（切背景/关悬浮/退出时调用）
  - `set_active(bool)`（是否有人需要折射帧：玻璃开 + 侧边栏可见；不活跃时把解码降到 1fps 或暂停）
  - `latest() -> Option<Frame { seq, width, height, rgba: Arc<[u8]> }>`（主线程 poll 非阻塞取最新）
- 线程模型：
  - 独立线程 + `CoInitializeEx(MTA)`，内部循环读帧；用 `std::sync::mpsc`/`Mutex<Option<Frame>>` 交给主线程，**不回调主线程、不阻塞 poll**。
  - 目标参数：长边 ≤ 512（画面 512×288 左右），`target_fps` 默认 12；解码到帧后隔帧丢弃（或按时间戳采样）限帧，避免 60fps 全解。
  - 循环：读到 EOF 后 `SetCurrentPosition(0)` 重头开始；与 `Player` 不求严格同步（透镜区域小，时间差无感）。
- 格式转换：
  - `IMFSourceReader` 直接请求 `MFVideoFormat_RGB32`（让 MF 做 NV12→RGB）或自己接 NV12 做整型近似转换（推荐先 RGB32 简单验证；若驱动不支持再退回 NV12 手转）。
  - 输出 BGRX→RGBA（交换通道、A=255），必要时 `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING` 打开缩放。
- 失败降级：MF 打开失败 / 不支持的编码（webm 等）→ 立即停止并把状态标为不可用，`lens_bg` 保持 None ⇒ 透镜自动回退到当前程序化玻璃体，无回归。

### 4.2 接入点：`main_layout.rs`

- `background_tick` 动态视频生命周期处（`need_create` / `else` 分支）：
  - 创建 `Player` 的同时 `video_frame_feed::start(path, 512, 12.0)`；
  - 视频停止/切到图片/预设时 `video_frame_feed::stop()`；
  - 根据 `glass_on && 侧边栏可见 && !最小化` 调 `set_active`。
- 每帧 poll：`if let Some(f) = video_frame_feed::latest() { if f.seq != last_seq { 写 s.lens_bg = Some(LensBgTex{ signature:(seq, hash), width, height, rgba, opacity:1.0, brightness:1.0, contrast:1.0, saturation:1.0, blur: s.glass_blur.max(bg_blur) }) } }`
  - 视频层自身已套 `apply_bg_blur/bg_bri/bg_con/bg_sat`，所以 `lens_bg` 的调整参数保持中性（1.0），避免二次滤镜。
  - `blur` 用 `s.glass_blur.max(bg_blur)` 与图片路径公式一致。
- `sync_lens_bg`：动态视频期间不 take/覆盖 `lens_bg`（只由 `video_frame_feed` 写入）；离开动态模式时走原有清理逻辑。

### 4.3 `glass.rs`

无需改动逻辑：`lens_bg` 有值即走 raw `glass()` 折射与内容染色。需确认点：

- 同尺寸帧更新走 `same_size` 原地 `upload_rgba_rows`（不重建纹理/不 bump `bind_gen`，bind group 缓存保持有效）；`signature` 每帧变化触发 preconv 刷新（`bg_key` 变化）——512 宽纹理 + 12fps 成本可接受，可视压测决定是否把 `blur` 预卷积降到 6fps。
- 保留内容染色的亮度过滤（处理部分页签捕获层不透明）。

### 4.4 性能预算

| 项 | 预算 |
| --- | --- |
| 解码分辨率 | 长边 ≤ 512（512×288，RGBA 约 0.56MB） |
| 帧率 | 12fps（透镜悬停/拖动时）；空闲降到 1fps 或暂停 |
| 单帧成本 | 硬解 MFT + RGB32 读回，CPU 转换 < 4ms（单线程） |
| 带宽 | 上传 ≈ 0.56MB × 12 ≈ 7MB/s（同尺寸原地写） |
| 主线程 | 仅 poll 取 `Option<Frame>` + 一次 upload，无阻塞、无 capture 回读 |

### 4.5 风险与对策

- **编码支持**：MF 只覆盖 mp4/mov/wmv 等；webm 等原本 Rune `Player` 也走 MF，支持集合一致，失败即降级。
- **COM 线程**：解码线程独立 MTA 初始化；Windows 上 `windows` crate 需开 `Win32_Media_MediaFoundation` + `Win32_System_Com` feature。
- **与 `Player` 同时读文件**：只读共享（`FILE_SHARE_READ`），MF 默认允许；若个别文件占用冲突则降级。
- **CPU 常驻**：未开启玻璃/侧边栏不可见/最小化时不抓帧（`set_active(false)` 暂停解码）。
- **花屏**：不做任何 framebuffer 采样，无 retained-paint 反馈；帧数据全程 CPU 拷贝，不存在 surface 同步问题。

## 5. 里程碑

1. **P1 帧通道**：`video_frame_feed` 用 MF 解 512 宽 RGB32 → 主线程每帧写入日志/调试计数（先不接透镜），确认 12fps 稳定、CPU 增量 < 2%。
2. **P2 接入透镜**：动态视频时写入 `s.lens_bg` + `sync_lens_bg` 保留逻辑，验收折射实时视频帧。
3. **P3 性能/生命周期**：空闲降频、切背景/关玻璃/最小化停止解码；开关切换无泄漏。
4. **P4 回归**：图片/预设背景、纯色背景、无视频文件、损坏文件逐项回归。

## 6. 验收标准

- 视频背景滑动侧边栏透镜：透镜内为清晰视频帧折射 + 主题色图标，无粉色涂抹、无反馈拖影；
- 12fps 下拖动/悬停流畅，任务管理器 CPU 增量 ≤ 3%（1080p 视频、512 宽抓帧）；
- 关闭玻璃/切换回图片背景/关闭动态背景后解码线程停止（线程数回落）。
