# 液态玻璃（Liquid Glass）全界面卡顿 —— 性能分析、排查与优化方案

> 结论先行：**这不是「5060 带不动毛玻璃」的问题，而是实现层面把「实时 backdrop blur」当成了普通样式在用。**
> 当前实现下，开启 `liquid-glass-enabled` 会让主窗口里出现**几十到上百个独立的实时背景模糊记录**，并且这些记录会在**几乎每一次交互、滚动、悬停、乃至背景动画的每一帧**被整批重算。
> 5060 的单次模糊毫无压力，但「每帧 N 个区域 × 7 级 mip 金字塔 × 多次 render pass split/copy + 4 层 inset 阴影 + 色彩矩阵合成」叠加起来，帧时间会被放大到肉眼可见的卡顿。
>
> 本文只做分析与方案，**不修改任何代码**。代码位置均以 `D:/NexBox/desktop/` 为根；引擎侧以 Cargo 锁定的 `rune` rev `fe9b5cf` 为准。
>
> **已确认的关键事实：同一台机器、同一套视觉、同样的场景（含 MR/动态视频背景、最大化/高 DPI、每卡 `backdrop-filter`），旧版 React/WebView2 完全不卡，只有 Rune 版卡。**
> 这排除了「显卡算力」「设计用量」「使用场景」三类原因，把问题 100% 锁定在 Rune 自绘管线与 Chromium 合成器的机制差异上——详见 **3.5 节**。

---

## 1. 一句话诊断

卡顿 = **模糊记录数量爆炸** × **重算频率过高** × **单条记录区域过大** × **附加玻璃层（阴影/发光/透镜）** × **可能的引擎路径退化/后端选择问题**。

下面每一条都给出机制、代码位置、为什么 5060 也会卡、以及如何验证。

---

## 2. 液态玻璃的实现链路（代码地图）

NexBox 的 Rune 前端是纯 Rust 自绘 UI（wgpu/DX12），玻璃不是 CSS，而是引擎的 `El::backdrop_blur(BackdropBlur)` 效果。开启 `liquid-glass-enabled` 后，变化的不只是「卡片变透明」，而是整条渲染链路上多出五类工作：

### 2.1 开关与参数

| 位置 | 说明 |
|---|---|
| `apps/desktop/src/state.rs:232` | `glass_on` 读取设置 `liquid-glass-enabled`，默认 `false` |
| `apps/desktop/src/state.rs:233` | `glass_blur` 读取 `liquid-glass-blur`，默认 **5.0**（设置页滑块范围 1.0–10.0） |
| `apps/desktop/src/state.rs:301` | `Pal::new(dark, accent, glass_on, glass_blur)`：`glass_on` 会影响大量控件的配色分支 |
| `crates/nexbox-rune-base/src/theme.rs:143` | 下拉/弹层模糊 `dropdown_blur_pt = glass_blur.max(14.0)`（**至少 14pt**，比卡片大近 3 倍） |
| `apps/desktop/src/shell/main_layout.rs:697-707` | 每 0.5s 从 store 同步开关/半径，变化时 `changed = true` 触发重建 |

### 2.2 每张玻璃卡片（最大的记录来源）

`apps/desktop/src/widgets/mod.rs:43-102` 的 `liquid_glass_card`：

- `:70-73` `.continuous_corners()`（squircle 超椭圆圆角）+ 半透明填充；
- `:89-92` **`BackdropBlur::new(effective_blur.max(1.0)).saturate(1.3)`** —— 每个卡片一个实时 backdrop blur + 一个 5×4 色彩矩阵（saturate）；
- `:96-99` 子节点 `glass::glow_border_overlay(...)`：135° 8 段渐变描边 + `.cache()`（**每张卡一张离屏缓存纹理**）；
- `:219` / `:231` 菜单项在 `glass_on` 时也各带一个 `backdrop_blur(glass_blur)` + glow 层。

全仓库 `liquid_glass_card(` 调用点 **164 处**（`apps/desktop/src` 下），绝大多数在列表/循环里，单页实例数可达 **10–40+**。

### 2.3 控件级玻璃（记录数爆炸的第二个来源）

`glass_on` 打开后，一批原本纯色/描边的控件会「升级」为实时 backdrop blur：

| 位置 | 控件 | 模糊 |
|---|---|---|
| `ui/button.rs:108-121` + `glass.rs:932-949` | **所有 `BtnVariant::Outline` 按钮**在 glass_on 时变成 `glass_button_surface` | `12pt + saturate(1.3)` + 4 层 inset 阴影 |
| `ui/tabs.rs:85` | 带框 Tab 栏 | `glass_blur` + glow overlay |
| `ui/select.rs:94` | 下拉选择器 | `glass_blur + saturate(1.25)` |
| `widgets/mod.rs:219` | 下拉菜单项 | `glass_blur` |
| `ui/slider.rs:189` | 滑块**按下态** thumb | `2pt + saturate(1.2)` |
| `ui/modal.rs:66, 209-213` | 模态遮罩 + 弹层 | `glass_blur` / `12pt + saturate(1.3)` + 4 层 inset 阴影 |
| `shell/title_bar.rs:156` | 标题栏窗口按钮 | `glass_blur + saturate(1.3)` |
| `shell/sidebar.rs:1093` | 侧边栏面板 | `glass_blur` |

`BtnVariant::Outline` 在表格/列表/设置页非常密集（每行操作按钮），这是**单页 blur 记录数从个位数涨到几十上百**的主要原因。每个记录都要单独占一块金字塔 tile、单独一次 uniform 写入、单独一次 composite 绘制。

### 2.4 侧边栏导航透镜与开关透镜（自定义 Compositor）

- `shell/sidebar.rs:1057` 导航高亮条用 `glass::lens_slot(..., MARK_NAV_LENS)`；
- `ui/theme_switch.rs:126` **每一个开关**都用 `lens_slot(..., MARK_SWITCH_LENS)`；
- `crates/nexbox-rune-base/src/glass.rs:52-358` 的 `LENS_WGSL`：`fs_main` 调用 `glass(p0)`、`glass(p0+part)`、`glass(p0-part)`，每次 `glass()` 做 13 次 `backdrop()` 采样 → **每像素最多 39 次纹理采样**（raw 背景路径下每次都是 `textureSampleLevel`）；
- `glass.rs:566-878` `LensCompositor::render`（`app.rs:113` 全局注册的 `.compositor(...)`）每帧都会：
  - `:598-603` 新建一个 `HashMap` 收集 effect site；
  - `:678-719` 为每个 slot 手写 288 字节 uniform 并 `write_buffer`；
  - `:724-830` 背景/内容纹理变化时整图 `write_texture`；
  - `:850-877` `draw_with` 闭包里 **每个 site 每次 render 都 `device.create_bind_group`（:855）**，且 `:852` 用 `jobs.iter().find` 线性查找。
- `sidebar.rs:438-440` 透镜弹簧动画期间每 **16ms** 唤醒一次（60fps），会驱动**整窗重绘**；
- `sidebar.rs:443-520` 导航内容折射纹理：`capture_subtree_with("nav-visuals", scale(2.0))` 捕获整棵子树为 RGBA 并上传（变化时 + 0.7s 节流），属于 CPU/上传侧开销。

### 2.5 引擎侧 backdrop blur 的成本模型

`rune-render-fx/src/backdrop_blur.rs:1-7` 注释给出了机制：

- 同一 render pass 内相邻的 `KIND_BACKDROP_BLUR` 记录**合批**（`MAX_BATCH_MEMBERS = 32`，`plan.rs:17`），共享一次 render pass split、一次背景拷贝、一张打包的 7 级 mip 金字塔（down/up 共约 13 个 pass，每个 pass 只画各自的 tile）；
- 合批条件（`plan.rs:1-6`）：batch 领头记录与候选记录之间**不能有会写入候选 blur 区域的绘制**，否则另起 batch；
- **整帧复用条件**（`prefix.rs:575-637` `whole_pass_cached_blur_epoch`）：仅当 `blur.batches.len() == 1`、前缀签名未变、已确认驻留等全部满足时，才允许跳过 split 与 downsample/upsample；
- **带 filter（`saturate`）的记录**（`filter.rs:1-7`）：走独立的 `FILTER_COMPOSITE_WGSL` 管线与动态 uniform 槽，plain blur 才有「零额外 buffer/bind group」的预编译快路径；
- split 会走 `pass/split.rs:398-423`：按 `regions` 把当前 render target 拷贝到 pooled backdrop 纹理（`RenderPassBlit` 或 `CopyTexture` 回退），失败时 `draw.rs:760` 会打印 `rune: backdrop_blur degraded to fill-only (split failed ...)`。

**这意味着：**
- 单条记录不贵；**记录的「数量 × 分散程度」**决定 split 次数与金字塔 pass 数；
- **只要前缀（blur 之前的画面）每帧在变，金字塔缓存就必然失效**，每帧重算整条链；
- 记录之间如果夹杂会写入 blur 区域的绘制（典型：卡片之间有重叠、滚动内容、动画元素、hover 高亮），合批会被打断 → 多 batch → 多次全屏级拷贝 + 多套 mip pass。

---

## 3. 卡顿的可能成因（按影响排序）

### C1. blur 记录数量与分散度（首要嫌疑）

