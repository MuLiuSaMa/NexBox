# MC 启动器（Minecraft Java 版）

NexBox 内置的 Minecraft Java 版启动器：在同一个原生 Rune 界面里完成正版 / 离线登录、版本下载与安装、模组加载器安装、启动游戏、联机与服务器管理。所有游戏数据都在本机处理，不上传账号或游戏文件。

> 本项目不是 Mojang Studios 或 Microsoft 的官方产品，与二者没有任何关联。Minecraft 是 Mojang Studios 的商标。

## 1. 入口与界面

侧边栏新增 **MC 启动器** 入口（位置在「喜加一」之后，可在 设置 → 通用 → 导航栏按钮显示 中隐藏或拖动排序）。图标为透明底黑白 WebP（深色主题白色剪影 `assets/minecraft-dark.webp`，浅色主题黑色剪影 `assets/minecraft-light.webp`），悬停 / 选中时切换为主题色。

页面顶部是胶囊状导航（`island_tabs`，活动项主题色滑块），四个分页：

| 分页 | 功能 |
| --- | --- |
| **启动** | 登录卡片（正版 / 离线）+ 启动游戏卡片 |
| **下载** | 原版版本列表、加载器安装（Fabric / Quilt / Forge / NeoForge）、下载进度 |
| **联机** | 房间联机（复用「游戏联机助手」EasyTier 虚拟网络）+ 服务器列表 |
| **设置** | 游戏目录、Java、内存、分辨率、JVM 参数、下载源、并发数、Microsoft 客户端 ID |

## 2. 快速开始

1. 打开 **下载**，等待版本清单加载，在「正式版」列表中点选一个版本 → **安装**（例如 `1.21.4`）。
2. 打开 **启动**：
   - 没有正版账号：切到「离线」，输入 1–16 位字母/数字/下划线用户名 → **创建并登录**；
   - 有正版账号：按下一节配置 Microsoft 应用后点击 **使用 Microsoft 账号登录**。
3. 选择刚安装的版本 → **启动游戏**。首次启动会使用自动检测到的 Java 与推荐内存。

## 3. 正版登录与 Microsoft Entra 应用注册

正版登录使用 OAuth 2.0 授权码 + PKCE（S256），通过系统浏览器完成授权，本机临时监听 loopback 回调（`http://localhost:<随机端口>/callback`），支持设备代码流（`https://microsoft.com/link` 输入代码）作为备用。启动器内不会出现密码输入框。

### 3.1 注册应用（Azure / Microsoft Entra 管理中心）

1. 打开 <https://entra.microsoft.com> → **应用注册** → **新注册**。
2. 按下面填写：

   | 字段 | 选择 |
   | --- | --- |
   | 名称 | 任意名称（如 `NexBox MC`），**不要包含 Minecraft / Mojang 字样** |
   | 受支持的帐户类型 | **仅个人 Microsoft 帐户**（Personal Microsoft accounts only） |
   | 重定向 URI | 平台选 **移动和桌面应用程序**（Mobile and desktop applications），值填 `http://localhost/callback` |

3. 注册后，在应用「概述」页复制 **应用程序(客户端) ID**。
4. 进入应用的 **身份验证**（新版门户叫 **Authentication (Preview)**）：
   - 确认「移动和桌面应用程序」下存在 `http://localhost/callback`；
   - 页面底部 **高级设置 → 允许公共客户端流** 设为 **是**（设备代码流需要）；
   - 点击 **保存**。
   - 找不到开关时可在 **清单（Manifest）** 中确认：

     ```json
     "signInAudience": "PersonalMicrosoftAccount",
     "allowPublicClient": true,
     "publicClient": { "redirectUris": ["http://localhost/callback"] }
     ```

5. **不需要客户端密码**，也**不要**添加 Microsoft Graph 等 API 权限；登录时 scope 固定为 `XboxLive.signin offline_access`。
6. 将 **应用程序(客户端) ID** 填入 NexBox：**MC 启动器 → 设置 → Microsoft 客户端 ID → 保存设置**。留空时使用内置默认客户端 ID。

