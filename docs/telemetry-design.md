# NexBox 使用统计（遥测）方案设计文档

> 状态：方案设计（暂不写代码）
> 日期：2026-12-26
> 适用范围：NexBox Windows 桌面端（含普通安装包与 Microsoft Store MSIX 包），预留 Android 端扩展字段

---

## 1. 目标与需求拆解

搭建一个轻量级服务端统计系统，客户端定时上报极简匿名心跳，服务端对外（管理员）提供统计查询接口，回答以下 5 个问题：

| 需求原话 | 指标定义 | 统计口径与说明 |
| --- | --- | --- |
| 当前用户 | **当前在线设备数（CCU）** | 最近 `N` 秒（建议 180s，即 3 分钟）内服务端收到过心跳的去重 `install_id` 数量。建议同时拆分为「前台活跃」（窗口可见/聚焦）与「后台在线」（最小化/托盘运行），因为工具箱类软件常驻托盘，两者差异很大 |
| 当天用户 | **当日活跃设备数（DAU）** | 今日 00:00 至当前时刻（按 UTC+8 东八区切日），至少上报过一次心跳的去重 `install_id` 数 |
| 当月用户 | **当月活跃设备数（MAU）** | 当月 1 日 00:00 至当前时刻（UTC+8 自然月）去重 `install_id` 数；可附加「近 30 天滚动 MAU」作为扩展 |
| 那一天用户最高 | **两个维度都覆盖，避免歧义** | ① **最高日活（DAU 峰值）**：历史上 DAU 最高的是哪一天、数值多少（附日活 Top N 榜单）；② **历史最高同时在线（PCU 峰值）**：历史同一时刻在线人数最高纪录及其具体日期与时间点 |
| 什么时段人最多 | **时段分布（Hourly Distribution）** | ① **当日实时分时曲线**：今天每 1 分钟/5 分钟的在线人数曲线与今日峰值时段；② **近 7 天 / 近 30 天 0~23 点小时分布**：每个小时的平均同时在线人数与去重活跃人数，找出黄金时段（如 20:00–21:00） |

> 「什么时段人最多」的业务价值：NexBox 的公告（`notice.json`）、广告位（`ads.json`）、新版本发布与强制更新提示，都适合放在用户在线峰值时段前推送，触达率最高。

---

## 2. 前提约束与项目现状（重要）

### 2.1 代码与架构现状

- 桌面端为 Tauri v2（Rust + React），已启用 `tauri-plugin-single-instance`：**同一台机器正常只有一个桌面进程实例**，同一 `install_id` 不会因多开重复计数。
- 已区分 Microsoft Store 构建：`Cargo.toml` 中有 `store-build` feature 与 `src-tauri/tauri.store.conf.json`，上报时通过该 feature 自动区分渠道 `channel: "store" | "setup"`。
- Rust 侧已具备全部所需依赖：`reqwest`（json）、`tokio`（full）、`uuid`（v4）、`chrono`，以及 `tauri-plugin-store`（本地持久化配置）。
- 设置页（`SettingsPage.tsx`）已有成熟的布尔开关持久化模式（如 `nexbox_announcement_enabled`），新增「匿名统计开关」可直接复用同一套机制。
- 目前项目没有自有后端业务服务器：公告、广告、贡献者列表均走 Gitee 仓库静态 JSON；更新走 GitCode / GitHub Releases。因此本方案需要一台独立的小服务器（或复用你现有的 VPS）+ 一个 HTTPS 域名。

### 2.2 隐私与口碑红线（NexBox 特有，必须重视）

1. **产品定位敏感**：NexBox 自身带有「系统优化 → 隐私与遥测」功能（帮用户关闭 Windows 遥测服务、错误报告等），`df-stats.md` 也明确承诺过「数据仅在本地处理，不上传任何服务器」。如果我们悄悄加上上报，一旦被社区发现，口碑反噬风险极高。
2. **GPL-3.0 开源**：客户端代码完全公开，任何编译进客户端的密钥/签名盐都能被扒出来。因此**不要指望客户端密钥防伪造**，只能做防君子不防小人的校验 + 服务端限流兜底。
3. **采集最小化原则**：
   - 只采集：随机匿名 ID、应用版本号、构建渠道、Windows 大版本/架构、前后台状态、服务端接收时间。
   - **绝不采集**：Windows `MachineGuid` 原文、硬件序列号/MAC 地址、游戏账号与战绩、用户路径、进程列表、优化项开关状态、精准 IP 落库（IP 仅用于内存/Redis 短期限流，禁止写入统计表和长期日志）。