- 页面 = 侧边栏 + 标题栏 + N 张 `liquid_glass_card` + M 个 Outline 按钮/菜单项/下拉/Tab + 开关透镜。
- 单个 batch 最多 32 条；一旦记录被中间绘制隔开（卡片内部内容、相邻卡片重叠、列表行交替），就拆成多个 batch。
- 每个 batch 至少一次 split（拷贝当前画面到 backdrop 纹理）+ 7 级 down/up pass（约 13 个 render pass）+ 每条记录一次 composite draw。
- **为什么 5060 也卡**：这不是算力问题，而是**每帧的 pass 数、拷贝次数、同步/状态切换次数**问题；D3D12 上频繁 pass split/拷贝 + 小尺寸 pass 的固定开销远大于纯像素计算，帧时间随 batch 数线性增长。

### C2. 每帧全量重算（第二大嫌疑，且常常和 C1 叠加）

以下任一情况都会让「背景前缀」每帧变化，使 blur 缓存 100% 失效：

1. **MR 律动背景**（`main_layout.rs:394-430`）：4 个占窗口 85% 的径向渐变 blob，每个还带 `.blur(36.0)` 的 layer blur；`:919-922` 在 `mr` 模式下每 **33ms** 唤醒并 `changed = true` → 常驻 30fps 全屏重绘 + 4 个全屏级 layer blur。**与实时玻璃叠加是灾难组合**。
2. **动态视频背景**（`main_layout.rs:527-547`）：每帧视频帧刷新 → 全窗重绘。
3. **背景交叉淡入**（`main_layout.rs:343-392`）：切图后 0.5s 内每帧重绘，且 `bg_blur > 0` 时壁纸层走 `.blur()` layer blur（`apply_bg_filters`，`:323-338`）。
4. **首页常驻动画**（`pages/home/mod.rs:891-899`）：`needs_anim_frame` 为真时每 50ms 唤醒并 `changed = true`。
5. **侧边栏透镜弹簧**（`sidebar.rs:438-440`）：悬停/切页/拖拽期间 60fps 整窗重绘；**注意：它位于所有卡片之前绘制**，属于 backdrop 前缀，前缀一动全部卡片 blur 失效。
6. **开关透镜动画**、hover 过渡、滚动条、滚动（滚动时卡片位置每帧变，tile 全部重排）。
7. **滚动本身**：滚动容器（`main_layout.rs:588-608`）移动卡片，每帧 blur 区域坐标变化 → 每帧 split + 重建金字塔。

### C3. 单条记录面积过大

- 大卡片（整列/半屏，如 `audio_eq`、`cpu_scheduler` 的外层卡）、模态弹层（`ui/modal.rs` 全屏遮罩 + 12pt 模糊）、最大化窗口、高 DPI 缩放（像素面积 × scale²）。
- 金字塔 level 0 面积按 tile 打包；大 tile 让每个 mip pass 的像素量接近全屏，7 级下来读写带宽很高。

### C4. `saturate(1.3)` 色彩矩阵

- `widgets/mod.rs:90`、`glass_button_surface`、`title_bar`、`select`、`modal` 全部带 `.saturate(...)`。
- 按 `filter.rs:1-7`，带 filter 的记录**不走 plain 预编译快路径**：需要懒分配 `BackdropFilterGpu`、每条记录一个动态 uniform 槽、每帧写入、独立 composite 管线；每条记录的合成着色器还要做 sRGB 编解码 + 5×4 矩阵。
- 视觉上饱和度 +30% 完全可以用 tint 颜色近似，收益/风险比很高。

### C5. 玻璃的附加绘制（非 backdrop blur 本身）

- **4 层 inset box-shadow**（`glass.rs:882-892`，`glass_card` / `glass_button_surface` / modal / 岛）：在 uber shader 内逐像素做 SDF + 高斯近似，每个实例一层，覆盖整个卡片面积。大卡片 × 4 层是实打实的填充率成本。
- **glow 描边层**（`glass.rs:977-1000`）：每张卡一个 `.cache()` 子层 → 一张卡片尺寸的离屏纹理（显存 + 每帧一次合成 blit），尺寸变化/首次绘制时重建。
- **squircle SDF**（`.continuous_corners()`）：每像素 `pow/sqrt` 组合，比普通圆角贵。
- **半透明混合**：玻璃填充 alpha < 1，无法走不透明快速路径。

### C6. 侧边栏 / 开关透镜的固定每帧成本

- `LensCompositor::render` 每帧 `HashMap` 分配、每 site `create_bind_group`、`jobs.iter().find` 线性查找、每 site 写 uniform；
- 开关多时（设置页 16+ 处玻璃调用、几十个开关），每个开关都是一个 effect site + 39 采样/像素的着色器；
- 每 0.7s 节流的 `capture_subtree_with` 会在 UI 线程做 2x 像素转换与 RGBA 拷贝。

### C7. 引擎路径退化 / 环境问题（需实测排除）

- **适配器选择**：`WGPU_POWER_PREF` / `WGPU_ADAPTER_NAME` 未设置时由 rune 自动选择；若选到核显（iGPU）或软件适配器（WARP），backdrop blur 会慢一个数量级。5060 机器上尤其要确认不是走核显。
- **split 失败退化**：`draw.rs:760` 的 `degraded to fill-only (split failed ...)` 一旦出现，说明模糊路径已退化，可能伴随额外重绘或视觉异常；用 `RUNE_GPU_LOG=1` 抓。
- **拷贝路径回退**：`pass/split.rs:413-421` 在 `RenderPassBlit` 不可用时回退 `CopyTexture`，D3D12 上拷贝带宽/同步成本更高。
- **present/同步策略**：`app.rs:117` `resize_sync(ResizeSync::Off)`、`app.rs:111` `srgb_blend(true)`（blur 合成路径含 sRGB 编解码）；`RUNE_VSYNC` 可影响帧节奏。
- **多窗口争用**：动态岛、桌面歌词、悬浮框等独立窗口也在绘制；音乐播放时频谱 25Hz / 进度 4Hz 会持续驱动它们。
- **调试构建**：`dev`/`dev-fast` 下工作区 crate 为 `opt-level = 0`（见根 `Cargo.toml`），CPU 侧 UI 录制/布局比 release 慢很多，会放大玻璃的每帧 CPU 成本。**性能结论必须用 release 或 `release-quick` 验证。**

### C8. 玻璃卡片祖先上的 layer 语义

- 项目已有明确注释（`main_layout.rs:582-585`）：祖先上的 `mask`/`opacity < 1` 会打开全窗口离屏层，强制复制镜像壁纸，并切断根壁纸上的 backdrop 采样；`glass_on` 时 `top_fade_enabled` 也会变化（`main_layout.rs:508`）。
- 任何加在玻璃卡片祖先上的淡入淡出/opacity 过渡/transform 缩放，都可能把整页变成离屏层：玻璃退化或每帧整层重绘。这是历史踩过的坑，需保持现状不回退。

### C9. 对照：为什么 React / WebView2 版不卡（关键旁证）

旧版（Tauri + WebView2 + CSS `backdrop-filter`）在**同一台机器、同一套视觉设计**下不卡，说明瓶颈不在 GPU 像素算力，而在 Rune 自绘管线与 Chromium 合成器的机制差异。逐条对照：

| 维度 | React / WebView2（Chromium viz 合成器） | Rune 自绘（当前实现） |
|---|---|---|
| 模糊归属 | 每个 `backdrop-filter` 元素是**独立合成层**（RenderSurface），模糊是该层一次离屏 pass，与页面内容绘制解耦 | 模糊是**当前 render pass 中间插入的一条记录**：必须 split 当前 pass → 拷贝已绘制像素到 backdrop 纹理 → 跑 mip 金字塔 → 回到主 pass 合成（`backdrop_blur/draw.rs` + `pass/split.rs`） |
| 缓存粒度 | **按层缓存**：卡片与背景不变时模糊纹理直接复用，别处动画（侧边栏、光标、hover）不导致它重算 | **按「前缀签名」缓存**：只有 `batches.len() == 1` 且 blur 之前的所有绘制签名不变才复用（`prefix.rs:575-637`）；侧边栏、标题栏、背景、滚动、任何前缀动画都会让**所有**卡片模糊失效重算 |
| 小半径成本 | Skia 按半径选降采样级别，5px 半径近似单次 draw 内完成分离高斯，**几乎不拆 pass** | 固定 7 级 mip 金字塔（down/up 约 13 个 pass），每级一个 render pass；5pt 小半径也要走完整流程，**固定开销与半径不成比例** |
| 滤镜链 | `blur(5px) saturate(1.3)` 在同一条 Skia 滤镜链里一次算完 | `saturate` 让记录离开 plain 快路径，走独立 `FILTER_COMPOSITE_WGSL` 管线 + 每条记录动态 uniform 槽 + 每像素 sRGB 编解码（`filter.rs:1-7`） |
| 记录数量 | 玻璃主要在卡片/按钮/下拉等少数语义类上；多个元素共享同一 backdrop root 时可复用背景抓取 | 移植时扩散到 Outline 按钮、菜单项、Tab 栏、select、滑块按下态、标题栏按钮、模态等（`button.rs:108-121`、`tabs.rs:85`、`select.rs:94`、`slider.rs:189`…），记录数远多于 React 版，且被中间绘制打散成多 batch（batch ≤ 32，`plan.rs:17`） |
| 重绘驱动 | 状态更新 → DOM 局部变更 → compositor **局部重绘**；CSS transform/opacity 动画在合成线程跑，不重绘内容层 | `poll` 返回 `changed=true` 就**整窗重绘**：整棵树重新录制 + 全部 blur 记录重建；透镜弹簧、hover、MR 背景都以整窗重绘为代价 |
| 进程/线程 | GPU 进程 + 合成线程 + 主线程分离，主线程忙不直接拖垮合成帧率 | UI 线程串行做输入/poll/布局/录制/编码提交；`LensCompositor` 还在每帧每 site `create_bind_group`（`glass.rs:855`） |

