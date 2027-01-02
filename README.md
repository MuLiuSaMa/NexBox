<p align="center">
  <img src="docs/screenshots/banner.png" alt="NexBox Logo" width="820" style=""></p>

<p align="center">
  <a href="https://github.com/MuLiuSaMa/NexBox/releases">
    <img src="https://img.shields.io/github/v/release/MuLiuSaMa/NexBox?style=flat-square&amp;logo=github&amp;color=2dd4bf" alt="Release">
  </a>
  <a href="https://github.com/MuLiuSaMa/NexBox">
    <img src="https://img.shields.io/github/stars/MuLiuSaMa/NexBox?style=flat-square&amp;logo=github&amp;color=2dd4bf" alt="Stars">
  </a>
  <a href="https://gitcode.com/MuLiuSaMa/nexbox">
    <img src="https://gitcode.com/MuLiuSaMa/nexbox/star/badge.svg" alt="GitCode Stars">
  </a>
  <a href="https://github.com/MuLiuSaMa/NexBox/releases">
    <img src="https://img.shields.io/github/downloads/MuLiuSaMa/NexBox/total?style=flat-square&amp;label=%E4%B8%8B%E8%BD%BD%E9%87%8F&amp;color=2dd4bf" alt="GitHub 下载量">
  </a>
  <img src="https://img.shields.io/badge/Rune-Native%20UI-2dd4bf?style=flat-square" alt="Rune">
  <img src="https://img.shields.io/badge/Rust-1.99.1-dea584?style=flat-square&amp;logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/license-GPL--3.0-green?style=flat-square" alt="License">
</p>

<p align="center">
  <a href="https://nexbox.cn">
    <img src="https://img.shields.io/badge/官网-nexbox.cn-2dd4bf?style=flat-square" alt="官网">
  </a>
  <a href="https://github.com/MuLiuSaMa/NexBox"><img src="https://img.shields.io/badge/GitHub-仓库-181717?style=flat-square&amp;logo=github" alt="GitHub"></a>
  <a href="https://gitee.com/muliuawa/nexbox"><img src="https://img.shields.io/badge/Gitee-仓库-C71D23?style=flat-square&amp;logo=gitee" alt="Gitee"></a>
  <a href="https://gitcode.com/MuLiuSaMa/nexbox"><img src="https://img.shields.io/badge/GitCode-仓库-1677FF?style=flat-square&amp;logo=gitcode" alt="GitCode"></a>
</p>

<p align="center">
  <a href="https://atomgit.com/MuLiuSaMa/nexbox">
    <img src="https://atomgit.com/MuLiuSaMa/nexbox/star/new_badge.svg" alt="AtomGitStars">
  </a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="NexBox 首页" width="80%">
</p>

NexBox（新境盒）是为 PC 玩家打造的一体化游戏工具箱：把硬件监控、系统优化、显示调节、游戏辅助和音乐播放装进一个应用，替代七八个常驻工具。主界面已全面采用 **Rune** 纯 Rust 原生界面（无 WebView 壳），配合原生 Win32 宿主与轻量发布形态，保持低占用与快速启动。

## 核心亮点

| 亮点 | 说明 |
| --- | --- |
| **零性能干扰** | 基于 Rune 构建，内存占用极低，游戏时近乎零开销 |
| **纯本地运行** | 核心功能无需联网，不上传任何隐私数据 |
| **完全免费开源** | GPL-3.0 协议，代码透明可审计 |
| **持续迭代** | 社区驱动，功能随玩家需求不断进化 |

## 功能概览

| 模块 | 功能简介 |
| --- | --- |
| **硬件监控** | CPU / GPU / 内存 / 硬盘 SMART / 主板 / 显示器 / 网络实时监控；支持悬浮框、灵动岛、竖排面板与全量传感器窗口（独立 .NET 监控进程采集） |
| **系统优化** | 内存清理与上限、CPU 核心调度与进程优化、百余项系统深度调整（带风险分级与一键还原）、存储清理、电源管理、启动项与服务、网络与着色器缓存优化 |
| **显示与外设** | 显示滤镜与 ICC 多屏调校、准星叠加与职业选手预设、屏幕坏点/刷新率检测、鼠标轮询率调节、音频均衡器与频谱 |
| **游戏与网络** | 游戏联机助手（虚拟局域网房间码联机）、网站加速（GitHub / Steam 等）、多线程下载加速、三角洲专区（改枪码 / 主播设置 / 战绩 / DLSS 预设）、Steam 库与 Epic 限免、NVIDIA 驱动设置/下载/录制管理 |
| **MC 启动器** | Minecraft Java 版启动器：正版 Microsoft OAuth / 离线登录、原版与 Fabric / Quilt / Forge / NeoForge 下载安装、内存与 Java 设置、版本隔离、房间联机与服务器列表（详见 [docs/minecraft-launcher.md](docs/minecraft-launcher.md)） |
| **音乐播放** | 网易云、QQ音乐、酷狗、酷狗概念版、咪咕、汽水六大平台；歌单登录、动态逐字歌词、桌面歌词与迷你播放 |
| **系统工具** | 蓝屏日志分析、VC++ / DirectX / .NET 运行库补全、反作弊与 VAC 修复、应用卸载管理、右键菜单管理、Windows 隐藏功能开关、时间校准、连点器、分辨率换算 |
| **个性化与互联** | 深浅色主题与自定义主题色、液态玻璃质感、安卓端局域网互联（剪贴板同步与文件传输）、全局热键、托盘常驻、自动更新、简中/繁中/英三语言 |