4. **必须提供显眼开关**：设置 → 通用设置中增加「匿名使用统计」开关，文案写清楚只统计在线人数与版本分布。关闭后**立即停止定时器与一切网络请求**，卸载残留任务为零。
5. **默认开启还是默认关闭（opt-out vs opt-in）**：
   - 推荐 **默认开启、允许一键关闭（opt-out）**：在更新日志、README 和设置页明确公示。原因：优化工具的用户群体对隐私高度敏感，若默认关闭（opt-in），开启率可能不足 10% 且样本严重失真（剩下的都是不看设置的普通用户），DAU/时段分布参考价值大幅下降。
   - 如果你希望绝对保守，也可选默认关闭（opt-in），但需接受统计数字远低于真实用户量。

---

## 3. 核心指标计算口径设计

### 3.1 时间与去重基准

- **统一时区**：所有「当天 / 当月 / 小时时段 / 日切」全部按 **UTC+8（Asia/Shanghai）** 计算。即使服务器系统时区是 UTC，也必须在代码里显式转换为 `UTC+8` 后再取日期和小时，禁止依赖服务器本地时区。
- **一律使用服务端时间**：客户端上报的时间戳仅作参考，**服务端收到请求的当前时间**才作为在线有效时间、DAU 归属日和时段归属依据。原因：用户电脑系统时间不准的情况很常见（尤其系统优化类工具用户会改时间/时区），信任客户端时钟会导致某用户心跳被打到错误的日期或未来时间。
- **去重单位**：`install_id`（首次启动生成的随机 UUID v4，持久化在本地配置文件 `install_id` 字段中）。
  - 优点：与硬件解绑、无法反推用户身份、合规干净。
  - 代价：用户卸载并删除配置后重装会视为新设备；但**同一天内**无论重启多少次、重装多少次，DAU 都只算 1 次。对于「看活跃规模与趋势」完全够用，不建议为了防重装而用机器码哈希（容易引发隐私争议）。

### 3.2 五个指标的具体算法

#### ① 当前用户（实时在线 CCU）
- 维护一个「最近心跳登记表」，记录 `install_id -> 最后心跳时间`（另存一份前台在线集合 `fg_install_ids`）。
- 每次查询或每分钟采样时：剔除 `最后心跳时间 < 当前时间 - 180s` 的记录，剩余数量即 `online_now`；其中状态为前台的剩余数量即 `online_foreground`，差值为 `online_tray`（托盘/后台）。
- **为什么是 180s 而不是 60s**：心跳间隔设为 60s，如果用户某一次心跳因网络抖动/代理超时丢了，60s 窗口会把他误判为离线，导致曲线锯齿状剧烈波动。180s（容忍连续丢 2 次心跳）能让在线曲线平滑且真实。若追求更灵敏，可用 120s。

#### ② 当天用户（DAU）与 ③ 当月用户（MAU）
- 以 `install_id` 为元素做集合去重（推荐 Redis HyperLogLog，或 SQL 去重表，见第 5 节）。
- 今日 DAU = 今日集合的基数；当月 MAU = 当月集合的基数。
- 每天 00:05（UTC+8）定时任务把「昨天 DAU」固化写入关系型数据库的日汇总表，防止 Redis 键过期后丢失历史。当月 MAU 不需要落库任务，因为当月 HLL 键一直滚动更新到月底，月底随日汇总任务一起存档「月度 MAU」快照。

#### ④ 那一天用户最高（峰值日活 & 峰值在线）
- **DAU 峰值**：在日汇总表中按 `dau DESC, date ASC` 排序取第一条，即得 `{ max_dau, max_dau_date }`。同时支持 `ORDER BY dau DESC LIMIT 10` 给出历史 Top 10 高峰日。
- **同时在线峰值（PCU）**：服务端每分钟整点采样一次当前的 `online_now`，与历史最大值比较，若刷新纪录则更新 `{ max_online, max_online_time }`。当天内的 `peak_online` 也同步从分钟序列取 `MAX()` 得到。

#### ⑤ 什么时段人最多
区分两种口径，两者结合看才不会误读：
- **口径 A：平均同时在线人数（推荐主口径）**
  - 统计近 7 天 / 近 30 天内，每个小时 `HH:00 ~ HH:59` 的所有分钟采样在线数的平均值 `avg_online`。
  - 优点：直接反映「晚上 8 点大概有多少人开着软件」，不受「某用户只打开 10 秒」干扰。