**结论：** React 版不卡，是因为 Chromium 把「模糊」做成了**按层缓存、低固定开销、与内容绘制解耦**的合成器操作；Rune 版则把它做成了**按前缀失效、多 pass、与整窗重绘绑定**的绘制记录。同一套视觉在两种架构下的每帧成本差一个数量级，与显卡强弱关系不大。

**已确认的场景条件（用户核实，无差异）：**

1. 同样的 **MR 律动背景 / 动态视频背景** 下，React 版依然不卡；
2. 同样的 **最大化 / 高 DPI** 下，React 版依然不卡；
3. React 版同样是「**每张卡各自一个 `backdrop-filter`**」，不是大容器一层玻璃。

**这条事实带来的关键推论：**

- 即使背景每帧全屏变化（MR/视频），React 版也必须每帧为每张卡重算模糊，却仍能流畅 → **5060 的像素算力足以承担「每帧 N 张卡的实时模糊」**；
- 因此 Rune 版卡顿不是「模糊算力不够」，而是**每条记录 / 每个 batch 的固定开销**（render pass split、全屏级拷贝、7 级 mip 多 pass、pass 边界同步）以及**缓存/重绘策略**（按前缀失效、整窗重绘）造成的；
- 排查与优化都应优先针对「**减少 pass/copy 次数与记录数**」，其次才是单像素成本（saturate、阴影、squircle）。若实测发现单卡 + 纯色背景 + 静止也卡，则直接指向引擎路径退化或常驻重绘（见 4.4 决策树）。

**对优化的启示：** 要追平 React 的体感，核心不是「把 GPU 模糊写得更快」，而是把 Rune 的模糊从「前缀失效 + 多 pass 记录」改造成「**按层缓存 + 低固定开销 + 不随整窗重绘**」——对应 P1-1（预模糊背景纹理）、P0-2（控件去 blur、减少记录）、P0-4（压掉驱动整窗重绘的常驻动画）。

---

## 4. 排查方向

### 4.0 已确认事实与收窄后的排查顺序

> ⚠ **已定位到代码级根因（见 4.5）**：`LensCompositor` 未实现 `draws_own()` / `partial_frames()`，导致主窗口永久「每帧整窗重绘 + 禁用 ScrollBlit / copy-ring / 静止跳过」；开玻璃后叠加 lens markers 与 `effect_backdrop` 拷贝。下面决策树用于验证与补充定位，不替代 4.5 的结论。

既然「同场景 React 不卡、只有 Rune 卡」，排查不再需要怀疑硬件和设计，按下面决策树走一遍即可定位到具体层面：

```
Step 0  构建类型：用 release / release-quick 复现（dev 工作区 opt-level=0，CPU 侧会被放大）
Step 1  环境核对：适配器 = 5060？RUNE_GPU_LOG=1 有无 degraded / split failed？WGPU_POWER_PREF 对照
Step 2  静止测试：打开任意玻璃页面不动，看 GPU 3D 占用 / 是否持续重绘
          ├─ 静止仍高占用 → 常驻重绘或引擎退化（查 4.2 日志 + 代码里 wake_after / changed）
          └─ 静止正常 → 继续
Step 3  单卡对照：页面只留 1 张玻璃卡（A8），纯色背景（A6）
          ├─ 单卡 + 纯色 + 静止就卡 → 单条记录的固定开销/引擎路径异常（查 split/CopyTexture/适配器）
          └─ 单卡不卡 → 继续
Step 4  数量阶梯：1 → 4 → 8 → 16 → 32 → N 张卡（A8），记录帧时间拐点
          ├─ 随数量线性恶化 → 记录数 / batch 拆分（P0-2、P0-3、P1-3）
          └─ 数量影响小 → 继续
Step 5  背景对照：纯色 vs MR 律动背景 vs 动态视频（A6）
          ├─ 只有动态背景才卡 → 前缀每帧失效（P0-4、P1-1）
          └─ 都不卡 → 继续
Step 6  交互对照：hover / 滚动 / 切页 / 开模态
          ├─ 交互才卡 → 整窗重绘 + 透镜/过渡（P0-4、P0-5、P1-1）
          └─ 仍不卡 → 回头查是否同时开了音乐/多窗口（C7）
Step 7  细节归因：A1 去 saturate、A3 控件去 blur、A4 去 glow、A7 窗口/半径
```

> 经验判断：React 在「每帧变化背景 + 每卡 backdrop-filter」下都能流畅，说明 5060 的像素算力足够；Rune 版更可能卡在 **Step 4（记录数 → batch/pass/copy 次数）** 或 **Step 5/6（前缀失效 + 整窗重绘）**，而不是 Step 7 的单像素成本。

### 4.1 先分清是「静止就卡」还是「交互/滚动才卡」

| 场景 | 观察 | 指向 |
|---|---|---|
| 打开任意页面静止不动 | GPU/CPU 占用是否仍高、是否持续 30/60fps 重绘 | C2（常驻动画/轮询）、C6、C7 |
| 鼠标划过界面（hover 动画） | 帧时间尖峰 | C2（透镜/过渡触发整窗重绘）、C1 |
| 滚动页面 | 明显掉帧 | C1 + C3（每帧 tile 重排 + split） |
| 切换页面/打开设置 | 卡一下 | C1（记录多）+ C5（cache 重建） |
| 仅最大化窗口/高 DPI 时卡 | 与窗口像素数相关 | C3 |
| 切到 MR / 动态视频 / 轮播背景才卡 | 背景动画叠加 | C2 |
| 音乐播放时更卡 | 多窗口/频谱驱动 | C7 |

建议每档都记录：**帧时间（PresentMon）**、任务管理器「GPU 引擎（3D / Copy / Video）」占用、进程 CPU 占用。

### 4.2 环境与引擎日志（零改代码）

1. **确认适配器与后端**
   - 任务管理器 → 性能 → GPU，确认 NexBox 进程用的是 RTX 5060 而非核显；
   - 可显式指定：`WGPU_ADAPTER_NAME=5060` 或 `WGPU_POWER_PREF=high`、`RUNE_GPU_BACKEND=wgpu` 对照；
   - `dxdiag` 确认驱动版本与 WDDM 版本。
2. **抓 rune 的 GPU 退化日志**
   - 设置 `RUNE_GPU_LOG=1`（`rune-render-core/src/lib.rs:1079`，任何非 `0` 值开启，输出到 **stderr**；release 是 GUI 子系统，需用 PowerShell 重定向捕获）：
     ```powershell
     $env:RUNE_GPU_LOG="1"
     Start-Process "D:\NexBox\desktop\target\release\NexBox.exe" -RedirectStandardError "D:\nexbox-gpu.log"
     ```
   - 关注关键字：`rune: backdrop_blur degraded to fill-only`、`backdrop_blur::draw::filter`、`split failed`、`NoPooledBackdrop`。
   - 应用自身日志：`%LOCALAPPDATA%\NexBox\logs\新境盒-rune.log`（`bootstrap.rs:138-143`）。
3. **帧耗时告警**：调试构建可设 `RUNE_PERF_WARN=1` 观察慢回调；`RUNE_PERF=1` 走 rune devtools 交互计时（非必需）。
4. **对比发布构建**：`cargo run --profile release-quick`（或正式 release）对比 dev，排除 `opt-level=0` 的 CPU 侧放大。

### 4.3 最小 A/B 实验（按信息量排序，均为临时改动、验证后还原）

| # | 实验 | 观察点 | 预期结论 |
|---|---|---|---|
| A1 | 把 `widgets/mod.rs:90` 的 `.saturate(1.3)` 去掉（保留 blur） | 帧时间变化 | 若明显改善 → C4（filter 路径成本/破坏快路径） |
| A2 | `liquid_glass_card` 强制 `disable_blur = true`（保留 tint/glow） | 帧时间变化 | 量化「backdrop blur 本身」占比，区分 C1/C3 与 C5 |
| A3 | 只让 `liquid_glass_card` 带 blur，`glass_button_surface` 与菜单项/tab/select 的 blur 全部去掉 | 帧时间变化 | 验证「控件级 blur 数量」是否为主因（C1） |
| A4 | 关掉 `glow_border_overlay`（`widgets/mod.rs:96-99`） | 帧时间/显存变化 | 验证 C5（cache 层 + 渐变描边） |
| A5 | 在静止页面临时禁用侧边栏 lens 的 `wake_after(16ms)` / 透镜动画 | 静止 GPU 占用 | 验证 C2-5（透镜动画驱动整窗重绘） |
| A6 | 背景切回纯色（`bg_mode = "none"`），再分别测 MR / 动态视频 / 轮播 | 帧时间对比 | 验证 C2 背景动画的放大倍数 |
| A7 | 窗口 1230×771 与最大化/4K 200% 对比；`liquid-glass-blur` 设 1 与 10 对比 | 帧时间随面积/半径的斜率 | 验证 C3 与 blur 半径影响 |
| A8 | 单页只保留 1 张玻璃卡片，逐步加回 | 帧时间阶梯 | 定位「记录数→batch 数」的拐点（是否卡在 32 条/batch 边界） |

### 4.4 建议补充的临时埋点（可选，验证后再决定是否保留）