> 说明：Entra 对 loopback 重定向 URI 忽略端口，所以注册 `http://localhost/callback` 即可，启动器每次可以临时监听任意空闲端口。授权端点使用 `/consumers`，与「仅个人 Microsoft 帐户」对应。

### 3.2 Mojang 应用审核（重要）

新注册的 Azure 应用在通过 Mojang 审核前无法调用 `login_with_xbox`，登录最后一步会报：

```
Minecraft 服务拒绝了此应用的登录请求（Invalid app registration）：新注册的 Azure 应用需要先通过 Mojang 审核（aka.ms/mce-reviewappid）
```

请到 <https://aka.ms/mce-reviewappid> 提交 **Client ID + Tenant ID** 等待审核。审核通过前：

- 离线登录、版本下载 / 安装、联机、设置全部可用；
- 正版登录会停在 Minecraft 服务校验一步并显示上述提示。

### 3.3 登录流程

```
系统浏览器 OAuth2 授权码 + PKCE（或设备代码流）
  → Microsoft OAuth access_token / refresh_token（offline_access）
  → Xbox Live: user.authenticate（RpsTicket = d=<access_token>）
  → XSTS: xsts/authorize（RelyingParty = rp://api.minecraftservices.com/）
  → Minecraft: authentication/login_with_xbox
  → entitlements/mcstore 检查是否拥有 Minecraft Java 版
  → minecraft/profile 获取 UUID、玩家名与皮肤
  → 缓存皮肤头部头像（minecraft/avatars/<uuid>.png）并保存账号
```

- 令牌过期前 5 分钟或启动游戏前自动用 `refresh_token` 刷新，并重新换取 Xbox / Minecraft 令牌。
- 错误会给出可读提示：未拥有游戏、没有角色档案、Xbox 账号不存在（`XErr 2148916233`）、未成年人账号（`2148916238`）、地区限制（`2148916235`）、应用未审核等。
- 支持多账号：登录卡片下方列出所有账号，可切换当前账号、刷新资料或退出。

### 3.4 离线登录

- 用户名 1–16 位，仅允许字母、数字、下划线。
- 离线 UUID 使用标准算法 `UUID.nameUUIDFromBytes("OfflinePlayer:<name>")`（MD5，version 3）。
- 离线模式只能进入单机与离线验证服务器，不能进入正版验证服务器。

## 4. 下载与安装

### 4.1 原版版本

- 版本清单来自 `https://piston-meta.mojang.com/mc/game/version_manifest_v2.json`（本地缓存 10 分钟，可手动刷新）。
- 支持筛选：正式版 / 快照 / 旧版（Beta + Alpha）/ 全部，可按版本号搜索；列表最多显示 100 条，搜索可缩小范围。
- 安装一个版本会下载并校验：
  - 客户端 jar（`versions/<id>/<id>.jar`，SHA1 校验）
  - 版本 JSON（`versions/<id>/<id>.json`）
  - 按操作系统规则过滤后的依赖库（`libraries/`，支持 `downloads.artifact`、Maven `url` 与旧版 `natives` 分类器）
  - 资源索引与全部资源对象（`assets/indexes/`、`assets/objects/`，按 hash 去重，SHA1 校验）
  - 日志配置（`assets/log_configs/`）
  - 旧版 `virtual` / `map_to_resources` 资源索引会额外展开到 `assets/virtual/<index>/`
- 已存在且 SHA1（或大小）一致的文件会跳过；下载失败自动重试并切换镜像。

### 4.2 模组加载器

在「安装加载器」卡片中选择加载器、游戏版本与加载器版本：