- **口径 B：小时去重活跃人数（UV）**
  - 每个小时一个去重集合，统计这一小时里至少心跳过一次的总人数。
  - 反映「这个小时总共触达过多少人」，适合做推送公告触达估算。
- 输出时两个值都给，并计算 `top_hour`（平均在线最高的小时，例如 `20` 点），服务端直接给出人类可读结论如 `"20:00 - 21:00"`。

---

## 4. 客户端上报方案设计（不写实现代码，仅定规范）

### 4.1 放在 Rust 侧而不是前端 WebView 侧

建议在 `src-tauri/src/` 新增独立模块（如 `telemetry.rs`）负责心跳，原因：
1. NexBox 大量时间处于**最小化到系统托盘 / 窗口隐藏**状态。WebView 隐藏后前端 `setInterval` 会被浏览器节流（甚至分钟级才触发一次）或被挂起，导致托盘在线用户大量漏报。
2. Rust 的 `tokio` 定时器不受窗口可见性影响，且能直接挂接 Tauri 应用退出事件（`RunEvent::ExitRequested`）和窗口显示/隐藏事件来更新 `state`（`fg` / `tray`）。

### 4.2 心跳节奏与异常策略

| 场景 | 行为设计 |
| --- | --- |
| 启动完成 | 初始化 `install_id`（不存在则 `Uuid::new_v4()` 生成并落盘）→ 若开关开启，延迟 3~10 秒随机时间发首次心跳（避开启动高峰与与其他请求争抢） |
| 周期心跳 | 每 **60 秒** 一次，叠加 **±10 秒随机抖动（Jitter）**。防止所有客户端整齐地在整分钟同时发请求造成服务端「雷鸣群羊」尖峰 |
| 电脑睡眠/休眠唤醒 | **关键细节**：tokio 定时器默认策略在系统睡眠唤醒后会把错过的 tick 瞬间连续补发（Burst）。必须将错过周期策略设为 **`MissedTickBehavior::Skip`**：唤醒后最多立即补 1 次当前心跳，后续按正常间隔走，**绝不密集连发** |
| 正常退出（托盘退出/关闭进程） | 尽力发送一次 `event: "exit"`（超时限制 1.5~2 秒），**发不出去或超时直接退出，绝不阻塞关闭流程**。收不到 exit 的服务端会在 180 秒后自然将其剔除 |
| 请求超时与失败 | 单次请求超时设为 **5 秒**。失败完全静默，不弹窗、不写错误提示到 UI；连续失败 3 次后进入退避（间隔拉长到 5 分钟，恢复成功后回到 60 秒） |
| 开关切换为关闭 | 立即取消 `tokio` 定时任务句柄，清空内存状态。可选发最后一次 `opt_out` 标记（也可以不发，推荐不发，切干净最彻底） |
| 心跳丢失补发 | **不补发历史心跳，不建离线队列**。过期的心跳对「当前在线」无意义，补发会污染日活和时段曲线 |

### 4.3 心跳接口契约

`POST {API_BASE}/api/v1/telemetry/heartbeat`

请求头：
- `Content-Type: application/json`
- `User-Agent: NexBox/<version>`（便于 Nginx 层把心跳日志与普通网页访问分开或单独不记日志）

请求体字段：

| 字段 | 类型 | 必填 | 示例 | 说明 |
| --- | --- | --- | --- | --- |
| `install_id` | string | 是 | `"f47ac10b-58cc-4372-a567-0e02b2c3d479"` | UUID v4 格式，服务端做正则校验，非法直接 400 |
| `app_ver` | string | 是 | `"11.2.5"` | 应用版本号，长度限制 ≤ 24，用于版本分布统计 |
| `channel` | string | 是 | `"setup"` / `"store"` | 安装包渠道（普通安装 / 微软商店版），编译期 `cfg!(feature = "store-build")` 决定 |
| `platform` | string | 否 | `"windows"` | 默认 `windows`，预留 Android 端接入 |
| `os_ver` | string | 否 | `"win11-23h2"` 或 `"22631"` | 仅大版本号/Build 号，不采详细补丁版本，用于看 Win10/Win11 占比（可选扩展） |
| `arch` | string | 否 | `"x86_64"` | 架构，固定枚举 |
| `state` | string | 是 | `"fg"` / `"tray"` | `fg` = 窗口可见且未最小化；`tray` = 隐藏/最小化/托盘后台 |
| `event` | string | 否 | `"start"` / `"tick"` / `"exit"` | 默认 `tick`；`exit` 收到后服务端可立即将该 `install_id` 从在线 ZSET 移除（更快感知下线） |
| `client_ts` | number | 否 | `1766700000000` | 客户端毫秒时间戳，仅用于排查时钟偏移，不参与统计分桶 |