- 每帧 `f.effect_slots()` 中 `KIND_BACKDROP_BLUR` 记录数、`blur.batches.len()`、实际执行的 split 次数与 mip pass 数（引擎已有 `encoded_passes` 计数，可在 release 下暴露到日志或角标）；
- 每帧 CPU 录制耗时 vs GPU 提交耗时；
- `LensCompositor::render` 的 site 数与耗时。

### 4.5 已定位的代码级根因（实证结论）

> 本节是对 Rune 引擎（rev `fe9b5cf`）与 NexBox `LensCompositor` 的逐行核对结果。**这不是「玻璃画得慢」，而是 `LensCompositor` 没有按 Rune 的 `Compositor` 契约实现快速路径，导致整个主窗口永久处于「每帧整窗重绘 + 禁用所有局部优化」模式。**

#### 根因 A（主因）：`LensCompositor` 只实现了 `render`，其余契约方法全走默认值

`desktop/crates/nexbox-rune-base/src/glass.rs:566-878` 的 `impl Compositor<S> for LensCompositor<S>` 只有 `fn render`。对照 `rune-host/src/compose.rs:71-190` 的默认实现：

| 方法 | 默认值 | 实际影响 |
|---|---|---|
| `draws_own()` | **`true`** | 见下方 A1~A4 |
| `partial_frames()` | **`false`** | 见下方 A2 |
| `animating()` | `false` | 正确（动画靠 `wake_after` 驱动） |
| `release_gpu()` / `trim_caches()` | no-op | 见根因 D |

引擎侧判定链（`rune-host/src/window/host/render/prepare.rs`）：

1. `is_compositor_active(app)`（`:23-27`）= `has_compositor() && (draws_own() || has_compositor_markers())` → **恒为 `true`**。
2. `:263` `else if compositor_active && !host.app.compositor_partial_frames() { Some("compositor") }` → **`whole = Some("compositor")`，每一帧都是整窗绘制**，`partial-damage` 永不生效。
3. 连带被禁用的快速路径（都带 `!compositor_active` 条件）：
   - `:298` `allow_scroll = damage_supports_scroll_blit(...) && !compositor_active` → **GPU ScrollBlit 禁用**；
   - `:333` `copy_eligible = whole.is_none() && corners == 0.0 && !compositor_active` → **copy-ring 保留缓冲禁用**；
   - `:241` `spatial_hints_usable = ... && !compositor_active` → **空间复用禁用**；
   - `:315/:330` `allow_unfocused_quiet_blit` / `allow_unfocused_partial` 也要求 `!compositor_active`。
4. `draw/quiet.rs:200` 的 `quiet_tick_eligible`、`draw/quiet.rs:428` 与 `draw/quiet_app.rs:90` 的 `unchanged_surface` 都要求 `!compositor_draws_own()` → **静止时无法进入 quiet / idle 跳过路径**，窗口会持续走完整绘制流程（即使画面完全没变）。
5. `window/surface/presented.rs:136,381,816` 的 present 跳过条件都要求 `!has_compositor_markers()`。

**一句话：挂上 `LensCompositor` 的那一刻起，主窗口就放弃了局部重绘、ScrollBlit、copy-ring、spatial、静止跳过——无论玻璃开没开。** 关玻璃时不卡，是因为全窗重绘的代价只是纯色 UI 填充；开玻璃后每次全窗重绘都变成「全部 backdrop blur 记录 + 全部 lens effect 重算」。

#### 根因 B（开玻璃后叠加）：lens slot 让 `has_compositor_markers()` 常驻，并且 `effect_backdrop(true)` 逼引擎拷贝 backdrop

- `glass.rs:960-971` `lens_slot` 在 `glass_on` 时 `.effect(mark)`；`rune-runtime-paint/.../build/primitives.rs:615`：每 push 一个 effect slot 就 `has_compositor_markers = true`。
- 导航 lens 在所有页面常驻（`sidebar.rs:1057`），每个开关一个 lens slot（`theme_switch.rs:126`）→ **开玻璃后 markers 恒为 true**，`is_compositor_active` 即使 `draws_own=false` 仍为 true，quiet skip 也仍被 markers 阻止。
- `lens_slot` 还带 `.effect_backdrop(true).effect_backdrop_bounded(true)`（`glass.rs:964-965`）→ 引擎在每个 slot 处必须**结束当前 pass、把 render target 拷贝到 backdrop 纹理、再重开 pass**（`rune-render-core/src/draw/frame.rs:13-15` 文档）；且带 `effect_backdrop` slot 的帧「仍整帧绘制，只能按脏矩形 present」（`rune-host/src/compose.rs:517-519`、`rune-render-core/src/damaged/cull/present.rs:1-11`）。
- **但壁纸模式下这次拷贝是白做的**：`LensCompositor::render` 在 `use_bg` 为真时采样的是自己上传的 `bg_view`（`glass.rs:851-853` 优先 `bg_view`），根本不用 `site.backdrop`。只有纯色 / MR / 动态视频背景（`lens_bg_tex()` 为 `None`）才需要 `site.backdrop`。

#### 根因 C（每帧固定 CPU 开销）：`LensCompositor::render` 每次调用都在重建资源

`glass.rs:566-878`：

- `:598-603` 每次 `render` 新建 `HashMap` 收集 `f.ui.effect_sites()`；
- `:678-719` 每个 slot 手写 288 字节 uniform + `write_buffer`；
- **`:855` 每个 site 每次 `render` 都 `device.create_bind_group`**（未按 `(slot.index, bg_key, content_key, format)` 缓存）；
- `:852` `jobs.iter().find(|(idx, ..)| *idx == site.index)` 线性查找；
- `:569` `format!("{:?}", f.device_key())` 每帧分配字符串；
- 即使 `glass_on=false`（没有任何 lens），仍会执行上述收集 + `f.prepare_ui()` + `draw_with`。

#### 根因 D（资源生命周期缺陷）

未实现 `release_gpu()`：设备丢失/重建时 `glass.rs:570-582` 只在「下一次 `render`」发现 `device_key` 变化才清空 `pipelines/buffers/bg_tex/content_tex`，旧 device 的资源在此之前一直被 `self` 持有。`rune-host/src/compose.rs:123-130` 明确说明：Windows D3D12 上被移除的 `ID3D12Device` 只要还有资源存活就会一直占住适配器，导致 `D3D12CreateDevice` 失败（设备重建卡死）。也未实现 `trim_caches()`。

#### 为什么这能完整解释「React 不卡、只有 Rune 开玻璃才卡」

| 场景 | 实际发生了什么 |
|---|---|
| React/WebView2 | 合成器按层局部重绘；`backdrop-filter` 按层缓存；滚动/悬停/背景动画不触发整窗内容重绘 |
| Rune 关玻璃 | 根因 A 已在生效（整窗重绘、无 ScrollBlit），但画面只有纯色 UI，成本低到无感 |
| Rune 开玻璃 | 根因 A（整窗重绘） × 全部 backdrop blur 记录 × 根因 B（每 slot split+backdrop 拷贝 + markers 常驻） × 根因 C（每帧每 site 建 bind group）叠加，帧时间直接爆表 |

#### 最小修复清单（按收益/风险排序，均未改动代码）

1. **`LensCompositor` 增加 `fn draws_own(&self) -> bool { false }`**（1 行）。满足 trait 要求：`render` 的所有绘制都通过 `f.ui.draw_with(...)`，且都 `set_scissor_rect(site.scissor)` 限制在 `EffectSite::scissor` 内（`glass.rs:872-873`）。效果：`is_compositor_active` 在无 markers 时变 false；静止可进 quiet/idle skip；可走 pre-encode `prepare_ui`、copy-ring、ScrollBlit、spatial 快路径。
2. **`LensCompositor` 增加 `fn partial_frames(&self) -> bool { true }`**，并在 `render` 中当「所有 lens site 的输入（lens params、bg/content 纹理签名、site rect、窗口尺寸、opacity）与上一帧一致」时调用 `f.effects_unchanged()`。这样帧不再因 `whole=Some("compositor")` 强制整窗绘制；未触达脏区的 site 连回调都不会进（bind group 也无需重建）。
3. **壁纸模式下不请求 backdrop 拷贝**：`lens_slot` 的 `effect_backdrop(...)` 改为仅当 `s.lens_bg.is_none()` 时为 true（即 shader 真的需要 `site.backdrop` 的纯色/MR/动态背景模式）；同时把 `glass.rs:851` 的早退改为「`use_bg` 且有 `bg_view` 时不要求 `site.backdrop`」。这样壁纸模式下每个 lens slot 不再触发 pass 结束/backdrop 拷贝，带 backdrop slot 的整帧限制也随之解除。
4. **`render` 去每帧分配**：缓存 bind group（按 `(slot.index, bg_key, content_key, format)`，device 变化时清空）；`jobs` 改 `HashMap<u32, _>` 或排序数组二分；`site_frames` 复用 `Vec` 缓冲；`device_key` 比较改直接比较 key 而非 `format!`。
5. **实现 `release_gpu()`**：清空 `pipelines/buffers/sampler/bgl/bg_tex/bg_view/bg_key/content_tex/content_view/content_key` 并置 `cached_device_key` 为空；按需实现 `trim_caches()` 释放 bg/content 纹理。
6. **（可选，进一步）静止零重绘**：`El::effect` 置 `has_compositor_markers` 是引擎行为，`markers` 存在时 `unchanged_surface` 不允许跳过 present。若要静止时彻底不重绘，需要引擎侧允许「markers 但 instances 完全一致 → 跳过绘制/present」，或 NexBox 侧在透镜完全静止后不再保留 effect slot（改为普通填充）。属于引擎层协作项，优先级低于 1~4。