| 加载器 | 实现 |
| --- | --- |
| **Fabric** | 读取 `meta.fabricmc.net/v2/versions/loader/<mc>/<ver>/profile/json`，保存合并版本 JSON 并下载 Fabric 依赖库 |
| **Quilt** | 读取 `meta.quiltmc.org/v3/versions/loader/<mc>/<ver>/profile/json` |
| **Forge** | 下载 `maven.minecraftforge.net` 官方 installer jar，调用本机 Java 以 `--installClient <游戏目录>` 安装（自动补 `launcher_profiles.json`） |
| **NeoForge** | 下载 `maven.neoforged.net` 官方 installer jar 并以 `--installClient` 安装（支持 MC 1.20.2+） |

加载器版本列表分别来自 Fabric / Quilt 元数据 API、Forge / NeoForge 的 `maven-metadata.xml`。Forge / NeoForge 安装器运行日志会写入后台日志，失败时返回末尾输出。

### 4.3 下载源与并发

- **自动**（默认）：优先官方地址，失败（网络错误 / 非 2xx / 校验失败）时自动回退 BMCLAPI 镜像。
- **官方**：只使用 Mojang / 各加载器官方地址。
- **BMCLAPI 镜像**：`piston-meta / launchermeta / piston-data / launcher.mojang.com → bmclapi2.bangbang93.com`，`libraries.minecraft.net → /maven`，`resources.download.minecraft.net → /assets`，`maven.minecraftforge.net → /maven`。
- 并发数默认 16，可在设置中调整 1–32。
- 进度通过事件 `mc-download` 推送（阶段：准备 / 版本清单 / 版本信息 / 客户端 / 依赖库 / 资源文件 / 日志配置 / 加载器）。

## 5. 启动游戏

启动前会：

1. 读取版本 JSON；若存在 `inheritsFrom`（Fabric / Quilt / Forge / NeoForge 版本）则递归加载父版本并合并主类、库、参数、资源索引与 Java 版本要求。
2. 选择 Java：手动指定路径优先；否则按版本 `javaVersion.majorVersion` 从自动检测结果中选择匹配主版本（没有完全匹配时取更高的最小版本）。版本要求高于所选 Java 时给出明确错误。
3. 解压旧版 `natives` jar 到 `versions/<id>/natives`（遵循 `extract.exclude`，跳过 `META-INF/`）。
4. 组装类路径（客户端 jar + 规则允许且存在的库；缺失库会提示重新安装），替换所有 `${...}` 占位符（`auth_player_name`、`auth_uuid`、`auth_access_token`、`auth_xuid`、`user_type`、`assets_root`、`natives_directory`、`classpath` 等）。
5. 拼接 JVM 参数：`-Xms/-Xmx`、版本 `arguments.jvm`（或旧版默认 `-Djava.library.path` + `-cp`）、log4j 配置、额外 JVM 参数；游戏参数：版本 `arguments.game`（或旧版 `minecraftArguments` 字符串）。
6. 附加窗口参数：分辨率（`--width/--height`）、全屏（`--fullscreen`）、一键进服（1.20+ 使用 `--quickPlayMultiplayer host:port`，旧版本使用 `--server host --port port`）。
7. 以 `javaw.exe`（优先）或 `java.exe` 启动，工作目录为游戏目录，stdout/stderr 写入 `minecraft/logs/launch-<时间戳>.log`；后台任务跟踪进程退出码并通过 `mc-launch` 事件更新界面，支持「结束游戏」。

内存：自动模式按物理内存的 40% 推荐（1–8 GB，按 256 MB 对齐）；手动模式可在 512 MB 到「物理内存 − 1 GB」之间调整。

版本隔离：开启后每个版本使用独立游戏目录 `versions/<id>/game`，存档、模组、资源包互不影响；关闭时统一使用游戏目录（默认 `%APPDATA%\.minecraft`）。

## 6. 联机

### 6.1 房间联机

复用「游戏联机助手」的 EasyTier 虚拟网络（no_tun 模式 + 本机端口转发 + 局域网世界广播），不需要公网 IP 或端口映射：