服务端响应：
- 成功：`200 OK`
  ```json
  { "ok": true, "next_interval": 60 }
  ```
  - `next_interval`（秒）：允许服务端动态下发心跳间隔（例如服务器压力大或遭到刷量攻击时，返回 `300` 让所有客户端自动降频到 5 分钟一次，无需发版即可削峰）。客户端对返回值做安全夹取（只允许在 `30` ~ `600` 之间生效）。
- 参数错误：`400`（客户端忽略，不重试轰炸）
- 限流：`429`（客户端按退避策略延后）
- 也可直接返回 `204 No Content` 省字节，但推荐返回带 `next_interval` 的极简 JSON，保留动态调控能力。

---

## 5. 服务端架构与存储设计

给出两套方案：**方案 A（推荐，标准组合）** 与 **方案 B（极简零依赖组合）**。接口层完全一致，仅底层统计实现不同，后期可平滑迁移。

### 5.1 方案 A：Node.js + Redis + SQLite/PostgreSQL（推荐）

- **接入层**：Node.js（Fastify 或 Express，你 GUNS 项目用过 `server.js`，Node 技术栈最顺手；若偏好 Go 用 Gin/Echo 同理）。前置 Nginx / Caddy 负责 HTTPS 证书与反向代理。
- **Redis（热数据与实时计算）**：
  - 利用 Redis 原生结构，无需复杂计算即可得到精确在线数与近似去重 UV（HyperLogLog 误差率约 0.81%，统计在线规模完全足够且内存极小，1 个键仅约 12KB）。
- **关系型数据库（冷数据与永久存档）**：
  - 用户量小/单 VPS 图省事用 **SQLite（WAL 模式）**（单文件备份，零运维）；
  - 已有现成实例则用 **PostgreSQL / MySQL**。

#### Redis 键结构设计

设 `date` 为 UTC+8 日期 `YYYY-MM-DD`，`month` 为 `YYYY-MM`：

| 键名 | 类型 | 内容 | TTL / 清理策略 | 用途 |
| --- | --- | --- | --- | --- |
| `ccu:online` | ZSET | member = `install_id`，score = 最后心跳秒级时间戳 | 每次心跳 `ZADD` 更新 score；每次统计/采样前 `ZREMRANGEBYSCORE` 删除 `< now - 180` 的成员 | **当前在线人数**：清理过期后 `ZCARD` 即为实时 CCU（O(1)） |
| `ccu:fg` | ZSET | member = `install_id`，score = 最后前台心跳时间戳 | 心跳 `state=="fg"` 时 `ZADD` 更新；`state=="tray"` 时 `ZREM` 移除；同步清理 `< now - 180` | 前台活跃人数，`ZCARD` 即得；托盘数 = 总在线 - 前台 |
| `ccu:meta` | HASH | field = `install_id`，value = JSON `{ver, channel}` | 仅保留当前在在线键中的 field（每次清理过期成员时顺带 `HDEL`） | 支撑「当前在线用户的版本分布」扩展（可选） |
| `dau:{date}` | HyperLogLog | `PFADD` 上报的 `install_id` | 保留 35 天后 `EXPIRE` 自动删除（历史已由 SQL 存档） | 今日实时 DAU：`PFCOUNT` |
| `mau:{month}` | HyperLogLog | `PFADD` 上报的 `install_id` | 保留 70 天 | 本月实时 MAU：`PFCOUNT` |
| `hau:{date}:{HH}` | HyperLogLog | 该小时活跃设备集合（`HH` 为 UTC+8 小时 `00`~`23`） | 保留 35 天 | 每小时去重活跃人数（口径 B） |
| `series:{date}` | HASH | field = `HHmm`（如 `"2005"`），value = JSON `{o: 总在线, f: 前台在线}` | 保留 35 天 | 当日每分钟在线曲线（一天最多 1440 个 field，体积极小） |

> 每次心跳对 Redis 的写操作：`ZADD`（1~2 个键）+ `HSET` + `PFADD`（日、月、小时共 3 个键），用一次 Pipeline（管道）打包发送，单次往返完成，性能极高。

#### 关系型数据库表结构（永久保留）