> 注意：修复 1~3 是「恢复引擎本来就提供的优化路径」，不改变任何视觉；修复 4 是纯 CPU 减负；它们与后文的 P0-1~P0-5、P1-1 叠加后收益最大。

#### 已实施改动（2026-12-26）

**第一轮（已全部实施，但用户反馈「更卡」后回退了其中两处引擎路径开关）**

| 项 | 状态 | 说明 |
|---|---|---|
| `draws_own() -> false` | **已回退** | 副作用：`!compositor_active` 时 host 会先做一次 `prepare_default_ui_for_upload_inner`，而 `LensCompositor::render` 仍无条件 `f.prepare_ui()`（`Frame::prepare_ui` 不检查 `default_ui_prepared`，只有 `f.draw_ui()` 才会 `take_default_ui_prepared`）→ 关玻璃时每帧双份 UI 上传。要启用必须同时改成「无 lens 时走 `f.draw_ui()`」 |
| `partial_frames() -> true` + `LensFrameSig` + `effects_unchanged()` | **已回退** | 引擎 `redraws_in_place()` 在 `has_backdrop_blur()`（任何玻璃卡片）时直接 `Err("backdrop blur")`，所以 NexBox 开玻璃页面**根本无法局部重绘**；`whole=None` 只是白做每帧 damage 规划、present 脏矩形路径（`Present1`），纯开销无收益 |
| `trim_caches()` | **已回退** | idle/rest 时清空 bg/content 纹理与签名，恢复时需重建并重新上传整张壁纸，造成偶发卡顿 |
| `release_gpu()` + `reset_gpu()` | 保留 | 仅设备丢失/重建时调用，无帧成本，修复 D3D12 旧设备占住适配器的风险 |
| bind group 缓存（`bind_cache`）+ `bg_view` 优先不依赖 `site.backdrop` | 保留 | 纯减负 |
| `site_frames` / `jobs` / `job_index` 复用 + O(1) 查找 | 保留 | 纯减负 |
| `lens_slot(..., need_backdrop, ...)` + `lens_needs_backdrop()`（壁纸模式不再 `.effect_backdrop(true)`） | 保留 | 壁纸模式下减少 per-slot pass split 与 backdrop 拷贝；纯色/MR/动态背景保持原路径 |

**教训（下一轮必须先确认再开）**：
1. 引擎的局部重绘（`redraws_in_place`）被 `has_backdrop_blur()` 一票否决——只要页面还有 `El::backdrop_blur` 卡片，`partial_frames` 就没有收益；想拿局部重绘必须先走 P1-1 预模糊背景纹理，把卡片从 `El::backdrop_blur` 改成采样缓存纹理。
2. `draws_own=false` 只有在 compositor 走 `f.draw_ui()` 默认路径（无 lens 的帧）时才安全；否则会与 host 的预 prepare 双份上传。
3. 单独开一个开关验证一次，不要一次叠加多个引擎路径开关。

> 仍可继续（可选）：`has_compositor_markers` 由 `El::effect` 置位，开玻璃时 `compositor_active` 仍为 true，`ScrollBlit`/`copy-ring`/`spatial` 仍被 `!compositor_active` 挡住；要彻底放开需引擎侧允许 markers 帧走这些路径，或让 lens 在完全静止时不再保留 effect slot。

#### 第二轮（2026-12-26 20:40 之后）：sigma 与合批

用户反馈「回退后没变化，帧数一直不高」，继续读引擎 `backdrop_blur` 实现后定位到**参数语义错误导致的合批失效**：

- `BackdropBlur::new(sigma)` 的参数是**高斯标准差 sigma**（`rune-el/src/el/backdrop.rs:46-57`），不是「模糊半径」。
- `plan_region`（`rune-paint/src/backdrop_math.rs:177-210`）计算拷贝区域 `region = rect ± (3σ + 2)`；`plan_batches`（`rune-render-fx/src/backdrop_blur/plan/batches.rs`）的合批条件是：**batch 领头记录与候选记录之间的绘制不得写入候选的 region**（否则 `IndexedGap::barrier`，另起 batch）。
- NexBox 把设置值（默认 5、滑块上限 10、下拉/控件 12–20）直接当 sigma 传入 → reach = **17 / 32 / 38–62 px**，而卡片间距通常 16px（`gap-4`）→ 上一张卡片的任何绘制都落在下一张卡片的 region 内 → **几乎每张卡片各自一个 batch**。每 batch 一次 `split_raw`（结束主 pass → 拷贝 → 重开）+ 7 级 down/up mip pass（约 13 个 pass）→ 每帧 `N × 14` 个 pass，这就是「帧数一直不高」。
- 另外所有记录都带 `.saturate(1.3)`，使每条记录走 `FILTER_COMPOSITE_WGSL` 独立管线 + 动态 uniform 槽，而非 plain 预编译快路径。

**本轮改动**：
| 文件 | 改动 |
|---|---|
| `crates/nexbox-rune-base/src/glass.rs` | 新增 `pub fn blur_sigma(pt) -> f32 { (pt * 0.5).clamp(0.5, 4.0) }`：把 sigma 压到 ≤4（reach ≤14px，小于 16px 卡片间距，相邻卡片可合批） |
| 全仓库 23 个文件共 37 处 `BackdropBlur::new(...)` | 统一包一层 `blur_sigma(...)`，并移除紧随的 `.saturate(...)`（回到 plain 预编译 composite 路径） |
| `crates/nexbox-rune-base/src/glass.rs` `glow_border_overlay` | 去掉 `.cache()`：每张卡少一个 `Disposition::Cached` 离屏层（每帧少一次合成 blit + 显存），且 Cached 层的 bounds 不再参与相邻卡片合批的 gap 写区域判断 |

**视觉影响**：玻璃模糊比之前更清晰一些（默认 sigma 5 → 2.5，大模糊控件 12–20 → 4），饱和度略降（1.3 → 1.0，tint 本身是半透明灰白，差异很小）；布局、边框、高光不变。

#### 第三轮（2026-12-26 20:55）：Rune 引擎 `rotate_in_flight` 每帧重建金字塔（真正元凶）

> ⚠ **2026-12-27 复核：本节结论不成立，勿再沿此方向修。** 帧编码器是 *tracked* 的（`track_command_encoder`），
> `track_outstanding_encoder` 对它走 `try_park_outstanding`，`submit_tracked` 之后 `confirm_tracked_encoder` 立即释放
> 计数（`rune-render-core/src/draw/tracked.rs:48,83`、`layers_core/descriptor/registry.rs:15-34`）；`on_submitted_work_done`
> 回调只用于未跟踪的裸编码器。稳态下 `outstanding_encoders` 在下一帧 `prepare` 前已归零，`rotate_in_flight` 不会触发。
> 真正的直接原因见下方第四轮。

视觉相关改动已全部还原（sigma / saturate / glow `.cache()`）。继续沿引擎代码查到一条与模糊参数、记录数、视觉**完全无关**的每帧重建路径：

1. `rune-render-core/src/upload/pages.rs:413-414`：
   ```rust
   let unsubmitted_flush = self.uploads.unsubmitted_flush.swap(false, Ordering::AcqRel)
       || self.uploads.outstanding_encoders.load(Ordering::Acquire) > 0;
   ```
2. `outstanding_encoders` 由 `track_outstanding_encoder`（`layers_core/descriptor.rs:293-315`）在 `encoder.on_submitted_work_done` 回调里 `release()` —— 它统计的是**已提交但 GPU 尚未完成**的 encoder，不是「未提交」。
3. `backdrop_blur/draw.rs:189`：
   ```rust
   let rotate_in_flight = !created_blur && (unsubmitted_flush || blur_pyramid_in_flight(blur));
   ```
   一旦为真，同一帧内：
   - `draw.rs:226` → `rebuild_pyramid_cold`（`backdrop_blur.rs:466-506`）：**每帧新建 2 张 7 级 mip 纹理 + 13 个 view + 13 个 level bind group + 2 个 result bind group**；
   - `draw.rs:199` → `recreate_uniforms_cold`：**每帧新建 blur uniform buffer**；
   - `draw.rs:304` → `force_recreate = true` → `filter.replace_uniforms`：**每帧新建 filter uniform buffer + 重新 `ensure_result`**。
4. NexBox 在 `apps/desktop/src/app.rs:120` 设置了 `.present_mode(PresentMode::Mailbox)`（三缓冲、不等待 vblank、CPU 连续提交）。Mailbox 下 GPU 队列里几乎总有在途帧 → 下一帧 `prepare` 时 `outstanding_encoders > 0` → `unsubmitted_flush = true` → **`rotate_in_flight` 几乎每帧成立** → 每帧重建整套金字塔资源 → 帧时间更高 → GPU 更落后 → 正反馈锁死低帧率。
5. 与「关玻璃不卡、开玻璃卡」完全吻合：关玻璃时没有 `Kind::BackdropBlur`，`rotate_in_flight` 不触发；开玻璃即有。与 React 无关（Chromium 没有这套机制）。

**不改代码即可验证**：Rune 支持 `RUNE_PRESENT_MODE` / `RUNE_VSYNC` 覆盖 builder 的 present mode（`rune-host/src/window/surface/policy.rs:1-2, 57-80`）：设 `RUNE_PRESENT_MODE=fifo`（或 `RUNE_VSYNC=1`）后启动。若开玻璃恢复流畅，即证实该链路（Mailbox 让 `outstanding_encoders` 长期 > 0 → 每帧重建）。