- **房主**：在游戏里进入单人世界 → 对局域网开放，记下聊天栏提示的端口号 → 在「创建房间」中填写端口（默认 25565）并创建。启动器会建立虚拟网络并广播局域网世界；把生成的邀请码发给好友。
- **好友**：粘贴邀请码加入房间，等待状态就绪后使用显示的本地地址 `127.0.0.1:<端口>`（可直接点击「用该地址启动游戏」，或在 Minecraft 多人游戏中添加该地址）。
- 首次使用会自动下载 EasyTier 联机组件（显示下载进度）。
- 房间联机与「游戏联机助手」共用同一个会话，同一时间只能运行一个房间；停止后可在任一处重新创建。

### 6.2 服务器列表

- 添加 / 编辑 / 删除服务器（名称可选，地址支持 `host`、`host:port`、`[ipv6]:port`，默认端口 25565）。
- 使用 Minecraft SLP（Server List Ping）协议查询：在线状态、延迟（Ping/Pong）、版本名、在线人数 / 上限、MOTD（自动展开聊天组件并去掉 `§` 颜色代码）。
- **进服** 会使用「启动」页选中的版本与当前账号启动游戏，并自动连接该服务器。

## 7. 设置项

配置保存在 `<数据目录>/minecraft/config.json`（设置页修改后点「保存设置」生效）：

| 键 | 说明 |
| --- | --- |
| `game_dir` | 游戏目录，默认 `%APPDATA%\.minecraft` |
| `java_path` | Java 可执行文件路径；留空自动检测 |
| `memory_mode` | `auto` 或 `manual` |
| `memory_mb` | 手动内存（MB） |
| `jvm_args` | 额外 JVM 参数，空格分隔 |
| `width` / `height` | 窗口分辨率，0 表示使用游戏默认值 |
| `fullscreen` | 全屏启动 |
| `isolated` | 版本隔离 |
| `download_source` | `auto` / `official` / `bmclapi` |
| `concurrency` | 下载并发数 1–32 |
| `client_id` | Microsoft 客户端 ID；留空使用内置默认值 |

Java 自动检测来源：`JAVA_HOME`、`PATH`、注册表（JavaSoft JDK/JRE）、常见厂商目录（Oracle、Eclipse Adoptium/Temurin、Microsoft、Zulu、BellSoft、Amazon Corretto、JetBrains、OpenJDK、`.jdks`、`.gradle/jdks`、`.minecraft/runtime` 等）。设置页可查看检测结果、一键选用或重新检测。

## 8. 数据目录与文件布局