**表 1：`telemetry_daily`（每日汇总表，一天一行）**

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `date` | TEXT / DATE (PK) | UTC+8 日期，`YYYY-MM-DD` |
| `dau` | INTEGER | 当日去重活跃设备数 |
| `peak_online` | INTEGER | 当日最高同时在线人数（来自分钟采样 MAX） |
| `peak_online_at` | TEXT | 峰值出现的时刻 `HH:mm`（例如 `"20:42"`） |
| `peak_fg_online` | INTEGER | 当日最高前台同时在线数 |
| `avg_online` | REAL | 当日有采样分钟的平均在线人数 |
| `top_hour` | INTEGER | 当日平均在线最高的小时（0~23） |
| `mau_snapshot` | INTEGER | 当日结束时点（或月末最后一天）的本月 MAU 快照 |
| `version_dist` | TEXT (JSON) | 当日活跃用户版本分布快照（可选，来自额外 HLL 或日活抽样聚合） |
| `updated_at` | TEXT | 最后更新时间 |

**表 2：`telemetry_minute`（分钟在线采样表，用于历史曲线与 PCU 精确溯源）**

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `minute_ts` | TEXT / INTEGER (PK) | 分钟粒度时间，如 `"2026-12-26 20:05"`（UTC+8）或 Unix 分钟时间戳 |
| `online` | INTEGER | 该分钟总在线人数 |
| `fg_online` | INTEGER | 该分钟前台在线人数 |

**表 3：`telemetry_hourly`（小时汇总表，一天 24 行，支撑时段分布）**

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `date` | TEXT | `YYYY-MM-DD`（与 `hour` 组成联合主键） |
| `hour` | INTEGER | 0 ~ 23 |
| `avg_online` | REAL | 该小时 60 次分钟采样的平均在线数 |
| `max_online` | INTEGER | 该小时最高同时在线 |
| `uv` | INTEGER | 该小时去重活跃人数（读取 `hau:{date}:{HH}` 的 `PFCOUNT` 固化） |

> 数据量评估：`telemetry_minute` 一年仅 52.56 万行，SQLite/PostgreSQL 处理几百万行轻飘飘；`telemetry_hourly` 一年仅 8,760 行；`telemetry_daily` 一年 365 行。完全不需要 ClickHouse 这类重型数仓。

#### 后台定时任务（Cron / 定时器）

| 触发时机 | 任务内容 | 容错要求 |
| --- | --- | --- |
| 每分钟第 5 秒（如 `12:00:05`） | 清理 `ccu:online` 过期成员 → 读取 `ZCARD` 得到在线数 → 写入 `telemetry_minute`（UPSERT）和 Redis `series:{date}` → 若超过当日 `peak_online` 则更新日表峰值 | 任务必须幂等（同一分钟重复执行结果一致） |
| 每小时第 2 分钟（如 `13:02`） | 固化上一小时的 `telemetry_hourly` 行（读取过去 60 分钟 `telemetry_minute` 求平均/最大，`PFCOUNT` 读取 `hau`） | 启动时检查过去 48 小时缺失的小时行并补算（防重启漏任务） |
| 每天 00:05（UTC+8） | 固化昨日 `telemetry_daily`（`PFCOUNT(dau:昨天)`、`telemetry_minute` 算昨日均值/峰值/最高小时）；月末最后一天同时写月度存档 | 启动时补查近 35 天内 Redis 尚有 HLL 但 SQL 缺失的日期并补齐 |
| 每 5 分钟一次 | 把「今天截至目前」的实时数据 UPSERT 进 `telemetry_daily` 的今日行 | 让只查 SQL 的接口也能拿到准实时今日数据 |

### 5.2 方案 B：无 Redis 极简版（纯 Node.js + SQLite，单进程）

如果服务器不想装 Redis（或者 1C1G 小内存机器），可以完全用 **内存 Map + SQLite** 实现：

- **当前在线**：服务端内存维护 `Map<install_id, { lastSeen, state, ver, channel }>`。每次心跳更新 Map；每分钟定时清理 `now - lastSeen > 180s` 的条目，`Map.size` 即当前在线。每分钟把快照写入 `telemetry_minute`（顺便每 30 秒把 Map 序列化到本地 JSON 文件，**防止服务重启导致当前在线人数瞬间清零**——重启后从文件恢复未过期条目即可）。
- **DAU / MAU**：SQLite 建两张轻量明细表：
  - `dau_devices(date TEXT, install_id TEXT, ver TEXT, PRIMARY KEY(date, install_id))` —— 心跳时 `INSERT OR IGNORE`，日活就是 `SELECT COUNT(*) FROM dau_devices WHERE date = ?`（走主键索引，几万行毫秒级）。数据只保留 40 天滚动清理。
  - `mau_devices(month TEXT, install_id TEXT, PRIMARY KEY(month, install_id))` —— 同理 `INSERT OR IGNORE` 算月活，保留 70 天。