**修复选项**：
- 临时规避（NexBox 侧，不改视觉）：把 `app.rs:120` 的 `Mailbox` 换成 `AutoVsync`/`Fifo`（注意：注释里 Mailbox 是为了 Win11 DCompCompositorClock 的模态缩放合并，换掉可能影响 resize 体验）；
- 彻底修复（Rune 引擎，需 vendor + 重编）：`rotate_in_flight` 不应因 `outstanding_encoders > 0` 而每帧重建；应只对真正「未提交」的 encoder rotate，或对金字塔做双缓冲轮换（两组资源交替）而不是每帧新建。

**如果仍不够**：下一步是控件级去 blur（`ui/button.rs` 的 Outline 按钮、`widgets/mod.rs:219` 菜单项、`ui/tabs.rs:85`、`ui/select.rs:94`、`ui/slider.rs:189`、`shell/title_bar.rs:156` 改伪玻璃），把记录数从「卡片 + 按钮 + 菜单 + tab + select」降到「卡片数」，进一步减少 batch/记录；再下一步是 P1-1 预模糊背景纹理。

#### 第四轮（2026-12-27）：动画节拍才是"只有 60 帧"的直接原因（不改视觉）

**现象口径（用户确认）**：144/165Hz 屏，dev-fast / release / release-quick 各档位下，开液态玻璃后肉眼就是 ~60 帧且发抖；关玻璃流畅；React 版同视觉流畅。

**1. 节拍根因（`wake_after(16ms)`）**

Rune 版的玻璃相关动画全部是 `poll` 里手动积分 + `wake_after(16ms)` 定时器续帧：动画更新率被钉死在 ~62.5Hz，
而且定时器唤醒与垂直同步不同相（16ms ≠ 16.67ms / 6.94ms / 6.06ms），节拍"打架"产生抖动——这就是"看起来就是 60"。
Rune 的约定（`rune-el/src/el/tx.rs:403-407`）：`wake_after(Duration::ZERO)` = 要"下一帧"，由显示器刷新率节拍驱动；
PLAN.md 的原则是 "Animation never runs through app code"。OpenCode 也是 ZERO 续帧、按键唤醒、环境动画限 30fps、交互不限。

迁移规则：**凡是"推进逐帧动画"的短定时唤醒 → `ZERO`；真正的低频定时（500ms 心跳、33ms MR、50ms 首页、120ms 音乐空闲、
等待数据类 40/50/80ms）保持不动。** 弹簧与线性过渡都按 `dt = now - last_poll_at` 步进，小 dt 下轨迹不变。

| 文件 | 位置 | 动画 |
|---|---|---|
| `apps/desktop/src/shell/sidebar.rs` | 透镜弹簧 `tick_lens`、导航切换交叉淡化、拖拽 Down/Move/Up | 透镜高亮 |
| `shell/main_layout.rs` | `background_tick`：壁纸交叉淡化、视频就绪淡入（新增 `next_frame`） | 背景 |
| `shell/splash.rs` | 启动页淡出、淡出起点 | 启动 |
| `ui/theme_switch.rs` | `begin_lift` / `release_lift` / `poll` | 开关透镜 |
| `pages/music/page.rs` | 底部播放条入场 | 音乐 |
| `pages/music/lyrics_views/mod.rs` | 卡拉OK逐字填充 / 进度条（原 15ms） | 音乐 |
| `pages/music/player_modes/expanded.rs` | 全屏缩放（原 8ms） | 音乐 |
| `pages/delta_force_roulette/mod.rs` | 滚动动画 | 三角洲 |
| `pages/screen_test/mod.rs` | 响应/帧率/撕裂三项逐帧测试（原 8ms；跟刷新率后才能测出高刷） | 屏幕检测 |
| `shell/island_bridges/bridges.rs` | 过渡期无相位边界时改为要下一帧 | 灵动岛 |

**2. 每帧成本（第二层，决定能否吃满高刷）**

- `El::effect` 标记（导航透镜 + 每个开关透镜）让 `is_compositor_active` 恒真 → 每帧整窗重绘（`prepare.rs:263`），
  局部重绘 / ScrollBlit / copy-ring / 静止跳过全关。
- 每张玻璃卡 / 描边按钮各自一个 blur batch：合批条件是"两条记录之间的绘制不得写入后者的 region"，而
  region = rect ± (3σ+2)（σ=5 → 17px）> 卡片间距 16px，相邻卡片必然被拆开 → N 次 split + N×(levels×2+1) 个金字塔 pass。
  σ=5 → 5 pass，σ=12（描边按钮）→ 7 pass，σ=14+（下拉）→ 9+ pass。
- 144Hz 预算 6.9ms、165Hz 预算 6.06ms（CPU update + encode 与 GPU 流水，各自都要落在预算内）。

**3. OpenCode 为什么流畅**：`opencode-dev/packages/desktop/AGENTS.md:85` 明令 "Never add persistent `.backdrop_blur()`"，
全仓只有 2 处临时/可选模糊（拖放区 σ1.5、可选"磨砂圆" σ14）；主窗口不透明；动画 ZERO 续帧。它的流畅来自"不用常驻模糊"。

**4. 构建档位**：`dev-fast` / `rune-dev` 把 `nexbox-rune`、`nexbox-rune-base` 编成 `opt-level = 0`，
视图构建 / poll / 合成器全部未优化——性能验收一律用 release。

**本轮改动（视觉零变化）**

| 项 | 内容 |
|---|---|
| 节拍 | 上表 10 个文件的动画续帧改为 `wake_after(ZERO)` |
| 测量 | `apps/desktop/src/frame_trace.rs`：`App::on_frame_encoded` 记录显示器刷新率（变化时重记）；`NEXBOX_FRAME_TRACE=1` 每 60 个绘制帧输出帧间隔 min/p50/p95/max、CPU `update_ms`/`encode_ms`、paint pass 数、pacing code |
| 测量 | `glass.rs` `trace_frame`（`NEXBOX_LENS_TRACE=1`）扩展为 avg/min/p50/p95/max |
| 合成器 | `LensCompositor`：设备键直接比较 `DeviceKey`（不再每帧 `format!("{:?}")`）；管线缓存键去掉字符串（不再每 site 每帧两次 String 分配）；壁纸 / 导航内容纹理同尺寸原地 `write_texture`（导航切换交叉淡化不再逐帧重建纹理）；bind group 缓存按"纹理视图代"失效（交叉淡化期间不再逐帧重建）；行填充缓冲复用 |
| 常驻重绘 | MR 律动仅在主窗口可见时续帧（`app::MAIN_SHOWN`，`on_visibility` 维护；重新可见立即补一帧） |

帧率上限口径（用户拍板 2026-12-27）：跟 React 版一致。React/WebView2 版没有任何解除垂直同步的启动参数
（Chromium vsync，按显示器刷新率封顶），所以 Rune 版也保持封顶（`PresentMode::Mailbox`），**不做"不限制帧率"开关**。

未做（评估后放弃）：`f.queue.write_buffer` → `Frame::write_buffer`（需与 `effect_slots()` 迭代器的借用拆开，收益不确定）；
非壁纸模式下按 site 缓存 bind group（`EffectSite::backdrop` 每帧是新的 `TextureView`，没有稳定标识）；
`island-wave` 线程（已由 `embed_on || desktop_on` 门控，关闭时挂在条件变量上，静止不唤醒）。

**实测（release，RTX 5060 / Dx12，设置页 + 液态玻璃开 + MR 背景，`NEXBOX_FRAME_TRACE=1`）**

- 面板上报 `refresh=180.00Hz`；`pacing unpaced_auth`（= DWM 合成时钟权威节拍）。
- **不提交的帧很轻**：帧间隔 p50 ≈ 5.5ms（吃满 180Hz），`update_ms` 0.3–2.7，`encode_ms` 0.5–1.5
  ——玻璃开着的整条模糊管线编码只要 ~1ms，GPU 完全跟得上，**模糊本身不是瓶颈**。
- **提交的帧很重**：`update_ms` 6–13（p95 15–18）+ `encode_ms` 4.5–6 → 单帧 12–18ms，帧间隔 p50 12–19ms。
  一次提交 = 重跑根视图函数 = 整棵树重建（NexBox 全仓只有歌词行用了 `rune::memo`），所以
  **"每个动画/交互帧都在提交"才是剩余卡顿的根因**；dev-fast 档工作区是 `opt-level = 0`，同样的重建慢一个数量级。

**交互帧不提交（用户反馈：拖卡片改位置 / 刚进页面滚动 / 拖右侧滚动条 都还卡）**

| 场景 | 原因 | 处理 |
|---|---|---|
| 拖动右侧滚动条 | 滑块 `on_drag` 是普通处理器，每个指针移动事件提交一次（`scroll_to_instant` 本身不需要重建） | `shell/scrollbar.rs`：处理器 `tx.live_only()` |
| 游戏启动器拖动卡片换位 | `poll` 在 `dragging_id.is_some()` 时每次都返回 true；拖动处理器每次移动都提交 | 去掉强制提交；`on_reorder_drag` 只在真正换位的那一帧提交，其余移动 `live_only` |
| 侧栏透镜悬停 / 拖动 | 弹簧每帧改 `lens_px/py`，视图用 `pin(lens_left, lens_top)` → 每帧重建 | 透镜 / 阴影 / 实色块 / 染色层固定 `pin(0,0)` + `live_offset(&s.nav_lens_pos)`；`poll` 只在视图可见状态（`LensViewSig`：按压/拖拽/释放标志、lift、两段淡入淡出 alpha、布局动画）变化时提交，位置变化只更新 Live + `live_only`；拖动处理器的移动 likewise（`sync_lens_live` 同步 `nav_bar_rect` 供着色器） |
| 刚进页面滚动 | 导航切换交叉淡化（0.18s）每帧 `swap_busy` → 返回 true → 每帧整树重建；此时滚动自然卡 | 玻璃模式下交叉淡化由合成器读 `lens_content` 完成，这些帧改为 `live_only`（非玻璃模式视图逐帧画交叉淡化，仍提交） |