### 界面预览

| 硬件监控 | 系统优化 | 音乐播放 |
| --- | --- | --- |
| [![硬件监控](docs/screenshots/hardware.png)](docs/screenshots/hardware.png) | [![系统优化](docs/screenshots/system-optimize.png)](docs/screenshots/system-optimize.png) | [![音乐播放](docs/screenshots/music-player.png)](docs/screenshots/music-player.png) |

## 下载安装

系统要求：**Windows 10 22H2 或更高版本（64 位）**，建议 4 GB 以上内存。

<a href="https://apps.microsoft.com/detail/9MWKLDP3PTB1">
  <img src="docs/microsoft-store-badge-dark.svg" alt="从 Microsoft Store 下载 NexBox" width="205" height="56">
</a>

也可前往[官网](https://nexbox.cn)、[GitHub Releases](https://github.com/MuLiuSaMa/NexBox/releases)（或 [GitCode](https://gitcode.com/MuLiuSaMa/nexbox) / [Gitee](https://gitee.com/muliuawa/nexbox) 发布页）下载最新安装程序。

## 从源码构建

前置要求：Windows + Rust（≥ 1.99.1）+ .NET SDK（10.x）+ Visual Studio Build Tools（C++ 桌面开发工作负载）；Node.js（20+）仅用于 npm 脚本入口。

```bash
git clone https://github.com/MuLiuSaMa/NexBox.git
cd NexBox
npm install

# 构建硬件监控子进程（首次或监控器改动后执行）
npm run build:monitor

# 开发模式（dev-fast profile，监听改动重编并拉起）
npm run rune:dev

# 发布版本（薄壳 NexBox.exe + 应用库 NexBox.dll）
npm run rune:build
```

发布产物输出在 `desktop/target/dist-release/`（薄壳 `NexBox.exe` 配合 `NexBox.dll` 运行），安装包由 `npm run release` 一条命令构建生成。

| 常用命令 | 作用 |
| --- | --- |
| `npm run release` | 一键构建 Rune release 并打包 Windows 安装包（输出 `installer/NexBox_<版本>_Windows_x86_64.exe`） |
| `npm run build:store` | 构建商店版 release（带 `store-build` feature），输出 `desktop/target/dist-store/` |
| `npm run msix:store` | 一键构建商店版并打包签名 MSIX（最小能力模式，输出 `msix/NexBox_<版本>_x64_mincaps.msix`） |
| `npm run clean:debug` / `clean:all` | 清理 debug 缓存 / 全部构建缓存与打包临时文件 |

## 架构与目录

主界面为 **Rune 原生渲染**，经 `cmd_bridge` 命令桥与事件总线调用 Rust 服务层 `nexbox_lib`，再落到 Windows 原生能力（Win32 / WMI / NVML / NVAPI），不经过 WebView；仅少数登录与网页辅助窗口按需使用原生 WebView2。硬件监控由独立 .NET 子进程采集，实现故障隔离。

-   `desktop/` — 主程序 Cargo workspace（`src/` 后端服务层、`apps/desktop` Rune 界面、`crates/nexbox-rune-base` 共享基础层、`crates/nx-dl-engine` 下载引擎）
-   `monitor/` — C# 硬件监控子进程；`installer/`、`uninstaller/` — 独立安装器与卸载器工程
-   `msix/`、`scripts/` — MSIX 打包与开发构建脚本；完整模块划分、数据流与扩展指引见 [ARCHITECTURE.md](ARCHITECTURE.md)

## 测试

单元测试覆盖下载分片调度、代理配置、Winapp2 规则解析、音乐平台 API、显示缓存与显示滤镜等核心逻辑：

```bash
cargo test --workspace --manifest-path desktop/Cargo.toml
cargo check --workspace --manifest-path desktop/Cargo.toml
python scripts/check-rune-arch.py
```

CI（[.github/workflows/ci.yml](.github/workflows/ci.yml)）在 push / PR 时自动执行监控器构建、架构守卫、`cargo check --workspace` 与 `cargo test --workspace`。提交代码前请确保上述命令通过，并参阅 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [Code of Conduct](CODE_OF_CONDUCT.md)。

## 许可证

本项目基于 [GPL-3.0](LICENSE) 许可证开源，附加条款见 [LICENSE.EXTRA](LICENSE.EXTRA)（分发修改后的版本时适用）。

## Star History

<p align="center">
  <a href="https://star-history.com/#MuLiuSaMa/NexBox&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=MuLiuSaMa/NexBox&amp;type=Date&amp;theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=MuLiuSaMa/NexBox&amp;type=Date">
      <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=MuLiuSaMa/NexBox&amp;type=Date" width="80%"></picture></a></p>