- **优点**：零外部中间件，部署一个进程 + 一个 `.db` 文件就能跑，备份只需复制文件；`COUNT` 是精确值而非 HLL 近似值。
- **缺点**：心跳高频写 SQLite 需要批量合并（内存里先收集，每 10~30 秒一个事务批量 `INSERT OR IGNORE` 落盘，避免每次心跳都写磁盘）。

**选型建议**：
- 服务器**已有 Redis** → 选 **方案 A**。
- 全新小 VPS、只有几千到几万 DAU、追求极简运维 → **方案 B 反而更省心**，性能绰绰有余，且不用维护缓存与数据库一致性。
- 如果预期 DAU 在 **10 万以上** → 直接上 **方案 A**（Redis Pipeline + HLL 轻松抗高并发写）。

---

## 6. 统计查询接口设计（服务端 → 你/管理后台）

### 6.1 安全与权限

- 上报接口 `POST /api/v1/telemetry/heartbeat`：**公开无鉴权**（最多带一个固定的 `X-App-Key` 头做基本门槛过滤扫描器，但心里要清楚开源代码里藏不住真密钥）。
- 统计查询接口 `/api/v1/admin/telemetry/**`：**必须鉴权，严禁公开裸奔**（否则任何人都能看你的用户底牌或抓接口拖数据）。
  - 简单做法：请求头 `Authorization: Bearer <ADMIN_TOKEN>`，`ADMIN_TOKEN` 写在服务端环境变量里，你本地用 curl / Postman / 小网页访问时带上。
  - 增强做法：查询接口绑定在仅内网/特定端口 + SSH 隧道访问，或限制你的办公 IP。

### 6.2 接口清单

#### ① 总览仪表盘接口（最常用，一个接口拿齐你要的全部核心数字）
`GET /api/v1/admin/telemetry/overview`

返回示例：
```json
{
  "ok": true,
  "server_time": "2026-12-26T21:15:30+08:00",
  "online": {
    "now": 3240,
    "foreground": 1180,
    "tray": 2060
  },
  "today": {
    "date": "2026-12-26",
    "dau": 18420,
    "peak_online": 3512,
    "peak_online_at": "20:47",
    "top_hour": 20
  },
  "month": {
    "month": "2026-12",
    "mau": 96530,
    "avg_dau": 15830
  },
  "records": {
    "max_dau": { "value": 22105, "date": "2026-10-01" },
    "max_online": { "value": 4120, "date": "2026-10-01", "time": "20:35" }
  },
  "busiest_time": {
    "scope": "近30天",
    "top_hour": 20,
    "label": "20:00 - 21:00",
    "avg_online": 2680,
    "top3_hours": [
      { "hour": 20, "label": "20:00 - 21:00", "avg_online": 2680 },
      { "hour": 21, "label": "21:00 - 22:00", "avg_online": 2510 },
      { "hour": 19, "label": "19:00 - 20:00", "avg_online": 2190 }
    ]
  }
}
```
服务端缓存策略：该接口结果在内存缓存 **15~30 秒**，防止频繁刷新页面反复打 Redis/SQLite。

#### ② 日活历史与排行（查「哪一天用户最高」、画日活趋势）
`GET /api/v1/admin/telemetry/daily?from=2026-12-01&to=2026-12-26&sort=-dau&limit=30`
- 参数：`from`/`to`（日期范围，默认近 30 天），`sort`（`-dau` 按日活降序、`-date` 按日期倒序，默认 `-date`），`limit`（默认 100）。
- 返回每日数组：`date, dau, peak_online, peak_online_at, avg_online, top_hour`。
- 当 `sort=-dau&limit=10` 时即返回「历史日活最高 Top 10 日期榜」。

#### ③ 时段分布（查「什么时段人最多」）
`GET /api/v1/admin/telemetry/hourly?days=30`
- 参数：`days`（支持 `7`、`30`、`90`，默认 7），也可指定 `date=2026-12-25` 查某一天的具体 24 小时分布。
- 返回 24 小时完整数组（没数据的补 0）：
  - `hour`（0~23）、`label`（`"20:00-21:00"`）、`avg_online`（平均同时在线）、`avg_uv`（平均小时去重人数）、`max_online`（历史同时段最高在线）。