规则（后续新代码照此）：**连续交互/动画只改 Live 值 + `tx.live_only()`；只有布局或视图可见状态真的变了才让 poll 返回 true。**
`EffectSlot.rect` 来自本帧绘制后的实例，所以 `live_offset` 平移的 effect slot 位置是对的。

---

## 5. 优化方案

按「投入产出比」排序。P0 是低风险、可立即见效的；P1 是结构性方案（根治）；P2 是引擎层与长期治理。

### P0-0 修复 `LensCompositor` 契约（先做这个，见 4.5 根因 A/B/C）

- `draws_own() -> false`、`partial_frames() -> true` + 按需 `effects_unchanged()`、壁纸模式下关闭 `effect_backdrop`、缓存 bind group、实现 `release_gpu()`。
- 收益：立即恢复整窗的 partial damage / ScrollBlit / copy-ring / 静止跳过；消除每帧每 site 的 bind group 与 backdrop 拷贝。这是「开关一开就整窗卡」的直接原因，优先级高于一切样式侧调整。

### P0-1 去掉所有 `.saturate(...)`，回到 plain blur 快路径

- 位置：`widgets/mod.rs:90`、`glass.rs:932-949`（`glass_button_surface`）、`title_bar.rs:156`、`select.rs:94`、`modal.rs:213`、`slider.rs:189`、`nvidia_recording` 等 29 处 `.backdrop_blur(...)` 调用。
- 做法：统一改为 `BackdropBlur::new(x)`；饱和度靠填充色/描边色近似（当前 tint 已是半透明灰白，视觉差异很小）。
- 收益：命中 `filter.rs:1-7` 描述的 plain 预编译 composite 路径，省掉每条记录的 filter uniform 上传、独立管线切换与每像素 sRGB 编解码 + 5×4 矩阵。
- 风险：几乎为零，可 A/B 验证。

### P0-2 控件级玻璃去 blur（伪玻璃），建立「blur 预算」

核心原则：**一层画面只允许一处实时 backdrop blur**；叠在玻璃之上的子元素不再各自 blur。

- `ui/button.rs:108-121`：`BtnVariant::Outline` 在 `glass_on` 时不再调用 `glass_button_surface`，改用「`glass_btn_bg` 半透明填充 + 1px 高光边框 + hover 提亮 + 最多 2 层 inset 高光」；
- `widgets/mod.rs:219` 菜单项、`ui/tabs.rs:85` Tab 栏、`ui/select.rs:94` 下拉项：去掉 `backdrop_blur`，保留半透明填充 + 描边 + glow；
- `ui/slider.rs:189` 按下态 thumb：去掉 `backdrop_blur`，用半透明白 + 边框 + 阴影即可；
- 给 `GlassCardOpts` 增加「blur 层级」语义（或 `blur_cap = 0` 表示伪玻璃），页面内**默认只让最外层卡片/容器 blur**，嵌套卡片一律伪玻璃；
- 侧边栏面板（`sidebar.rs:1093`）与标题栏按钮（`title_bar.rs:156`）保留，但按钮改伪玻璃。
- 收益：记录数从「几十上百」降到「页面级个位数~十几个」，同时大幅减少 batch 拆分。
- 说明：视觉上，玻璃叠玻璃的实时模糊本来就几乎看不出来（下层已被模糊+着色），伪玻璃观感几乎无差。

### P0-3 降低 blur 半径与上限

- 卡片：默认 `glass_blur` 5.0 → 3.0（或默认设置改为 3.0，滑块上限 8.0）；
- `theme.rs:143` `dropdown_blur_pt` 的 `max(14.0)` 降到 `max(6.0)`；`glass_button_surface` 的 12pt 在伪玻璃后自然消失；`modal.rs:213` 12pt → 6pt；
- `GlassCardOpts::blur_cap` 默认值从 `INFINITY` 改为小上限（如 6.0），避免个别调用方传大值。
- 收益：blur reach（`3σ+2`）缩小 → 每个 tile 更小、金字塔 level 0 面积更小、mip pass 像素量下降；同时视觉上 3pt 与 5pt 的差异很轻微（尤其有 tint 时）。

### P0-4 减少/暂停常驻重绘源

- **MR 背景与实时玻璃互斥或降频**：`main_layout.rs:919-922` 的 33ms 唤醒在 `glass_on` 时可降到 66ms/100ms，或直接提示「律动背景与液态玻璃同时开启性能开销较大」；更彻底：MR 背景层改为静态帧缓存（只更新低频光晕），或与 P1-1 的预模糊方案配合。
- **首页 50ms 动画**（`home/mod.rs:891-899`）：确认 `needs_anim_frame` 仅在有实际动画时返回真；纯时钟/轮播用 1000ms 心跳。
- **侧边栏透镜**：确认 `tick_lens` 收敛后 `awake == false`（`sidebar.rs:322-335` 的 `settled` 判据），避免静止时仍每 16ms 唤醒；透镜 hover 过渡尽量只驱动透镜自身（但 Rune 是整窗重绘，做不到局部 → 所以更要保证收敛快）。
- **背景交叉淡入**：0.5s 内 60fps 重绘是设计行为，可接受；但要避免在淡入期间同时触发其它动画。
- **动态视频背景**：建议在 `glass_on` 时默认不启用，或给出明确提示。
- **hover 过渡**：避免整卡 `scale/opacity` 过渡（会触发整卡重绘 + 影响缓存），只做颜色/边框变化。

### P0-5 `LensCompositor` 固定开销收敛

`crates/nexbox-rune-base/src/glass.rs:566-878`：

- 缓存 bind group：按 `(slot.index, bg_key, content_key, format)` 复用，不要每次 `render` 都 `create_bind_group`（`:855`）；
- `jobs.iter().find`（`:852`）改为以 `slot.index` 为键的 `HashMap` 或排序数组二分；
- `site_frames` 的 `HashMap`（`:598-603`）改为复用的 `Vec`/`HashMap` 缓冲区，避免每帧分配；
- uniform 写入合并：多个 slot 可合并到一次 `write_buffer`（或至少复用 staging 缓冲）；
- 背景/内容纹理仅在 signature 变化时上传（现状已如此，保持），但注意 `sync_lens_bg` 不要在每帧克隆整张壁纸像素；
- 开关多时评估把开关透镜改为「静态渐变 + 简单高光」的轻量实现（非实时采样背景），尤其设置页。

### P1-1 「预模糊背景纹理」高性能模式（根治级方案）

思路：把「每帧 N 个实时 backdrop blur」变成「背景变化时算一次模糊，卡片只做一次纹理采样」。

- 现状已有基础：`LensBgTex`（`glass.rs:371-382`）保存壁纸 RGBA + blur/brightness/contrast/saturation/opacity，`LENS_WGSL::sample_raw_srgb` 已实现「按屏幕坐标采样原始背景」，`LensCompositor` 已把它上传为 `bg_tex` 并供 shader 采样。
- 方案：
  1. 在背景层（壁纸/MR/纯色 + 可选背景模糊）变化时（切图、轮播、resize、主题变化），把「背景合成结果」渲染到一张离屏纹理，并生成 mip 链（或 1/2、1/4、1/8 三级降采样 + 一次小半径模糊）；
  2. 卡片不再使用 `BackdropBlur`，而是用「屏幕空间 UV 采样该预模糊纹理」的填充（等价于 `sample_raw_srgb` 的采样方式，取合适 mip 级别控制模糊强度），再叠 tint / 边框 / 高光；
  3. 背景不变时**零实时 blur**；窗口 resize/切图才重建一次（几 ms）。
- 适用范围与局限：
  - 适用于「卡片直接叠在壁纸上」的层级（绝大多数页面）；
  - 若卡片下方还有其它内容（嵌套卡片、图片、滚动列表），预模糊纹理不包含它们，需退回实时 blur 或接受近似（用下层卡片 tint 色近似）；
  - 可作为「高性能模式（默认）」+「高保真实时（可选）」两档，写入设置页。
- 收益：GPU 侧 backdrop blur 成本趋近于 0（只剩一次纹理采样/像素），滚动/动画/切页全部顺滑，且视觉与实时模糊高度接近（因为实时模糊的输入本来就是壁纸，除非卡片下有内容）。
- 实现落点：`glass.rs`（新增预模糊纹理缓存与采样路径）、`widgets/mod.rs`（卡片选择采样路径）、`main_layout.rs`（背景变化时失效/重建）、`settings/appearance.rs`（质量档位）。

### P1-2 静态内容层缓存与「只重绘变化区域」

- 卡片内容若静止（标题、图标、说明文字），给内容子树 `.cache()`（注意：`.cache()` 不要加在带 `backdrop_blur` 的节点本身，而是其内容子节点），让 CPU 录制侧不再每帧重建整棵子树；
- 玻璃卡片的 `glow_border_overlay` 已有 `.cache()`，保留；若卡片数量大，可评估把 glow 改为「不 cache 的直接描边」对比显存/合成成本（用 A4 实验决定）；
- 避免在卡片祖先上使用 opacity/transform/mask（见 C8），保持 `clip_fade_linear` 方案不回退；
- 列表/长页面确认虚拟列表（`virtual-list` feature 已启用）真正生效，避免一次挂载数百行玻璃卡片。