- 启动器数据：`%APPDATA%\NexBox\minecraft\`（或 `NEXBOX_DATA_DIR` 指定目录下的 `minecraft/`）
  - `config.json` 设置
  - `accounts.json` 账号（含刷新令牌，仅保存在本机）
  - `servers.json` 服务器列表
  - `avatars/<uuid>.png` 皮肤头部头像缓存
  - `logs/launch-*.log` 启动日志
  - `cache/` Forge / NeoForge 安装器缓存
  - `meta/version_manifest_v2.json`、`meta/versions/<id>.json` 元数据缓存
- 游戏目录（默认 `%APPDATA%\.minecraft`）：
  - `versions/<id>/<id>.json`、`versions/<id>/<id>.jar`、`versions/<id>/natives/`
  - `libraries/` 依赖库
  - `assets/indexes/`、`assets/objects/`、`assets/log_configs/`、`assets/virtual/`
  - `launcher_profiles.json`（Forge / NeoForge 安装时自动创建）

## 9. 后端接口

后端模块：`desktop/src/minecraft/`（`mod.rs`、`config.rs`、`auth.rs`、`meta.rs`、`download.rs`、`install.rs`、`launch.rs`、`java.rs`、`servers.rs`），命令经 `cmd_bridge` 以 `mc_*` 暴露：

| 命令 | 说明 |
| --- | --- |
| `mc_get_state` | 聚合状态：配置、账号、已安装版本、Java 列表、启动/下载/登录状态、系统内存 |
| `mc_save_config` | 校验并保存设置 |
| `mc_pick_game_dir` / `mc_pick_java` / `mc_refresh_java` | 目录/文件选择与 Java 重新检测 |
| `mc_list_versions` / `mc_list_loaders` | 版本清单与加载器版本列表 |
| `mc_install_version` / `mc_uninstall_version` | 安装（可带加载器）/ 卸载版本 |
| `mc_auth_begin` / `mc_auth_cancel` | 发起正版登录（`browser` / `device`）/ 取消 |
| `mc_offline_login` / `mc_auth_logout` / `mc_auth_set_active` / `mc_refresh_account` | 离线登录、账号管理 |
| `mc_launch_game` / `mc_get_launch_state` / `mc_kill_game` | 启动游戏（可选 `server` 一键进服）、查询状态、结束进程 |
| `mc_servers_list` / `mc_server_add` / `mc_server_update` / `mc_server_remove` / `mc_server_ping` | 服务器列表 CRUD 与 SLP 查询 |
| `mc_open_path` | 打开游戏目录 / 版本目录 / 日志目录 / 数据目录 |

事件（`AppContext` 事件总线）：`mc-download`、`mc-auth`、`mc-launch`、`mc-accounts`、`mc-config`。房间联机直接复用 `game_tunnel_*` 命令与 `game-tunnel-state` 事件。

## 10. 故障排查

| 现象 | 处理 |
| --- | --- |
| 登录提示 `Invalid app registration` | Azure 应用未通过 Mojang 审核，到 <https://aka.ms/mce-reviewappid> 提交 Client ID 与 Tenant ID |
| 登录提示客户端 ID 无效 / 重定向 URI 错误 | 确认帐户类型为「仅个人 Microsoft 帐户」、重定向 URI 为 `http://localhost/callback`（移动和桌面应用程序平台），且设置里填写的 Client ID 正确 |
| 设备代码登录失败 | 在应用的「身份验证」中开启「允许公共客户端流」；或改用浏览器登录 |
| 浏览器回调超时 | 本机防火墙可能拦截了 loopback 端口，改用「设备代码登录」 |
| 提示未拥有 Minecraft Java 版 | 确认登录的是购买了游戏的 Microsoft 账号；Xbox 账号需先在 xbox.com 创建个人资料 |
| 未检测到 Java / 版本需要更高 Java | 安装对应主版本的 Java（如 1.21 需要 Java 21，1.17–1.20 需要 Java 17，1.16 及更早多为 Java 8），在设置中手动指定 `javaw.exe` 或刷新检测 |
| 启动提示缺少库文件 | 到「下载」重新安装该版本（会跳过已校验通过的文件并补齐缺失项） |
| 下载很慢或失败 | 设置 → 下载源切换为 BMCLAPI 镜像，或调低并发数后重试 |
| Forge / NeoForge 安装失败 | 查看返回的安装器日志末尾；确认本机 Java 可用、网络可访问对应 Maven 仓库，并关闭占用游戏目录的程序 |
| 联机房间无法建立 | 确认首次使用已完成 EasyTier 组件下载；房间联机与「游戏联机助手」互斥，先停止另一处正在运行的房间 |
| 服务器显示离线 | 检查地址与端口；部分服务器禁止查询或需要正版验证；局域网世界需先由房主创建房间 |
| 游戏异常退出 | 在启动卡片展开「启动日志」查看最后输出，日志文件位于 `%APPDATA%\NexBox\minecraft\logs\` |

## 11. 验证与测试

```bash
cargo check --workspace --manifest-path desktop/Cargo.toml
cargo test --workspace --manifest-path desktop/Cargo.toml
python scripts/check-rune-arch.py
```

后端单元测试覆盖：离线 UUID、配置归一化与账号存储、Java 版本解析与选择、Maven 路径 / 规则判定 / 参数模板 / 版本合并、镜像 URL 重写与 SHA1 校验、资源索引与加载器安装规划、版本扫描与加载器识别、启动参数拼接（现代与旧版格式）、SLP 封包与聊天组件展开、OAuth PKCE 校验等。