- 服务端直接排好 `busiest_hour` 字段放在响应头部。

#### ④ 当日/指定日实时在线曲线（画折线图看每分钟涨跌）
`GET /api/v1/admin/telemetry/series?date=2026-12-26`
- 返回当天每分钟的 `{ time: "20:05", online: 3512, foreground: 1300 }` 数组（只返回已过去的分钟，1440 个点约 30KB，前端画图无压力）。

---

## 7. 防刷、防滥用与数据可信度

开源软件的公开上报接口一定会被扫描器、爬虫或好事者刷假数据，方案必须内置兜底：

1. **入参强校验**：
   - `install_id` 必须严格匹配 UUID v4 格式，长度固定 36，非法直接丢弃返回 400（不写任何存储）。
   - `app_ver` 限制字符集 `^[0-9a-zA-Z.\-]{1,24}$`；`channel`、`state`、`platform` 严格白名单枚举，未知值归为 `other` 或拒绝。
   - 请求体大小限制在 Nginx/框架层卡死（如最大 4KB），超过直接断开。
2. **IP 限流（在内存或 Redis 计数器实现）**：
   - 单个 IP 每分钟最多 `20` 次心跳（正常一个客户端 1 分钟只发 1 次，自然/企业出口多用户共享 IP 给到 20 足够宽松）。
   - 超限 IP 返回 `429`，并且**其上报的数据不写入 DAU/在线集合**。
3. **识别批量伪造 `install_id` 刷 DAU**：
   - 攻击者如果每秒换 1 万个随机 UUID 发心跳，DAU 会被刷爆。
   - 兜底规则：同一 IP 在 10 分钟内携带的**不同 `install_id` 数量超过阈值（如 15 个）**，则该 IP 后续请求仅计入限流日志、不计入 `ccu`/`dau`/`mau` 集合（防 NAT 误伤，只封异常高频换 ID 的 IP）。
   - 对 `channel`、`app_ver` 分布突变做观察：如果某天 HLL 暴涨 10 倍但 SQL 抽样发现全是陌生版本号，说明被刷。由于 HLL 支持 `PFMERGE` 不支持删除单个元素，所以**源头按 IP 拦截脏数据**比入库后清洗更重要（方案 B 的 SQLite 明细表则支持直接 `DELETE` 脏 IP 对应行，反而更容易事后清洗）。
4. **带宽与性能压测估算**（假设 1 万台同时在线）：
   - 平均 QPS：`10,000 / 60 ≈ 167 QPS`（加抖动后峰值约 250 QPS）。Node.js 单核处理这种百字节 JSON 写入 Redis 可轻松支撑数千 QPS，完全无压力。
   - 流量消耗：每次请求体约 180 字节 + HTTP/TLS 头部约 400 字节 ≈ 600 字节。167 次/秒 × 600B ≈ **100 KB/s**，一天约 **8.5 GB**（前提是 1 万人 24 小时全天开机；实际按日均在线 4~6 小时折算，一天约 **1.5 ~ 2.5 GB**，一个月约 **45 ~ 75 GB**）。
   - **结论**：如果你买的是限制月流量（如每月 500GB~1TB）的小 VPS，这个消耗完全可以接受；若担心 TLS 握手开销，建议客户端用 `reqwest::Client` 长连接复用（Keep-Alive）+ 服务端开启 HTTP/2 或保持 HTTP/1.1 keep-alive，能省掉 70% 的重复握手流量。

---

## 8. 客户端集成要点（后续开发时对照）

1. **本地存储位置**：
   - 开关：`nexbox_telemetry_enabled`（布尔，默认 `true` 或按最终决策），存入 `tauri-plugin-store` 的 `store.json` 并同步 `localStorage`（与现有 `announcementEnabled` 保持一致模式）。
   - `install_id`：直接持久化在同一个 store 文件里（键名 `nexbox_install_id`），不要放 `localStorage` 单独存（避免清理 WebView 缓存时把 ID 清了导致同一用户变成新设备；以 Rust 侧读取 `store.json` 为准）。