### P1-3 玻璃层级与结构治理（规范）

建议在 `glass.rs` 或 `widgets/mod.rs` 顶部写明规则，并在代码评审中执行：

1. 每屏实时 blur 记录上限建议 **≤ 12**（侧边栏 1 + 标题栏 1 + 顶层卡片 ≤ 10），超出部分自动降级为伪玻璃；
2. 禁止「卡片内再套 blur 卡片」；嵌套场景子层一律伪玻璃；
3. 禁止在滚动列表的每一项上放实时 blur（滚动时每帧重排 tile），列表项用伪玻璃或仅在 hover 时启用；
4. 禁止在大面积（> 1/4 窗口）元素上使用实时 blur；大卡片改小半径或预模糊纹理；
5. 所有 backdrop blur 统一走一个封装函数（便于集中限流、计数、降级和 A/B 开关），不再散落 29 处手写。

### P1-4 窗口与渲染策略

- 非激活/最小化/后台时暂停或降频渲染（检查 `keep_running()` 与 `on_visibility` 路径，`app.rs:118-119`）；
- 限制最大帧率（例如 60fps 上限），避免动画期间无意义地跑满；
- 最大化/高 DPI 时按「像素预算」自动降低玻璃质量（或提示）；
- 多窗口（动态岛、歌词、悬浮框）在玻璃开启时同样遵守 blur 预算；音乐频谱更新（25Hz）只驱动对应窗口，避免唤醒主窗。

### P1-5 阴影与发光层收敛

- `glass.rs:882-892` 4 层 inset 阴影：卡片默认降到 2 层（外高光 + 内阴影各 1），仅模态/岛保留 4 层；
- `glass_card`/`glass_button_surface` 不再默认叠加 4 层；
- `continuous_corners()` 在大面积卡片上评估替换为普通 `radius`（视觉差异小、SDF 成本低），作为可选项。

### P2 引擎侧（rune）可做项（若 profiling 证明瓶颈在引擎）

1. **保证单 batch 命中整帧缓存**：`prefix.rs:575-637` 要求 `batches.len() == 1`。检查页面绘制顺序，把玻璃元素尽量放在同一层级/同一父容器，减少它们之间写入 blur 区域的绘制（重叠的 hover 层、分割线、滚动条等）。
2. **split 拷贝区域收敛**：`plan.rs` 的 `batch_regions` 若把分散卡片合并成一个大 union，拷贝面积会接近全屏；确认 `blit::plan_copy` 是否按实际 tile 区域拷贝，而非整帧。
3. **blur 结果跨帧复用**：除「整帧前缀不变」外，可增加「按 tile 局部脏区更新」——背景未变、仅前景内容变化时复用对应 tile 的模糊结果。
4. **filter 融合**：把 saturate 等色彩矩阵直接融进 tint/合成（或在 plain composite 里用常量分支），避免独立管线和 uniform。
5. **DX12 路径**：确认 `RenderPassBlit` 优先于 `CopyTexture`；确认 `resize_sync(Off)` 与 `srgb_blend(true)` 下的 present 行为无额外等待（用 GPUView 看队列空闲间隙）。
6. **`LensCompositor` 接口**：若引擎支持在 `Compositor` 外缓存 effect 绑定/资源，可把上述 bind group 缓存下沉到引擎（但 NexBox 侧先做即可）。

---

## 6. 验收指标与回归清单

优化后按以下指标验收（建议在 release 构建 + 同一台 5060 机器上对比基线）：

| 指标 | 基线（现状，需实测填入） | 目标 |
|---|---|---|
| 静止时 GPU 3D 占用 | 待测 | < 5%（不应持续重绘） |
| 静止时 CPU 占用 | 待测 | 与关玻璃时差 < 2% |
| 滚动长列表帧时间 P95 | 待测 | ≤ 8.3ms（120fps 屏）或稳定 16.7ms |
| 切页/开模态的卡顿尖峰 | 待测 | 单帧 < 50ms |
| 每帧 backdrop blur 记录数（埋点） | 待测（预计 20–100+） | ≤ 12 |
| 每帧 blur batch 数 / split 次数 | 待测 | 1 |
| MR/动态背景 + 玻璃的帧时间 | 待测 | 不劣化 > 20% 或默认互斥 |
| `RUNE_GPU_LOG=1` 下无 degraded/fill-only 日志 | — | 0 条 |

回归检查：

- 关闭玻璃（`liquid-glass-enabled=false`）时视觉与性能与改动前完全一致；
- 开启玻璃后：卡片、按钮、Tab、下拉、菜单、模态、侧边栏、开关透镜视觉无明显退化（伪玻璃与真实模糊在叠层场景下观感接近）；
- 窗口 resize、最大化、高 DPI、深浅色切换、切页、滚动、MR 背景、动态视频背景各场景走一遍；
- 多窗口（动态岛/歌词/悬浮框）与音乐播放场景回归。

---

## 7. 附录

### A. 代码索引

| 主题 | 文件:行 |
|---|---|
| 玻璃开关 / 半径 / 主题 | `apps/desktop/src/state.rs:232-233, 301, 350`；`crates/nexbox-rune-base/src/theme.rs:143` |
| 卡片玻璃 | `apps/desktop/src/widgets/mod.rs:43-102, 219-231` |
| 按钮/下拉/Tab/滑块/模态/标题栏玻璃 | `ui/button.rs:108-121`；`glass.rs:932-949`；`ui/tabs.rs:85`；`ui/select.rs:94`；`ui/slider.rs:189`；`ui/modal.rs:66, 209-213`；`shell/title_bar.rs:156` |
| 玻璃辅助函数 | `crates/nexbox-rune-base/src/glass.rs:882-892`（inset 阴影）、`:896-949`（卡片/下拉/按钮）、`:960-971`（lens slot）、`:977-1000`（glow 描边） |
| 导航/开关透镜着色器与合成器 | `crates/nexbox-rune-base/src/glass.rs:52-358`（WGSL）、`:439-878`（LensCompositor） |
| 侧边栏透镜动画与捕获 | `apps/desktop/src/shell/sidebar.rs:252-335, 438-520, 1057, 1093` |
| 开关透镜 | `apps/desktop/src/ui/theme_switch.rs:126-134`；`apps/desktop/src/state.rs:446+` |
| 背景层（MR/视频/壁纸/滤镜） | `apps/desktop/src/shell/main_layout.rs:323-430, 501-550, 789-930` |
| App 渲染选项 | `apps/desktop/src/app.rs:109-120` |
| 首页动画轮询 | `apps/desktop/src/pages/home/mod.rs:888-899` |
| 引擎 backdrop blur 机制 | rune `crates/rune-render-fx/src/backdrop_blur.rs:1-7`；`backdrop_blur/plan.rs:1-17`；`backdrop_blur/prefix.rs:575-637`；`backdrop_blur/filter.rs:1-7`；`backdrop_blur/draw.rs:747-770` |
| 引擎 pass split / 拷贝路径 | rune `crates/rune-render-core/src/pass/split.rs:398-423` |
| 引擎诊断环境变量 | `RUNE_GPU_LOG`（`rune-render-core/src/lib.rs:1079`）、`RUNE_PERF_WARN`、`WGPU_POWER_PREF` / `WGPU_ADAPTER_NAME`（`rune-host/src/app/options/gpu.rs:79`）、`RUNE_GPU_BACKEND`（`rune-gpu/src/backend.rs:54`） |
| 应用日志 | `apps/desktop/src/bootstrap.rs:138-143` → `%LOCALAPPDATA%\NexBox\logs\新境盒-rune.log` |

### B. 排查命令速查（Windows / PowerShell）

```powershell
# 1) 抓 rune GPU 退化日志（GUI 子系统需重定向 stderr）
$env:RUNE_GPU_LOG = "1"
Start-Process "D:\NexBox\desktop\target\release\NexBox.exe" -RedirectStandardError "D:\nexbox-gpu.log"
# 观察：rune: backdrop_blur degraded to fill-only / split failed / NoPooledBackdrop

# 2) 显式指定适配器/后端做对照
$env:WGPU_ADAPTER_NAME = "5060"      # 或 "RTX 5060"
$env:WGPU_POWER_PREF  = "high"
$env:RUNE_GPU_BACKEND = "wgpu"

# 3) 实时看帧时间（PresentMon，需单独下载）
PresentMon64.exe -process_name NexBox.exe -output_file d:\presentmon.csv
# 或任务管理器 → 性能 → GPU，观察 3D / Copy 引擎占用
```

### C. 关键结论回顾

1. 卡顿的根源是**架构用法**（每张卡、每个按钮都各自实时模糊 + 每帧重算），不是 GPU 算力；
2. 最先做 P0-1（去 saturate）、P0-2（控件去 blur，建立预算）、P0-3（降半径）、P0-4（压常驻动画），通常就能把卡顿降到可接受；
3. 要根治，做 P1-1「预模糊背景纹理」——把 N 个实时 backdrop blur 变成 0 个，是自绘 UI 里液态玻璃的正确打开方式；
4. 任何优化前先用 `RUNE_GPU_LOG=1` + A/B 实验确认瓶颈是「数量」「频率」还是「面积/路径」，避免盲调。