2. **Rust 与前端联动**：
   - 前端开关切换时通过 Tauri Command（如 `set_telemetry_enabled(enabled: boolean)`）通知 Rust 侧立即启停心跳任务；应用启动时 Rust 侧先读 store 决定是否启动任务，不依赖前端页面加载完成（否则用户一直不点开主窗口或秒关窗口就不上报了）。
   - `state`（`fg`/`tray`）的更新来源：监听主窗口 `WindowEvent::Focused(true/false)`、`Resized`（判断最小化）、以及隐藏到托盘的自定义事件；同时在每次心跳触发时主动查询一次主窗口 `is_visible()` 与 `is_minimized()`（以实时查询为准最可靠，事件监听只作辅助，避免漏事件导致状态卡住）。
   - **灵动岛 / 副窗口场景**：NexBox 有灵动岛（`island_window.rs`）等多个窗口，判断 `fg` 时应以**主窗口是否可见且未最小化**为准，不要把灵动岛悬浮窗算作前台活跃。
3. **代理与网络**：
   - 注意 `Cargo.toml` 中 `reqwest` 开了 `__internal_proxy_sys_no_cache` 注释相关处理，心跳模块复用项目现有的 HTTP Client 构建方式（或独立构建带 5s 超时、禁用 cookie、带系统代理感知的 Client），确保开启游戏加速器/代理的用户也能正常连通你的服务器。
4. **服务端域名与可达性**：
   - 必须 **HTTPS**（Nginx/Caddy 配免费 Let's Encrypt 证书），明文 HTTP 容易被运营商劫持插入广告或篡改 `next_interval`。
   - 你的用户主要在国内（Gitee/GitCode 分发的工具），服务器建议选**国内备案机器或香港/CN2 线路**，不要用只有海外晚高峰绕路的廉价线路，否则心跳超时率会很高，导致「当前在线人数」偏低、分时曲线毛刺多。
   - 域名不要和更新下载抢带宽：心跳接口域名与更新包下载静态服务分开部署或限速隔离。

---

## 9. 分期落地计划（后续确认方案后再写代码）

### 第一期：MVP（最小可用，先把 5 个核心指标跑通）
1. 服务端：实现心跳接口 + 在线统计（ZSET 或内存 Map）+ DAU/MAU + 每分钟在线采样 + `overview` / `daily` / `hourly` / `series` 四个查询接口 + `ADMIN_TOKEN` 鉴权 + IP 限流。
2. 客户端：Rust 新增 `telemetry.rs`（UUID 生成与持久化、60s±10s 心跳、Skip 防睡眠连发、退出尽力上报、失败静默退避）+ 设置页新增「匿名使用统计」开关 + 中英文 i18n 文案 + README 隐私说明更新。
3. 验证方式：不急着做花哨看板，先用 curl / 浏览器插件调 `overview` 接口看数字，或用 50 行静态 HTML 简单拉 JSON 画个表格与折线图自用。

### 第二期：可视化看板与维度增强
1. 做一个轻量管理页面（单文件 HTML 挂在服务端 `/admin` 路径下，输入 Token 即可查看）：实时在线大数字卡片、今日/本月卡片、历史最高纪录横幅、24 小时时段柱状图、30 天 DAU 折线图。
2. 增加版本分布（各版本在线/日活占比，方便观察新版本推送后升级渗透率）、渠道分布（微软商店版 vs 官网安装包占比）。

### 第三期（可选扩展）
- Android 端（`NexBox-Android`）复用同一心跳接口，带 `platform: "android"`；查询接口支持 `?platform=windows` 过滤或分开看双端在线。
- 与公告系统联动：根据峰值时段建议公告发布时间。

---

## 10. 待你拍板的决策点

在动手写代码前，请确认以下 5 项：

1. **服务端技术栈与部署环境**：你准备用现有的哪台服务器？上面装了什么环境（Node.js？有没有 Redis？还是只有宝塔/裸 Linux 想全新部署）？域名和 HTTPS 是否已就绪？
2. **存储方案选型**：
   - 选 A（Redis + SQLite/Postgres，性能强、适合长期扩展）
   - 选 B（纯 Node + SQLite 内存 Map，零外部依赖、单进程最省心）
3. **「当前用户」口径**：是否同时展示「总在线（含托盘后台）」和「前台活跃」两个数字？（建议两个都要，默认主看总在线）
4. **隐私默认值**：匿名统计默认开启（可手动关，opt-out，数据更真实，推荐）还是默认关闭（需用户手动开启，opt-in，更保守但数字偏低）？
5. **「那一天用户最高」确认**：文档已同时覆盖「单日最高 DAU 是哪一天」与「历史最高同时在线发生在哪天哪点」，是否还要额外加「单日累计使用时长最长」之类的指标？（当前方案不涉及，避免复杂化）
