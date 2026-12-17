<!--
标题：Scrcpy Desk：基于 CPUI 0.2 的历史设计记录（含 2026-12-15 快照）
来源：独立 subagent 第一性原理方案（未以现有实现为输入）
日期：2026-12-10；实现快照：2026-12-15；现状校准：2026-12-17
说明：原始方案基于 CPUI 0.2；该版本描述仅作历史基线。当前事实以代码、README.md、AGENTS.md 为准。
-->

# Scrcpy Desk：基于 CPUI 0.2 的历史设计记录（含 2026-12-15 快照）

> **历史设计记录（含 2026-12-15 快照）**：本文记录 2026-12-10 基于 CPUI 0.2 的起步方案，并保留实现同步与现状校准。下文中的界面布局、依赖表、配置样例、测试命令、目录骨架和分阶段计划仅作决策背景，不代表当前实现；当前事实以代码、`README.md`、`AGENTS.md` 为准。2026-12-17 已升级至 CPUI 0.3、加入顶栏命令面板入口，并落地启动时相机 torch/zoom 控件。

> **结论先行**：这个产品是把 scrcpy 从“需要背参数的命令行工具”变成“设备会话控制台”。CPUI 只负责控制面——发现、配置、状态、日志、错误恢复；真正的视频、音频、输入数据面继续交给 scrcpy 自己的 SDL 窗口。这个边界决定了整个架构、UX 和测试策略。
>
> **实现同步（2026-12-15 快照，含 2026-12-17 现状补充）**：实现已从原方案的左栏 + 主区 + 底部控制台三区布局收敛为一屏式 Device 主流程（见 §3.1–§3.3 修订版）：无设备时隐藏侧栏、已连接居中单操作、镜像中只留会话控制，启动参数去独立的 Advanced 页，控制台收进 Diagnostics 页，顶栏包含应用标识、命令面板入口（Ctrl+K，2026-12-17 加入）与自绘窗口按钮（系统标题栏可回退，重启生效）。下文 Phase 表格仍是原始计划口径；与当前 UI 冲突处，以本节、§3.1–§3.5、§5.2 与附录条目为准。

---

## 0. 事实校准（2026-12-10 历史基线）

以下内容保留当时（CPUI 0.2、scrcpy 5.0.1）的调研基线；CPUI 版本相关描述均为历史，当前依赖版本以 `Cargo.toml` / `Cargo.lock` 为准：

- **CPUI 0.2.0** 是 2026-12-10 时版本（crates.io 2026-12-09 发布），CPU 渲染、immediate-mode、`App::ui(&mut self, ui: &mut Ui<'_>)`、`&mut` 绑值、40+ 组件、`Theme` 令牌体系；当前已升级至 CPUI 0.3。
- **`App::update` 的生命周期有一处需要澄清**：任务描述说它“只在 `run_in_background` 时运行”；当时 CPUI 0.2 文档写的是它在启动、`Waker` 唤醒、窗口关闭后运行，并且无窗口时也运行。方案不赌这个差异：**统一用 `run_in_background` 启动，第一次 `update` 里显式 `app.open_window(Window::MAIN, …)`**。这样无论文档语义如何，`update` 的生命周期都是确定的；`run` 只作为降级路径。
- **当时 CPUI 0.2 的已知缺口**：托盘、全局快捷键、单实例仍是路线图里的“未来可选 crate”；RTL 文字能正确整形，但布局不镜像；没有 GPU 视频子图层。方案必须正面回答这些，而不是假设它们存在。
- **scrcpy 5.0.1** 当前版本的发布资产包含 Windows（win32/win64/winarm64 zip）、Linux x86_64 tar.gz、macOS x86_64/aarch64 tar.gz；每个包都带 `adb` 与 `scrcpy-server`，另有 `SHA256SUMS.txt`。
- **scrcpy 的稳定接口**（本地实测/源码核对）：
  - 退出码：`0` 正常退出，`1` 启动失败，`2` 运行中设备断开。
  - 日志格式：`INFO: …` / `WARN: …` / `ERROR: …`；INFO/DEBUG 走 stdout，WARN/ERROR/CRITICAL 走 stderr。
  - 环境变量：`ADB` 指定 adb 路径，`SCRCPY_SERVER_PATH` 指定 server 二进制路径。
  - `adb devices -l` 输出包含 `serial state product:… model:… device:… transport_id:…`。
  - `adb mdns services` 输出为 tab 分隔的 `instance  service_type  ip:port`。
  - `adb pair host:port` 在没有第二个参数时会从 stdin 读取配对码——这允许我们**不把配对码放进命令行参数**。
- **托盘/快捷键生态现状**：`tray-icon` 0.28 要求创建时有事件循环（macOS 必须在主线程）；`global-hotkey` 0.11 支持 Windows/macOS/X11，不支持 Wayland；`single-instance` 0.3.3 太旧且只能判断“是否已有实例”，不能转发“请显示窗口”；`interprocess` 2.4 提供跨平台 local socket，适合做带消息的单实例。

---

## 1. 第一性原理定位

### 1.1 用户雇这个 GUI 干什么

一句话：**把“我记得那串 scrcpy 参数”变成“我看到设备、点一下、它就在那里；坏了告诉我哪一层坏了”。**

核心任务闭环：

1. **发现**：插上 USB 或同一 Wi-Fi 下的设备，应用能看见它，并告诉我它处于什么状态（未授权、离线、就绪）。
2. **启动**：选设备、选一个可理解的配置、点“开始镜像”，scrcpy 窗口在 1–2 秒内出现。
3. **观察**：知道会话在运行、跑了多久、用了什么参数、日志里发生了什么。
4. **停止/恢复**：能干净地停止；设备断开、编码器失败、adb 卡死时，给出可执行的下一步，而不是一段原始报错。
5. **重复**：第二次连接不应该重新学习一遍；无线设备应该自动回来；多台设备应该能各自独立管理。

### 1.2 目标用户

**主用户：Android 开发/测试人员。**
他们已经知道 scrcpy 的存在，日常会用，但不想每次查参数；经常同时连 2–4 台设备；需要无线调试、录屏、日志和快速排障。

**次用户：技术型重度用户。**
做演示、远程办公、设备调试、自动化测试，愿意理解“码率/编码器/虚拟显示”，但希望这些选项被组织好，而不是堆在帮助文档里。

**非目标用户：**
- 想要“手机投屏到电脑看视频”的普通消费者（他们需要的是零配置投屏，不是 adb 调试）。
- 需要云端远程控制、账号体系、多人协作的团队。
- 需要文件管理器、应用商店、视频剪辑器的用户。
- 需要 iOS 的用户。

### 1.3 非目标（明确不做）

- **不在 CPUI 窗口里内嵌视频画面。** 当时 CPUI 0.2 没有 GPU 视频子图层；用 CPU 渲染 60fps 视频既慢又贵。scrcpy 的 SDL 窗口已经解决了硬件解码、低延迟、全屏和输入，重复造它是负价值。
- **不重写 scrcpy 协议、不做自己的 H.264 解码器、不做自己的 adb server。** 这个 GUI 的价值是编排和体验，不是替代上游。
- **不做云中继、账号、遥测默认开启。** 本地工具，本地数据。
- **不做完整文件管理器/应用管理器。** 文件推送、APK 安装可以作为会话动作，但不做设备文件浏览。
- **不做插件市场、主题市场。**
- **不在 v1 声称支持 RTL 布局。** 文字可以正确显示，但布局不镜像；不发布半成品 RTL 语言。

### 1.4 成功标准

| 维度 | 目标 |
|---|---|
| 首次镜像 | 干净 Windows 机器 + 一台手机，含 11 MB 下载，≤ 90 秒；工具已装后 ≤ 15 秒 |
| USB 授权后首帧 | 用户点“允许”后 ≤ 10 秒 |
| 启动成功率 | 测试矩阵（Pixel/Samsung/小米，Android 11–16）≥ 98%，失败必须有可执行提示 |
| 停止 | p95 ≤ 2 秒；100 次启停 + 10 次强制杀 GUI 后，0 个 scrcpy/adb 孤儿子进程 |
| 多设备 | 3 台并发 30 分钟，UI 无 >100 ms 卡顿；内存 < 120 MB；空闲 CPU < 1% |
| 无线重连 | Wi-Fi 切换后 ≤ 15 秒自动恢复（开启自动重连时） |
| 可访问性 | 键盘可完成核心闭环；AccessKit 树中所有控件有名称；对比度 AA |
| 视觉回归 | 当前 11 个 golden 场景（见 §5.2）；每通道 Δ≤4，允许 ≤0.5% 像素超容差 |
| 稳定性 | Beta 期 crash-free session ≥ 99.5% |

### 1.5 产品原则

1. **控制面与数据面分离。** CPUI 管状态和决策，scrcpy 管视频和输入。
2. **可靠性优先于功能数量。** 一个不会留孤儿进程、不会让用户猜“为什么没反应”的 5 功能版本，胜过一个 30 功能但经常静默失败的版本。
3. **渐进披露。** 默认只露出“设备、开始、停止、日志”；码率/编码器/虚拟显示放在“高级”里。
4. **不替用户做危险决定。** 不自动杀共享 adb server；不自动覆盖录像；不自动把未知二进制加入 PATH。
5. **本地优先。** 配置、日志、录像都在用户机器上；网络只用于下载 scrcpy 和检查更新。

---

## 2. 功能范围推导

### 2.1 scrcpy/adb 能力面与取舍

| 能力 | 上游支持 | 用户价值 | 决策 | 理由 |
|---|---|---|---|---|
| USB 设备发现 | `adb devices -l` | 核心 | **MVP** | 没有它就没有产品 |
| 无线已配对连接 | `adb connect` / adb mDNS 自动连接 | 高 | **MVP（手动/已保存端点）** | 很多用户已经配过对；先覆盖“已经能用”的场景 |
| 无线配对向导 | `adb pair` + `adb mdns services` | 高 | **Phase 2** | 交互复杂、OEM 差异大；不影响 USB 核心闭环 |
| 镜像投屏 + 键鼠控制 | scrcpy 默认 | 核心 | **MVP** | 核心任务 |
| 多设备并发 | 每设备一个 scrcpy 进程 | 高 | **MVP（软上限 4）** | 架构本来就按设备分会话；UI 成本可控 |
| 分辨率/码率/帧率/编码器 | `--max-size` `--video-bit-rate` `--max-fps` `--video-codec` `--video-encoder` | 高 | **MVP 子集** | 默认 + 低延迟/高质量预设；编码器枚举后置 |
| 音频开关/编码 | `--no-audio` `--audio-codec` | 中 | **MVP 开关** | 默认开；编码器选择后置 |
| 只读模式 | `--no-control` | 中 | **MVP** | 演示/排障常用，成本低 |
| 保持唤醒/关屏 | `--stay-awake` `--turn-screen-off` | 中 | **MVP** | 常用行为开关 |
| 始终置顶/全屏/无边框 | `--always-on-top` `--fullscreen` `--window-borderless` | 中 | **MVP** | 启动参数，成本低 |
| 录制 | `--record` | 中 | **MVP 基础版** | 文件选择 + 红点 + 停止后校验；默认 MKV |
| 截图 | `adb exec-out screencap -p` | 中 | **Phase 2** | 不是核心闭环；二进制捕获要小心 |
| 摄像头模式 | `--video-source=camera` 等 | 中 | **Phase 3** | Android 12+、参数组合多、验证成本高 |
| 虚拟显示 | `--new-display` `--flex-display` `--start-app` | 中 | **Phase 3** | 强需求但小众；需要应用列表/显示列表解析 |
| OTG | `--otg` | 低/中 | **Phase 3** | USB only、无视频；作为“高级模式” |
| 显示/编码器/摄像头枚举 | `--list-displays` `--list-encoders` `--list-cameras` | 中 | **Phase 3** | 解析输出格式随版本变化；先用默认值 |
| 文件推送/APK 安装 | scrcpy 窗口拖放 / `adb push` / `adb install` | 中 | **Phase 3** | 上游镜像窗口已支持拖放；GUI 侧做进度和确认是增强 |
| 窗口位置记忆 | `--window-x/y/width/height` + OS 查询 | 中 | **Phase 3** | 跨平台窗口查询差异大；MVP 只保存“启动时的初始几何” |
| 托盘 | 无官方 CPUI 支持 | 中 | **Phase 2 可选** | 不是核心闭环；但“关窗继续镜像”很实用 |
| 全局快捷键 | 无官方 CPUI 支持 | 低 | **Phase 3 可选** | 默认关闭；X11 限定 |
| 单实例 | 无官方 CPUI 支持 | 中 | **Phase 2（有托盘/后台时必需）** | 防止重复托盘、重复会话 |
| 自动更新 | cargo-packager-updater | 中 | **Phase 3** | 需要签名/公证；先做手动检查 |
| V4L2/webcam | Linux only | 低 | **不做** | 偏离桌面 GUI 核心 |
| 游戏手柄 | `--gamepad` | 低 | **不做/Phase 4** | 极客功能，UI 成本高 |
| 纯音频/无窗口 | `--no-video` `--no-window` | 低 | **Phase 3** | 录制/音频场景；停止语义复杂 |
| 云/账号/远程 | 无 | 无 | **不做** | 非目标 |

### 2.2 MVP 的确切边界

MVP 是“Windows 上可日常使用的 USB 会话控制台”，包含：

1. 首次启动工具检测、下载、校验、解压、路径管理。
2. USB 设备发现、状态展示、未授权/离线引导。
3. 多设备列表 + 每设备独立会话（软上限 4）。
4. 一键启动/停止；默认配置 + 低延迟/高质量预设；只读、保持唤醒、关屏、置顶、全屏。
5. 录制基础版（选择路径、红点、停止后校验）。
6. 日志控制台、错误横幅、诊断页、复制诊断报告。
7. 已配对无线的 `adb connect` 手动连接与保存端点；mDNS 自动出现的设备直接可用。
8. en-US / zh-CN；浅色/深色/跟随系统；紧凑密度。
9. 配置持久化、窗口几何、崩溃后残留会话清理。

MVP **不包含**：配对向导、自动重连、摄像头、虚拟显示、OTG、文件推送、截图、托盘、全局快捷键、应用更新。

### 2.3 首次启动环境（未装 scrcpy/adb）

**决策：不把 scrcpy 二进制塞进安装包；首次启动时从官方 GitHub Release 下载“钉住的测试版本”，校验 SHA256 后解压到应用数据目录。**

理由：
- 安装包保持小（约 3–5 MB），下载 11 MB 可控。
- 避免在仓库/安装包里分发 adb 和 scrcpy 的二进制，减少许可与更新负担。
- 可以固定一个“本版本测试过”的 scrcpy，避免用户装了最新版后 UI 参数不兼容。
- 仍提供“我已经有 scrcpy，选择文件夹”的离线路径。

具体策略：

| 场景 | 行为 |
|---|---|
| 系统 PATH 有 scrcpy/adb | 优先使用，但校验版本；记录路径 |
| 应用数据目录有已下载版本 | 直接使用 |
| 都没有 | 显示首次启动向导，推荐下载；显示版本、大小、来源、SHA256 校验状态 |
| 下载失败 | 显示错误 + “重试” + “选择本地文件夹” + “打开发布页” |
| 自定义路径 | 校验 `scrcpy`/`scrcpy.exe`、`scrcpy-server`、`adb`/`adb.exe`；缺文件给明确提示 |
| 系统 adb 与 scrcpy 自带 adb 版本不一致 | 优先系统 adb（避免重启共享 adb server）；系统 adb 太旧时提示是否改用自带 adb |
| 用户点“重启 ADB” | 显式确认后执行 `adb kill-server` + `adb start-server`；绝不自动做 |

**平台资产矩阵**（以 5.0.1 为例）：

- Windows：`scrcpy-win64-v5.0.1.zip`、`scrcpy-winarm64-v5.0.1.zip`、`scrcpy-win32-v5.0.1.zip`
- macOS：`scrcpy-macos-aarch64-v5.0.1.tar.gz`、`scrcpy-macos-x86_64-v5.0.1.tar.gz`
- Linux：`scrcpy-linux-x86_64-v5.0.1.tar.gz`（Linux arm64 暂无官方资产，MVP 标记“使用系统包/自行构建”）

下载实现细节：
- 用 GitHub `releases/latest` 重定向解析 tag，避免 API 限流；或使用钉住版本直接拼 URL。
- 流式下载到临时文件，边下边算 SHA256，校验 `SHA256SUMS.txt` 对应行。
- 解压**只允许白名单文件**（scrcpy、scrcpy-server、adb、Windows DLL、LICENSE），拒绝绝对路径、`..`、符号链接和未知条目，防止 zip slip。
- 解压到 `data/tools/scrcpy/<version>/<platform>-<arch>/`，完成后原子 rename；保留上一个版本以便回滚。

### 2.4 几个关键取舍

**决策 1：镜像窗口留在 scrcpy，不做内嵌。**
这是产品架构的分水岭。内嵌需要处理视频解码、帧同步、输入注入、全屏、DPI、GPU/CPU 合成，等于重写 scrcpy 的 renderer。CPUI 的 CPU 渲染适合文本/列表，不适合 60fps 视频。把镜像窗口当成“scrcpy 的窗口”，GUI 负责启动、定位、停止和解释日志，风险最低、体验最稳。

**决策 2：不重写协议，只编排上游二进制。**
所有 adb/scrcpy 调用都是显式参数、无 shell。这样 scrcpy 升级时，大部分能力自动继承；我们只维护参数构建和输出解析。

**决策 3：录制默认 MKV，MP4 可选。**
MKV 对“进程被强制终止”更宽容；MP4 更通用但更容易因未写 moov atom 而损坏。目标用户是开发/测试，MKV 可接受。UI 明确显示容器格式。

**决策 4：多会话软上限 4。**
每个会话是一个独立视频解码进程；4 个以上对 CPU/USB 带宽/窗口管理都不友好。第 5 个启动时弹出确认，而不是硬拒绝。

**决策 5：系统 adb 优先，自带 adb 兜底。**
adb server 是共享资源。用自带 adb 可能因版本不一致重启 Android Studio 正在用的 server。优先系统 adb；只有系统 adb 缺失或过旧（无线配对需要 ≥ 31）时才用自带，并提示可能影响其他工具。

---

## 3. UX 概念

### 3.1 信息架构（2026-12-15 快照，含 2026-12-17 补充）

不做“设置弹窗套设置弹窗”。主窗口用 `Route` 切换内容（`state.rs::Route`），只有破坏性操作和 Wi-Fi 配对使用模态对话框：

- `Device`（默认）：一屏主流程，随选中设备的状态变化——空状态、待启动、镜像中三态（见 §3.2）。不内嵌启动表单、不设“更多”菜单、没有底部控制台。
- `Advanced`：独立的高级设置页，只影响**下一次**启动——模式 / 画面（相机含启动时 torch/zoom）/ 音频 / 行为说明 / 录制 / 恢复默认 / 复制命令。
- `Settings`：系统集成（关闭行为、全局快捷键、系统标题栏回退）、工具状态与折叠的手动路径、外观与语言、当前浅/深主题摘要 + `更换主题…`，底部有诊断与控制台入口。
- `Themes`：16 套内置主题的缩略图网格独立成页（浅色 8 + 深色 8），点击即写回并立即应用。
- `Diagnostics`：版本、adb 状态、设备表、复制报告、重启 ADB、打开日志目录、检查更新，页内嵌控制台卡片（级别过滤 / 搜索 / 跟随 / 复制 / 清空）。

顶栏（`view/chrome.rs::top_bar`）包含应用标识、命令面板入口（Ctrl+K，2026-12-17 加入）+ 窗口按钮：自绘标题栏时是最小化 / 最大化还原 / 关闭，拖动区即顶栏本身；外观与语言移到 Settings。`native_title_bar` 配置（Settings 的“使用系统标题栏”，`persist.rs` 持久化）开启后改用系统标题栏、自绘按钮不绘制，重启 Scrcpy Desk 后生效。

侧栏只在“已有设备且窗口宽度 ≥ 720”时出现；无设备时整屏是空状态。已保存无线端点仅在非空时渲染在侧栏无线区（状态点、连接/断开、自动重连开关、两步忘记）。配对仍是由空状态、侧栏“+”或命令面板打开的模态对话框（`view/pairing.rs`），不是整页向导。

### 3.2 主界面文字线框（2026-12-15 快照：一屏三态）

**空状态**（无设备：侧栏隐藏，整屏一个主操作）。工具缺失时多一张卡片，可直接去设置看路径/下载状态；工具就绪时只显示一行版本摘要：

```text
┌──────────────────────────────────────────────────────────────────┐
│ ◉ Scrcpy Desk                                    [－] [□] [×]  │
│                                                                  │
│                        ┌───┐                                     │
│                        │ ▦ │      连接你的手机                    │
│                        └───┘      用 USB 连上，或通过 Wi-Fi 配对。│
│                   [Wi-Fi 配对设备（主）] [刷新设备]                │
│              ┌──────────────────────────────────────┐            │
│              │ 工具未就绪：去设置里查看路径与下载。  │            │
│              │ [打开设置] [重启 ADB]                 │            │
│              └──────────────────────────────────────┘            │
└──────────────────────────────────────────────────────────────────┘
```

**已连接待启动**（居中设备信息 + 分模式启动按钮 + 高级设置入口；不可启动的设备按原因给重试/重启 ADB）：

```text
┌──────────────────────────────────────────────────────────────────┐
│ ◉ Scrcpy Desk                                    [－] [□] [×]  │
├──────────────┬───────────────────────────────────────────────────┤
│ 设备      ＋⟳ │          ● 就绪 · USB                              │
│ ● Pixel 8 Pro │          ┌───┐                                     │
│   运行中 14:32│          │ ▦ │  Pixel 8 Pro                         │
│ ○ Pixel 7    │          Google · Android 15                       │
│   就绪       │          706fc5a1                                    │
│              │        [▶ 开始镜像]（按模式变名）                   │
│ 无线（非空才）│  预设：默认 · 原生 · 60fps · 8Mbps    [高级设置]    │
│ 设置（底部）  │                                                   │
└──────────────┴───────────────────────────────────────────────────┘
```

**镜像中**（Starting/Running/Stopping：状态 + 计时、停止、截图、录制、「手机画面在独立窗口显示」说明卡、工具状态 footer；没有内嵌启动表单、没有“更多”菜单、没有底部控制台。录制开关先弹确认框——开始/停止录制都会重启会话）：

```text
┌──────────────────────────────────────────────────────────────────┐
│ ◉ Scrcpy Desk                                    [－] [□] [×]  │
├──────────────┬───────────────────────────────────────────────────┤
│ 设备      ＋⟳ │ ● 运行中 00:14:32                      [■ 停止]   │
│ ● Pixel 8 Pro │ Pixel 8 Pro                                         │
│   运行中 14:32│ Google · Android 15 · USB                           │
│ ○ Pixel 7    │ [截图] [录制] 开始/停止录制会重启当前会话。          │
│   就绪       │ ┌──────────────────────────────────────────────┐  │
│              │ │ 手机画面在独立窗口显示                          │  │
│ 无线（非空才）│ │ scrcpy 负责画面与操控；本窗口只做控制。         │  │
│ 设置（底部）  │ │ [把镜像窗口调到眼前]  快捷键 Ctrl+Alt+Shift+C。 │  │
│              │ └──────────────────────────────────────────────┘  │
│              │ ● 工具就绪 · scrcpy 5.0.1 · adb 37.0.1   镜像·默认 │
└──────────────┴───────────────────────────────────────────────────┘
```

要点：开始按钮按草稿模式命名（开始镜像 / 开始摄像头 / 开始虚拟显示 / 开始 OTG）；镜像中提供「把镜像窗口调到眼前」按钮（`Command::Recenter`，与 Ctrl+Alt+Shift+C 共用 supervisor pid 表 recenter 逻辑）。控制台只在 Diagnostics 页内嵌。应用内快捷键：Ctrl+K 命令面板（导航、添加/刷新设备、recenter、复制报告），Ctrl+, 设置，Ctrl+Shift+D 诊断，F5 刷新设备。

### 3.3 首次启动与空状态（2026-12-15 快照）

没有独立的四步向导页：首次启动没有设备时直接落到 §3.2 的空状态——一个标题、一句 USB/Wi-Fi 说明、Wi-Fi 配对主操作、刷新按钮；工具缺失时附卡片并给出“打开设置”（看工具状态、折叠的手动路径与版本摘要）和“重启 ADB”。有设备后自动选中第一台，不自动启动，用户停在待启动态点分模式按钮开始。页面切换一律走按钮/返回，不阻塞（除非用户主动打开暂停在对话框里的配对或录制确认）。

### 3.4 关键流程

#### 首次连接（USB）

1. 启动：检测工具；缺失则显示下载卡片（版本、大小、来源、校验状态）。
2. 下载完成：校验 SHA256，解压白名单文件，显示“工具就绪”。
3. 用户插线：`adb devices -l` 轮询到设备，行状态为“待授权”。
4. 行内提示：“解锁手机，点‘允许 USB 调试’。”提供“重试”和“重启 ADB”。
5. 状态变为“就绪”：如果只有一台设备，自动选中；**不自动启动**。
6. 用户点开始按钮（按草稿模式命名，如“开始镜像”）：页面进入 Starting 态，阶段细节写进日志（Diagnostics 页内嵌控制台可查）。
7. 约 1 秒后（1.2s 观察窗通过）：scrcpy 窗口出现；主界面进入镜像中态——状态、计时、停止/截图/录制、「手机画面在独立窗口显示」卡与工具 footer。

#### 启动投屏

- 启动前做校验：设备状态、工具路径、server 文件、参数组合、录像路径。
- 启动中显示阶段，而不是一个转圈：
  - `检查设备…`
  - `准备 scrcpy…`
  - `等待窗口…`
- 进程存活但 1.2 秒内退出 → 判定启动失败，读取最后 200 行日志分类，显示可执行错误。
- 启动成功 → `Running`；如果用户切到别的设备，会话继续运行。

#### 异常排查

错误按“层”分类，而不是丢一段原始日志：

| 层 | 例子 | UI 动作 |
|---|---|---|
| 工具层 | 找不到 scrcpy、server 缺失、adb 不可执行 | “重新选择文件夹”/“重新下载” |
| 连接层 | 未授权、离线、no permissions、多设备 | “解锁手机”/“重连”/“重启 ADB”/udev 说明 |
| 启动层 | server push 失败、端口占用、编码器初始化失败 | “换编码器”/“换端口”/“查看详情” |
| 运行层 | 设备断开、窗口关闭、录制失败 | “重新连接”/“打开录像目录”/“复制报告” |

错误横幅包含：一句人话、一个主操作、一个“详情”对话框（原始日志尾部、完整命令、环境信息、复制按钮）。错误不会只存在于日志里。

#### 停止会话

1. 点“停止” → 状态“停止中…”。
2. 优先优雅停止：
   - Windows：按窗口标题 + PID 找到 scrcpy 窗口，`PostMessageW(WM_CLOSE)`。
   - macOS/Linux：向进程组发 `SIGINT`。
3. 3 秒未退出 → 强制杀进程树（Windows Job Object / Unix `killpg(SIGKILL)`）。
4. 录像中强制停止 → 先弹出警告：“强制停止可能导致录像不完整”；用户确认后才强杀。
5. 停止完成 → “已停止”，保留最后 200 行日志；录像文件若存在，toast 提供“打开/在文件夹中显示”。

#### 多设备

- 侧栏（有设备且宽度 ≥ 720 时）按轮询顺序列出设备行：状态点、名称、运行计时 mm:ss、REC 标记；点击行只做选中切换，页面随选中设备在待启动/镜像中之间切换，不在行内嵌开始/停止/更多菜单。
- 无选中设备时 Device 页只显示“选择设备”提示（窄窗或侧栏隐藏时同样如此）。
- 每个窗口内只有一个停止入口（镜像中页的停止按钮）；“全部停止”只存在于托盘菜单（`TrayStopAll`），窗口里没有。
- 镜像窗口默认由 scrcpy 放置；Phase 2 可级联偏移，避免完全重叠。

#### 无线重连

- 已保存端点仅在非空时显示在侧栏“无线”区；每行有连接/断开按钮（按连接状态二选一）、自动重连开关与两步确认的忘记。
- 连接成功 → 设备行出现，类型标记“Wi-Fi”。
- 断线：若开启自动重连，按 1s、2s、5s、10s 退避，最多 5 次（`RECONNECT_MAX_ATTEMPTS`）；期间显示“正在重连（3/5）”。
- 重连成功 → toast；失败 → 行内错误 + “手动连接”/“忘记此设备”。
- 配对对话框（模态，非整页向导；由空状态主按钮、侧栏“+”或命令面板打开）：
  1. 手机打开“无线调试 → 使用配对码配对设备”，显示 IP:port 和 6 位码。
  2. 应用扫描 mDNS，列出 `_adb-tls-pairing._tcp` 服务；也允许手动输入 IP:port。
  3. 用户输入 6 位码；应用通过 stdin 传给 `adb pair`，不把码放进命令行。
  4. 配对成功后，从 mDNS 的 `_adb-tls-connect._tcp` 取调试端口并 `adb connect`；如果 mDNS 没有，轮询 `adb devices` 最多 15 秒。
  5. 保存端点（标签、IP:port、自动重连开关）；不保存配对码。对话框下半部还有“手动连接”区：已配对手机直接填调试地址 `adb connect`，不需要配对码。

### 3.5 视觉与交互语言（2026-12-10 初始草案）

**方向：信号台 / 仪器面板，不是营销页。**

> 2026-12-15 起实现采用 16 套内置主题（8 浅 + 8 深）；以下 Slate/烧橙配色保留为初始方向，当前主题以 `theme.rs` 和 Themes 页为准。

- **底色**：Slate 灰阶；浅色接近纸白，深色是近黑蓝灰，不用纯黑。
- **强调色**：烧橙（浅色 `#C2410C`，深色 `#FF922B`）。用于主操作、焦点、当前会话；状态色另用主题的 success/warning/danger。
- **信息密度**：紧凑。正文 14 px，说明 12 px，行高 28 px（`Theme::compact()` 后再按需微调），8 px 网格；不做大卡片套小卡片。
- **形状**：1 px 边框 + 小圆角（6 px）；阴影只用于弹层/对话框，列表和面板不用阴影，减少 CPU 重绘。
- **字体**：系统 UI 字体；串号、版本、日志、命令用等宽。中文走系统 CJK 回退；Linux 文档建议安装 Noto CJK。
- **图标**：CPUI 内置图标，16 px；图标按钮必须有 tooltip + `aria_label`。
- **动效**：只用于 hover、弹层、状态点呼吸；默认 `motion=0.12`；设置里提供“减少动效”把 `motion` 设为 0。不做页面转场。
- **文案**：诊断式、直接、不卖萌。错误说“发生了什么 + 下一步”，例如“手机未授权。解锁手机，点‘允许 USB 调试’，然后重试。”
- **状态表达**：颜色 + 文字 + 形状，不只靠颜色。运行中 = 绿点 + “运行中”；待授权 = 琥珀点 + “待授权”；错误 = 红点 + “错误”。
- **空状态**：无设备时隐藏侧栏，给出一个主操作（Wi-Fi 配对）+ 刷新，不写“暂无数据”；工具缺失时附卡片并给出去设置的人口。
- **可访问性**：所有控件键盘可达；焦点环 3 px；错误用 `Alert`；日志可复制；支持系统文字缩放 150%；图标按钮有名称。

---

## 4. 架构设计

### 4.1 CPUI 状态模型：App 持有什么，ui 派生什么

**边界原则：**

- CPUI 拥有**框架状态**：焦点、滚动位置、文本光标、弹层开关、hover、动画、列表虚拟化、拖拽状态。
- App 拥有**领域状态**：设备、会话、草稿、配置、日志、路由、搜索词、待确认动作。
- `ui()` 只做**渲染 + 交互结果处理 + 非阻塞命令入队**；不做 I/O、不 spawn 进程、不写文件。
- `update()` 只做**事件归约 + 生命周期决策 + 持久化调度 + 托盘/快捷键/单实例消息**；不渲染。
- `paint()` 尽量不用；如果做 sparkline，只能纯绘制。

示意结构：

```rust
struct DeskApp {
    // 领域状态（可测试的纯数据）
    state: DeskState,          // devices, sessions, drafts, profiles, wireless, env, logs
    settings: Settings,        // appearance, language, close_behavior, paths
    route: Route,              // Device | Advanced | Settings | Themes | Diagnostics（选中设备在 DeskState 里）
    console: ConsoleState,     // Diagnostics 页内嵌控制台的 filter/query/follow（LogFilter::Debug 等）
    pending_toasts: Vec<ToastSpec>,
    window_geom: WindowGeom,

    // 运行时
    backend: Arc<dyn Backend>, // 真实 SupervisorHandle 或 FakeBackend
    events: EventBus,          // crossbeam receiver + waker slot
    tray: Option<TrayHandle>,
    hotkeys: Option<HotKeyHandle>,
    notifications: Option<Notifications>,
    opened_once: bool,
    quitting: bool,
    confirm_quit: bool,
}

impl App for DeskApp {
    fn ui(&mut self, ui: &mut Ui<'_>) { /* 渲染 + 点击处理 */ }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.ensure_waker(app);
        self.drain_events();          // 调 state.apply(event)
        self.sync_tray(app);
        self.persist_if_due();
        if !self.settings.tray_enabled && self.opened_once && app.windows().is_empty() {
            app.quit();
        }
    }

    fn close_requested(&mut self, _window: Window) -> bool {
        if self.state.has_active_sessions() && !self.settings.tray_enabled {
            self.confirm_quit = true; // 下一帧 ui 里打开确认对话框
            false
        } else {
            true // 托盘模式：关窗即收进托盘；普通模式：关窗即退出
        }
    }
}
```

**为什么用纯 `DeskState` + `apply_event`？**
CPUI 的 `Context`/`Offscreen` 测试只调用 `ui`，不会调用 `update`（`AppControl` 无法在测试里构造）。所以事件归约必须是独立纯函数，测试直接调用：

```rust
impl DeskState {
    fn apply(&mut self, event: AppEvent) { /* 纯状态迁移 */ }
}
```

`DeskApp::update` 只是“从 channel 取事件 → `state.apply` → 设置待发 toast/通知”。这样 UI 测试不依赖后台运行时。

**UI 里允许做什么：**

- 读写 `&mut` 绑定的表单字段。
- 点击后修改 `route`/`selected`/`search`。
- 点击后调用 `backend.execute(Command::Start { … })`（非阻塞、`try_send`）。
- 调用 `ui.open_dialog("confirm-stop-all")`、`ui.set_appearance`、`ui.set_language`。
- 每帧只读 `state` 派生行、标签、按钮可用性。

**UI 里不允许做什么：**

- `std::process::Command::output()`、文件读写、`reqwest`/`ureq` 请求。
- 在 `ui` 里累加计数器、写日志、发多个非幂等命令（`ui` 可能一帧跑两次；交互结果只在第一次返回，但仍应保持命令幂等）。
- 缓存大字符串后每帧 clone；日志用 `Arc<str>`，设备行用引用。

**框架状态的边界例子：**

- 设置页是 `Route::Settings`，不是 `settings_open: bool`；避免和框架的弹层状态打架。
- 确认对话框用 key：`ui.alert_dialog("confirm-quit", …)`；App 只存 `confirm_quit` 触发标志和待执行动作。
- 下拉框、弹出框、tooltip、滚动位置全部交给 CPUI；App 只存选中的值。
- 日志列表用 `ui.list` + `stick_to_end`；不要自己存滚动偏移。
- 设备列表项用 `ui.key(serial, …)`；日志行用递增 `seq` 作为 key。

### 4.2 异步桥：channel + Waker + 进程监管

```text
┌────────────────────┐   Command (tokio mpsc)   ┌─────────────────────┐
│ CPUI UI thread      │ ───────────────────────> │ Supervisor          │
│ ui() / update()     │                          │  coordinator/actors │
│                    │ <─────────────────────── │                     │
└────────────────────┘   AppEvent (crossbeam)    └──────────┬──────────┘
          ▲                                                  │
          │ Waker.wake()                                     │ spawn
          └──────────────────────────────────────────────────┘
                                                     scrcpy / adb 子进程
```

**通道设计：**

- `Command`：UI → Supervisor，`tokio::sync::mpsc::Sender<Command>`，UI 用 `try_send`；队列满时 toast “后台忙，请稍后”。
- `AppEvent`：Supervisor → UI，分两条：
  - **critical**：设备列表、会话状态、下载进度、环境探测、配对结果。必须送达，用无界通道（低 volume）。
  - **logs**：控制台行，用有界通道（如 4096）；满了用 `try_send`，丢弃最旧或计数，UI 显示“已丢弃 N 行”。日志永远不能把内存打爆。
- `WakerSlot`：`Arc<Mutex<Option<Waker>>>` 或 `OnceLock`；后台发送事件后调用 `wake()`。日志唤醒做 33 ms 节流，避免每行日志都触发一帧；状态事件立即唤醒。
- `update` 每次最多处理 N 条事件（如 4096），剩余的下次唤醒继续，避免一帧卡死。

**线程模型：**

- 主线程：CPUI 事件循环、`ui`、`update`、托盘/快捷键创建（必须在主线程）。
- Tokio runtime：2 个 worker；进程 spawn/读 stdout/stderr/等待退出、adb 轮询、下载、mDNS。
- 阻塞池：下载/解压、OS 窗口查询（`EnumWindows` 等）。
- 单实例监听：Tokio task，收到 “show” 后发事件 + wake。

**为什么用 tokio：**
需要同时管理多个子进程、超时、取消、流式读取 stdout/stderr、并发 adb 查询。标准线程 + `mpsc` 也能做，但超时/取消/进程树管理会重复造轮子。

**事件示例：**

```rust
enum AppEvent {
    Devices { epoch: u64, items: Vec<Device> },
    DeviceDetails { key: DeviceKey, epoch: u64, info: DeviceInfo },
    Session { key: DeviceKey, generation: u64, event: SessionEvent },
    Log { key: DeviceKey, generation: u64, line: LogLine },
    Mdns { services: Vec<MdnsService> },
    PairResult { endpoint: Endpoint, result: Result<(), PairError> },
    Download { id: DownloadId, progress: f32, state: DownloadState },
    Env { status: EnvStatus },
    Tray(TrayAction),
    Hotkey(HotkeyAction),
    SecondInstance,
}
```

### 4.3 进程生命周期与竞态

这是整个产品最容易“看起来能用、实际留坑”的部分。从问题本身推导：

**问题 1：用户连点两次“开始”。**
解决：每设备一个 `SessionActor`，串行处理 `Start/Stop/Shutdown`；状态不是 `Ready` 时拒绝 Start。UI 按钮在 `Starting/Running/Stopping` 时禁用。

**问题 2：上一次启动的退出事件晚到，把新会话标记成“已停止”。**
解决：每设备 `generation: u64`；每次 Start/Stop 递增；所有事件携带 generation；UI 丢弃旧 generation 的事件。

**问题 3：停止过程中进程自然退出，两个路径都发事件。**
解决：Actor 是唯一状态源；`Stop` 和 `Exited` 都收敛到同一个 `finish_stop(reason)`，幂等；UI 只接受第一次状态迁移。

**问题 4：GUI 被强杀，scrcpy/adb 变成孤儿。**
解决：OS 级兜底，而不是只靠 `Drop`：

| 场景 | Windows | Linux | macOS |
|---|---|---|---|
| 正常退出 | `run_in_background` 返回后 `supervisor.shutdown(5s)`；`Drop` 兜底 | 同左 | 同左 |
| GUI 崩溃/强杀 | 每会话一个 Job Object，`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`；进程句柄关闭即杀树 | 子进程组 + `PR_SET_PDEATHSIG(SIGTERM)`；组内 adb 一起收到 | 进程组 + `SIGINT`；无 PDEATHSIG，靠下次启动的残留清理 |
| 强制停止 | `TerminateJobObject` | `killpg(SIGKILL)` | `killpg(SIGKILL)` |
| 残留恢复 | `sessions.json` 记录 PID + 进程启动时间 + token；启动时校验后清理 | 同左 | 同左 |

**Windows Job Object 细节：**
- 每个会话一个 Job，而不是全局一个；这样停止一个不会误杀其他会话。
- spawn 后立即 `AssignProcessToJobObject`；存在极小的“子进程已启动但尚未加入 Job”的窗口。若实测有残留，Phase 2  hardening 用 `CreateProcessW` + `PROC_THREAD_ATTRIBUTE_JOB_LIST` 原子加入（Windows 10+）。
- 句柄由 Actor 持有；Drop 时关闭，OS 杀树。不要用 `taskkill` 作为主路径；`TerminateJobObject` 更可靠。

**优雅停止细节：**
- Windows：按唯一 `--window-title` token + 子进程 PID 找窗口，`PostMessageW(WM_CLOSE)`；scrcpy 走 SDL_QUIT，能正常 finalize 录像。找不到窗口时 `taskkill /PID <pid>`（不带 `/F`）作为次选；再不行才 Job terminate。
- macOS/Linux：`killpg(SIGINT)`；scrcpy 处理 SIGINT 并清理 server/录像。
- **无窗口录制**（`--no-window`）没有窗口可关：Windows 需要 `AttachConsole` + `GenerateConsoleCtrlEvent`，复杂且易错；MVP 不提供无窗口录制，Phase 3 再处理，并明确告知强制停止可能导致录像损坏。

**退出码映射：**

| 退出码 | 含义 | UI |
|---|---|---|
| 0 | 正常 | 如果用户点了停止 → Ready；否则“会话已结束” |
| 1 | 启动失败 | 读日志分类，显示错误 |
| 2 | 设备断开 | “设备已断开”，提供重连 |
| 其他 | 未知 | 显示退出码 + 日志尾部 + 复制报告 |

**启动“成功”的判定：**
进程存活不等于启动成功。用 **1.2 秒观察窗**：
- 期间退出 → `StartFailed`，分类错误。
- 期间出现已知致命日志 → 立即失败。
- 存活超过观察窗 → `Running`。
这样避免 UI 闪一下“运行中”又变成错误。

**停止的时序：**
1. 标记 `Stopping`，禁用重复停止。
2. 发优雅停止信号。
3. 等待 3 秒；期间进程退出 → `Stopped`。
4. 超时 → 强杀进程树；再等 2 秒；仍不退 → 标记 `Error`（极少见）。
5. 清理 Job/进程组句柄；写日志；更新 UI。

**共享 adb server 政策：**
- 应用退出不杀 adb server。
- 只有用户点“重启 ADB”并确认后才 `adb kill-server`。
- 明确提示：可能影响 Android Studio 或其他正在使用 adb 的工具。

**应用退出路径：**

```rust
fn main() -> Result<(), cpui::Error> {
    let supervisor = Supervisor::start()?;
    let backend: Arc<dyn Backend> = Arc::new(supervisor.handle());
    let app = DeskApp::new(backend, Config::load()?);
    let _guard = ShutdownGuard::new(supervisor.clone());

    let result = cpui::run_in_background(app.shared_options(), app);
    supervisor.shutdown(Duration::from_secs(5));
    result
}
```

`ShutdownGuard` 在 `run_in_background` 返回（包括错误/panic unwind）后执行；`Supervisor::Drop` 再做一次非阻塞兜底。发布构建不要用 `panic = "abort"`，否则 Drop 不跑，只剩 Job Object/PDEATHSIG 兜底。

### 4.4 系统集成缺口：托盘、全局快捷键、单实例

| 能力 | 是否必需 | 推荐实现 | 与 `run_in_background` + `update` 的结合 |
|---|---|---|---|
| 托盘图标 | **非 MVP 必需**；Phase 2 可选 | `tray-icon` 0.28；Linux 用 `ksni` 后端，避免 GTK 事件循环冲突 | 统一 `run_in_background` 启动；第一次 `update` 在主线程创建 `TrayIcon`；`TrayIconEvent::set_event_handler`/`MenuEvent::set_event_handler` 把事件发到 `AppEvent` 并 `Waker.wake()`；菜单“显示/停止全部/退出”由 `update` 处理 |
| 全局快捷键 | **非必需**；Phase 3 可选，默认关闭 | `global-hotkey` 0.11 | 第一次 `update` 在主线程创建 manager；`GlobalHotKeyEvent::set_event_handler` 发事件 + wake；Windows/macOS/X11 可用，Wayland 禁用并说明 |
| 单实例 | **有托盘/后台时必需**；Phase 2 | `interprocess` 2.4 local socket（Windows named pipe / Unix socket） | 启动时 bind；失败则 connect 已有实例，发送 `show` 后退出；监听 task 收到消息发 `AppEvent::SecondInstance` + wake；`update` 里 `app.open_window(Window::MAIN, …)` 或 `app.focus_window` |

**托盘生命周期的关键点：**
- `TrayIcon` 必须在主线程创建/销毁；`App::update` 是主线程，适合创建；App 持有 `Option<TrayIcon>`，Drop 时移除。
- 关闭窗口时，托盘模式直接关闭窗口（不 `hide`），`update` 看到无窗口但 `tray_enabled` 为 true，不退出；托盘“显示”再 `open_window`。这样避免 Wayland 隐藏窗口的限制，也避免保留渲染缓冲区。
- 托盘不可用（Linux 无 StatusNotifier host）时，设置里的“关闭到托盘”禁用并解释；绝不崩溃。
- 托盘菜单动态更新：`MenuItem::set_enabled`/`set_text` 在 `update` 里根据会话数更新；不要在 `ui` 里做。

**单实例消息协议：**
只接受固定消息 `show`（未来可加 `start:<serial>`），不接受任意命令；Unix 校验 peer credentials，Windows 命名管道使用当前用户 ACL；socket 名包含用户标识，避免多用户冲突。

**官方 crate 路线图适配：**
所有平台集成放在 `platform/` 适配层，接口是 `TrayPort`/`HotkeyPort`/`InstancePort`。CPUI 未来提供官方 crate 时，只替换适配层，不动 App/状态机。

### 4.5 持久化

**路径（`directories::ProjectDirs`）：**

| 类型 | Windows | macOS | Linux |
|---|---|---|---|
| 配置 | `%APPDATA%\ScrcpyDesk\` | `~/Library/Application Support/ScrcpyDesk/` | `$XDG_CONFIG_HOME/ScrcpyDesk/` |
| 数据 | 同配置目录或 `%LOCALAPPDATA%` | 同配置目录 | `$XDG_DATA_HOME/ScrcpyDesk/` |
| 缓存 | `%LOCALAPPDATA%\ScrcpyDesk\cache` | `~/Library/Caches/ScrcpyDesk` | `$XDG_CACHE_HOME/ScrcpyDesk` |
| 日志 | `data/logs/` | 同左 | 同左 |
| 录像默认 | 系统 Videos 目录 | 系统 Movies 目录 | 系统 Videos 目录 |

**文件划分：**

- `config.toml`：人类可读、可手改；外观、语言、关闭行为、工具路径、预设、窗口几何、无线端点。
- `sessions.json`：启动中的会话日志（PID、启动时间、token、录像路径）；正常停止后删除。
- `logs/app-YYYYMMDD.log`：应用自身 tracing 日志；保留 14 天 / 50 MB。
- `logs/session-<serial>-<timestamp>.log`：每个 scrcpy 会话的原始日志；随会话结束保留，供“打开日志目录”。
- `cache/downloads/`：下载临时文件；成功/失败后清理。

**配置示例（2026-12-10 原始设计示意，非当前 schema）：**

> 当前 `persist.rs` 持久化 `appearance`、theme choice、`language`、`close_behavior = quit | tray`、`hotkey`、`native_title_bar`、`[launch]` 草稿、工具路径、录像目录、窗口几何与 `[[wireless]]` 列表；配对码不落盘。`[launch]` 已取代下例的 `[profile.default]`。

```toml
schema = 1

[app]
appearance = "system"      # system | light | dark
language = "zh-CN"
close_behavior = "ask"     # ask | tray | quit
reduce_motion = false
native_title_bar = false   # false = 自绘标题栏（默认）；true = 系统标题栏，重启生效
# theme: light/dark 各存一个内置主题 id（16 套见 theme/list.rs），缺省用默认主题

[window]
x = 120.0
y = 80.0
w = 1180.0
h = 760.0
maximized = false

[tools]
scrcpy = ""                # 空 = 自动发现
adb = ""                   # 空 = 优先系统 adb

[profile.default]
max_size = 0               # 0 = 原生
max_fps = 60
bitrate = "8M"
video_codec = "h264"
audio = true
control = true
stay_awake = true
always_on_top = false
record_format = "mkv"

[wireless."192.168.1.42:39555"]
label = "Pixel 8"
auto_reconnect = true
```

**写入策略：**
- `config.toml` 用 `atomic-write-file` 或平台 `ReplaceFileW` 原子替换；保留 `.bak`。
- `schema` 版本 + 迁移函数；未知字段忽略（向前兼容），读取失败时备份原文件并用默认值启动，UI 提示“配置已重置，原文件在 …”。
- 设置变更 400 ms 防抖；由后台持久化线程写快照，不阻塞 UI；关闭/退出时同步 flush。
- 不存配对码、不存密码、不存 token；无线端点只存 IP:port 和标签。
- 窗口位置：`ui.window_position()`/`ui.window_size()` 采样；启动时 `Options::position` 恢复；第一帧用 `ui.monitors()` 校验是否落在已连接屏幕的工作区，不在则居中（允许一帧校正）。Wayland 不恢复位置。

### 4.6 i18n 策略

**决策：使用 CPUI 内置 Fluent（`i18n` feature），不自研。**

理由：
- `Translations::new().add(...).install()`、`t!`、`Translations::check()` 已经覆盖复数、属性、变量、完整性检查。
- 自带语言协商、`ui.set_language`、`cpui::i18n::languages()`。
- 自研只会重复 Fluent 的能力，还要自己维护复数规则。

**语言范围：**

- 源语言 `en-US`。
- 首发 `en-US` + `zh-CN`（人工校对）。
- 后续只保留 `en-US` + `zh-CN` 两种语言；`zh-TW`、`ja`、`ko` 不再发布，`Locale::from_tag` 把任何 `zh` 标签归到简体中文，其余未知语言回退英文。
- 不在 v1 发布德语/法语/西班牙语：CPUI 的 `Locale` 只有 5 种内置语言；如果只翻译应用文字而框架按钮仍是英文，会出现混合语言。未来要加，必须同时构造自定义 `Locale`（`Locale::en()` 逐字段替换）或等 CPUI 支持。
- **RTL**：当时 CPUI 0.2 能正确整形阿拉伯文/希伯来文，但布局不镜像。**v1 不发布 RTL 语言**；系统是阿拉伯语/希伯来语时回退英文。等 CPUI 路线图的“RTL 布局镜像”落地后，再加翻译、翻转图标、审查间距。不要做“半镜像”假支持。
- 设备名/日志是用户数据，不翻译；设备名中的 Unicode 双向控制字符要剥离（`U+202A..U+202E`、`U+2066..U+2069`），防止日志/UI 欺骗，但保留合法的阿拉伯文/希伯来文文字。

**文件组织：**

```text
locales/
  en-US/
    app.ftl
  zh-CN/
    app.ftl
```

当前实现每个 locale 只有一个 `app.ftl`。

- 消息 id 稳定，按界面区域前缀，如 `session-start`、`error-adb-unauthorized`、`wireless-pair-code`。
- 错误消息用完整句子 + 变量，不拼接片段。
- 所有可见文字都要进 FTL：按钮、tooltip、`aria_label`、`alt`、toast、对话框标题。
- 测试：`assert_eq!(translations().check(), Vec::<String>::new())`；CI 必跑。
- 日期：ISO 8601（`2026-12-10`）；时长 `mm:ss`；数字/货币本地化后置。

### 4.7 平台策略

**优先级：Windows P0 → macOS P1 → Linux P1（X11 完整，Wayland 降级）。**

理由：Windows 是当前开发环境，也是 scrcpy GUI 用户最密集的平台；macOS 次之；Linux 用户更习惯命令行，但对 GUI 仍有需求。

| 领域 | Windows | macOS | Linux |
|---|---|---|---|
| 进程清理 | 每会话 Job Object | 进程组 + SIGINT；残留清理 | 进程组 + PDEATHSIG；X11/Wayland 相同 |
| 优雅停止 | `WM_CLOSE` 到 scrcpy 窗口 | `SIGINT` 到进程组 | `SIGINT` 到进程组 |
| 窗口位置 | `GetWindowRect` | `CGWindowListCopyWindowInfo` | X11：`xdotool`/`wmctrl`；Wayland：不可得 |
| 托盘 | `tray-icon` | `tray-icon`（主线程） | `ksni` 后端；无 host 则禁用 |
| 全局快捷键 | 支持 | 支持 | X11 only；Wayland 禁用 |
| 文件对话框 | CPUI 原生 | CPUI 原生 | portal / zenity / kdialog；不可用则提示 |
| 拖放 | CPUI `dropped_files` | CPUI | CPUI（Wayland 需实测） |
| 通知 | `cpui-notify` Toast | 需要 `.app` bundle | D-Bus 通知服务 |
| 标题栏 | 自绘（默认）/ 系统回退 | 自绘（默认）/ 系统回退 | 自绘（默认）/ 系统回退 |
| 打包 | NSIS `.exe` / MSI | `.app` / `.dmg`，签名+公证 | `.deb` / AppImage |
| 特殊 | `windows_subsystem = "windows"` 隐藏控制台 | `LSUIElement` 仅托盘模式；通知需 bundle ID | glibc 2.28 构建；CJK 字体建议 |

**共同决策：**
- 默认自绘标题栏（顶栏即拖动区 + 应用标识、命令面板入口、最小化/最大化还原/关闭按钮），`native_title_bar` 开启后回退系统标题栏且不绘制自绘按钮——该选择在启动时读入（`window_options().decorations(...)`），改动重启生效。原方案“只用系统原生标题栏”的决定已被 Winc 风格自绘顶栏取代；原生回退保留给自绘有问题时的逃生口。
- 所有平台用逻辑像素；高 DPI 测试 125%/150%/200%。
- Windows 所有子进程加 `CREATE_NO_WINDOW`，避免控制台闪窗。
- macOS 下载的 scrcpy 二进制可能触发 Gatekeeper；优先让用户通过 Homebrew/系统包安装，或提供“已下载但被阻止”的说明。待验证。
- Linux 发布在较老发行版（Debian 10/Alma 8）构建，保证 glibc 2.28；AppImage 也要注意 glibc。
- Wayland 明确降级：窗口位置不可恢复、托盘/全局快捷键不保证、`always_on_top` 可能无效；在设置里显示“当前会话不支持”的原因，而不是静默失败。

### 4.8 依赖选择（2026-12-10 当时选型）

下表保留原始设计选型；当前依赖集合与版本以各 `Cargo.toml` / `Cargo.lock` 为准。

| 依赖 | 角色 | 说明 |
|---|---|---|
| `cpui`（当时 0.2，当前 0.3；启用 `i18n` feature） | UI/主题/组件/Offscreen | 核心框架；原始方案固定 0.2.x，2026-12-17 已升级至 0.3，升级前跑视觉门禁 |
| `cpui-notify = "0.2"` | 系统通知 | 当时可选；当前 manifest 未采用 |
| `tokio = "1"` | 异步运行时、进程、IO、超时 | `rt-multi-thread`、`process`、`io-util`、`time`、`sync` |
| `crossbeam-channel` | UI 事件总线 | 有界日志通道 + 无界关键事件通道 |
| `serde` + `toml` | 配置 | 人类可读；`serde_json` 用于会话日志/诊断报告 |
| `directories = "6"` | 平台路径 | 配置/数据/缓存 |
| `thiserror` | 错误类型 | 核心错误分类 |
| `tracing` + `tracing-subscriber` + `tracing-appender` | 应用日志 | 滚动文件；与 UI 控制台分离 |
| `ureq = "3"`（rustls） | 下载 | 轻量、阻塞；放在 `spawn_blocking`；流式读进度 |
| `sha2` | SHA256 校验 | 下载完整性 |
| `zip = "9"` / `tar` + `flate2` | 解压 | Windows zip；macOS/Linux tar.gz；白名单解压 |
| `which` | PATH 查找 | 查找 scrcpy/adb |
| `windows-sys` | Job Object、窗口消息、进程时间 | 仅 Windows；按 feature 引入 |
| `nix` / `libc` | 信号、进程组、PDEATHSIG | 仅 Unix |
| `sysinfo` | 进程身份/启动时间 | 残留清理；可选，避免自己解析 `/proc` |
| `uuid` | 会话 token | 窗口标题唯一标识 |
| `chrono` 或 `time` | 时间戳 | 日志/文件名；二选一 |
| `open` | 打开日志/录像目录 | 系统文件管理器 |
| `atomic-write-file` | 原子配置写入 | Windows 替换语义更稳 |
| `interprocess` | 单实例 local socket | 带消息、跨平台 |
| `tray-icon` | 托盘（Phase 2） | Linux 用 `ksni` feature |
| `global-hotkey` | 全局快捷键（Phase 3） | Windows/macOS/X11 |
| `auto-launch` | 开机启动（Phase 3） | 可选 |
| `cargo-packager` | 安装包（dev） | NSIS/dmg/deb/AppImage |
| `image`/`png` | golden 对比 | 仅测试 |
| `insta` | 参数快照（可选） | 也可用普通 assert |
| `proptest` | 解析器模糊测试（可选） | 可选 |

**不选：**
- `reqwest`：对一个下载功能太重；`ureq` 足够。
- `rfd`：CPUI 已内置跨平台文件对话框。
- `single-instance`：太旧，不能转发“显示窗口”；用 `interprocess`。
- `confy`：配置结构复杂、需要迁移和原子写；自己做更可控。

---

## 5. 测试与质量策略

### 5.1 测试金字塔

1. **核心纯逻辑单测**（最多、最快）：参数构建、输出解析、错误分类、配置迁移、下载校验、状态机。
2. **进程生命周期集成测试**：用测试二进制假子进程验证 Job Object/进程组/残留清理。
3. **UI 结构测试**：CPUI `Offscreen + Context + accessibility`，断言控件、状态、焦点、可访问名称。
4. **视觉回归**：固定字体/主题/时间的 PNG golden。
5. **真实设备 E2E**（最少、nightly/手动）：真手机 + 真 scrcpy。

### 5.2 CPUI Offscreen/Context 视觉与交互回归

2026-12-10 当时 CPUI 0.2 已提供（相关 Offscreen/Context 接口沿用至 0.3）：

- `Offscreen::new(w, h, scale)` / `Offscreen::with_fonts(...)`
- `Context::new(theme)`、`ctx.frame(&mut target, &mut app)`
- `target.snapshot()` → `Snapshot { width, height, pixels: Vec<u32> }`，像素 `0xAARRGGBB`
- `ctx.accessibility()` → `accesskit::TreeUpdate`
- `ctx.accessibility_action(ActionRequest)` 执行点击/聚焦/设值
- `ctx.input` 注入指针、键盘、文本、拖放

**确定性策略：**

- 用 `Offscreen::with_fonts` + 嵌入测试字体（Inter + Noto Sans SC 子集），避免系统字体差异；字体用 SIL OFL，随仓库附许可。
- `ctx.set_text_antialias(TextAntialias::Grayscale)`，关闭子像素抗锯齿，避免截图彩边。
- `Theme { motion: 0.0, .. }`，关闭过渡。
- `ctx.input.time = Some(t0)`，固定帧时间；不要用真实时钟。
- 固定 locale、固定设备 fixture、固定窗口尺寸；`ctx.frame` 跑两帧让布局稳定后再 snapshot。
- 像素比较带容差：每通道 Δ≤4（`CHANNEL_TOLERANCE`），允许 ≤0.5% 像素超容差（`PIXEL_SHARE_TOLERANCE`）；失败把 actual/diff 写到 `target/visual-out/` 并在 panic 里点名。系统字体渲染敏感、只在 Windows 上 bless。

**场景矩阵（当前 11 个 golden，`tests/visual.rs::scenes()`）：**

| 场景 | 尺寸 | 内容 |
|---|---|---|
| `device-dark` / `device-light` | 1200×890 | 镜像中页（demo 设备运行中）深/浅 |
| `ready-light` | 1200×890 | 已连接待启动（选中 PX7DEMO01，空闲设备） |
| `empty-dark` | 1200×890 | 无设备空状态（侧栏隐藏、Wi-Fi 配对主操作） |
| `advanced-dark` | 1200×890 | 高级设置页 |
| `themes-dark` | 1200×890 | 主题网格页（16 套，浅 8 + 深 8） |
| `settings-light` | 1200×890 | 设置页（系统集成、工具状态、折叠手动路径、外观/语言） |
| `diagnostics-light` | 1200×890 | 诊断页 + 内嵌控制台 |
| `narrow-900-dark` | 900×640 | 窄窗（侧栏 ≥720 仍在、主区不溢出） |
| `small-1080x746` / `small-960x640` | 1080×746 / 960×640 | 短窗下镜像中页完整可见（header/操作/说明卡/footer） |

golden 之外同一测试文件还断言：空状态无启动表单、每种模式的启动按钮命名、不可启动设备的原因与下一步、录制中按钮显示“正在重启会话…”、短窗不溢出、诊断页含控制台、关闭确认对话框、配对对话框的“手动连接”区、系统标题栏模式下不绘制自绘窗口按钮、每个主题都是可达按钮。其余测试总数以当前 `cargo xtask ci` 输出为准，不要在文档里写死。

**交互测试（不是只截图）：**

- 用 `ctx.accessibility()` 按 role + label 找控件，用 `accessibility_action(Action::Click)` 点击；断言按钮 `disabled`、对话框出现、状态文字变化。
- 文本输入：聚焦输入框后 `ctx.input.text.push_str("...")`，或 AccessKit SetValue。
- 键盘：`ctx.input.push_key(Key::Tab)`、`Shortcut`；断言焦点顺序和快捷键动作。
- 文件对话框：`ctx.input.file_dialog = Some((id, vec![path]))`；断言草稿路径更新。
- 拖放：`ctx.input.dropped = vec![path]`；断言 APK 确认/文件推送（Phase 3）。
- 关键流程脚本：
  - 点击开始 → fake backend 收到 `Start` → 注入 `Session(Running)` → 断言停止可用 → 点击停止 → 注入 `Exited` → 断言就绪。
  - 旧 generation 的 `Exited` 晚到 → 断言新会话仍为 Running。
  - 关窗时有会话 → 断言确认对话框；取消后窗口不关；确认后 `quit`。
  - 语言切换 → 断言文字变化、`Translations::check` 为空。

**测试架构：**

```rust
struct Harness {
    target: Offscreen,
    ctx: Context,
    app: DeskApp,
    backend: Arc<FakeBackend>,
    events: EventBus,
}

impl Harness {
    fn pump(&mut self) {
        while let Ok(ev) = self.events.try_recv() {
            self.app.state.apply(ev);
        }
    }
    fn click(&mut self, label: &str) { /* accessibility_action + frame */ }
    fn frame(&mut self) { self.ctx.frame(&mut self.target, &mut self.app); }
    fn snapshot(&mut self) -> &Snapshot { self.frame(); self.target.snapshot() }
}
```

`DeskApp` 持有 `Arc<dyn Backend>`；测试用 `FakeBackend` 记录命令、注入事件。`ui` 不直接依赖 Tokio/进程，测试无需真实 subprocess。

### 5.3 后端逻辑单测

**参数构建（`ScrcpyArgs`）：**

- 默认配置精确 `Vec<OsString>` 快照。
- 每个模式：screen/camera/virtual display/OTG/recording/read-only/wireless。
- 非法组合：camera-id + facing、camera-size + max-size、new-display + display-id、audio-dup 非 playback、no-control + 键鼠模式。
- 路径含空格/中文/引号：仍是单个 `OsString`，无 shell 拼接。
- 码率解析：`8M`、`8000000`、`128K`、非法输入。
- 窗口标题：包含 token、长度限制、控制字符剥离。
- `--record` 扩展名与 `--record-format` 一致；无扩展名自动补 `.mkv`。

**输出解析：**

- `adb devices -l`：USB、TCP、emulator、unauthorized、offline、no permissions、空列表、daemon 启动行、CRLF、Windows 尾随空格。
- `adb mdns services`：header、tab/多空格、pairing/connect/legacy、IPv4:port、畸形行、IPv6（当前不输出但要容错）。
- `scrcpy --version`：`scrcpy 5.0.1 <https://…>`；依赖块。
- `scrcpy --help`：能力探测（某些旧版本没有新 flag）；用 `^\s+(?:-\w,\s+)?--flag` 容忍短选项合并。
- 日志：`INFO:`/`WARN:`/`ERROR:`、`[FFmpeg]`、长行截断、ANSI/控制字符剥离。
- 退出码：0/1/2/其他。

**错误分类：**

fixture 驱动：`no devices`、`unauthorized`、`offline`、`no permissions`、`more than one device`、`Failed to install scrcpy-server`、`Could not find scrcpy-server`、`Could not open video stream`、`Failed to initialize video encoder`、`Address already in use`、`adb server version doesn't match`、`USB debugging (Security settings)`。每个断言错误码 + 推荐动作。

**下载/解压：**

- `SHA256SUMS.txt` 解析；大小写/多余空格。
- 校验和不匹配 → 删除临时文件、错误可重试。
- zip slip：`../evil`、绝对路径、符号链接 → 拒绝。
- 白名单：只提取 scrcpy/server/adb/DLL/LICENSE。
- 中断下载：临时文件清理/续传策略。
- 解压后校验必需文件；缺 server → 明确错误。
- 用 `ReleaseSource` trait 注入本地字节，测试不联网。

**配置：**

- 序列化 round-trip；未知字段忽略；旧 schema 迁移；损坏配置备份 + 默认值。
- 窗口几何越界 → 居中；多显示器变化。
- 原子写：并发写不产生半文件（用临时目录/线程测试）。

### 5.4 进程生命周期测试

不依赖真手机：

- 用测试二进制自身作为假子进程：`current_exe --test-child --spawn-grandchild`，子进程再 spawn 一个孙进程并 sleep。
- 测试 A：启动 → 优雅停止 → 父子孙全部退出。
- 测试 B：启动 → 强制停止 → 父子孙全部退出。
- 测试 C：启动后 `kill -9` GUI 测试进程（Windows 用 `TerminateProcess`），断言 Job Object / PDEATHSIG 生效，子进程退出。
- 测试 D：残留清理器只杀“PID + 启动时间 + token 匹配”的进程；对不匹配的同 PID 进程不动作。
- 测试 E：录像中强制停止 → 标记“可能不完整”，不删除文件。

这些测试能覆盖 80% 的“孤儿进程”风险，不需要真设备。

### 5.5 门禁命令形态（2026-12-10 草案）

> 以下保留原始计划口径，不是当前门禁实现；当前命令与返回以 `README.md`、`AGENTS.md` 和 `xtask/src/main.rs` 为准。

用一个 `xtask` crate 统一，避免 Python/Node：

```bash
cargo xtask ci          # fmt + clippy + test + i18n + 结构视觉
cargo xtask visual      # PNG golden（默认不 bless）
cargo xtask visual --bless
cargo xtask e2e --serial 706fc5a1
cargo xtask dist        # cargo packager --release
```

`cargo xtask ci` 内部：

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p scrcpy-desk-testkit --test visual
cargo deny check
```

CI 矩阵：

- **Windows**：全量（单测 + 结构 + PNG + 打包 smoke）。
- **macOS**：构建 + 单测 + 结构视觉（PNG 可选，若嵌入字体则跑）。
- **Linux**：构建 + 单测 + 结构视觉 + `.deb` smoke。
- **Nightly/手动**：真实设备 E2E（自托管 Windows runner + 一台测试机）。

`cargo-deny` 检查许可证（Apache-2.0/MIT/BSD/OFL）与安全公告；`cargo-audit` 每周跑。

---

## 6. 分阶段实施计划

### Phase 0：风险钉子（1–2 周）

**目标：用最短路径验证最大风险，不写产品 UI。**

要验证的 5 件事：

1. CPUI 窗口能正常显示中文/英文、HiDPI、文件对话框、拖放。
2. `run_in_background` + 第一次 `update` 里 `open_window(Window::MAIN)` 的生命周期；`Waker` 从 Tokio 线程唤醒；`update` 是否按预期运行。
3. 从 CPUI 里 spawn 真实 scrcpy，`ADB`/`SCRCPY_SERVER_PATH` 生效，stdout/stderr 能实时进 UI；停止用 `WM_CLOSE`/SIGINT；强杀 GUI 后 Job Object/PDEATHSIG 生效。
4. `Offscreen` + 嵌入字体 + `accessibility()` 能稳定出 golden 和可点击控件。
5. `tray-icon`/`global-hotkey` 在 CPUI 的 winit 事件循环里能否在主线程创建并收到事件；`interprocess` 单实例能否转发 `show`。

**交付物：**
- `spikes/` 小原型（不追求结构）。
- `docs/adr/0001-control-plane.md`、`0002-cpui-lifecycle.md`、`0003-process-cleanup.md`。
- 一页“可行/不可行/降级”结论。

**验收：**
- 真机 USB 启动/停止一次；强制杀 GUI 后无 scrcpy 子进程。
- 一张 1180×760 golden 通过；AccessKit 能找到按钮并点击。
- 托盘菜单事件、全局快捷键事件能到达 `update`（或明确记录不可行及替代方案）。

### Phase 1：USB 会话闭环 MVP（4–5 周）

**目标：Windows 上可日常使用。**

交付：
- App shell、主题、路由、en/zh-CN、配置/窗口几何。
- 首次启动工具检测/下载/校验/解压/自定义路径。
- `adb devices -l` 轮询、设备状态、授权/离线引导、设备详情。
- 每设备独立草稿 + 启动/停止；多会话（软上限 4）。
- 默认/低延迟/高质量预设；只读、保持唤醒、关屏、置顶、全屏。
- 录制基础版（路径、红点、停止校验）。
- 日志控制台（级别/搜索/跟随/复制/打开目录）。
- 错误分类 + 横幅 + 详情 + 复制报告。
- 诊断页（版本、adb server、Doctor、重启 ADB）。
- Windows NSIS 安装包；`windows_subsystem`；窗口图标。

验收：
- 干净 Windows VM + 真机：首次镜像 ≤ 90 秒；已装工具 ≤ 15 秒。
- 20 次启停 0 孤儿；2 台设备并发 30 分钟无 UI 卡顿。
- 未授权/离线/编码器失败三类错误都有可执行提示。
- en/zh-CN、浅/深色、900×640 窄窗口 golden 通过。
- `cargo xtask ci` 绿。

### Phase 2：无线与可运维（3–4 周）

**目标：从“能用”到“愿意每天用”。**

交付：
- 无线配对向导（mDNS + 手动 IP:port；配对码走 stdin）。
- 已保存端点、自动重连（退避）、断开/忘记。
- 预设管理（重命名/复制/删除）；高级参数（编码器、缓冲区、窗口初始位置）。
- 截图；录像增强（打开/显示、磁盘空间提示）。
- 托盘 + 关闭到托盘；单实例；系统通知；检查 scrcpy 更新。
- 日志导出/诊断报告 Markdown；错误分类扩充。
- 首次启动向导打磨。

验收：
- Android 11+ 真机从零配对 ≤ 90 秒；Wi-Fi 开关后 ≤ 15 秒自动重连。
- 关闭窗口后镜像继续；托盘“显示/停止全部/退出”正确；第二次启动聚焦已有窗口。
- 3 台设备并发；通知点击回到对应设备。
- 托盘不可用/通知不可用时 UI 给出原因，不崩溃。

### Phase 3：高级模式与平台（4–6 周）

**目标：覆盖 scrcpy 的高价值长尾，并补齐 macOS/Linux。**

交付：
- 摄像头模式（camera-id/facing/size/fps/high-speed/torch/zoom）。
- 虚拟显示（new-display/flex/start-app/system decorations）。
- OTG（USB only，明确警告）。
- 显示/编码器/摄像头枚举与选择。
- 文件推送/APK 安装（拖放 + 确认 + 进度）。
- 镜像窗口几何记忆（Windows/macOS/X11；Wayland 禁用）。
- 全局快捷键（默认关闭，X11 限定）。
- macOS 签名/公证 `.dmg`；Linux `.deb`/AppImage；开机启动。
- 应用更新（cargo-packager-updater，签名清单）。

验收：
- 摄像头/虚拟显示在支持设备上可用；OTG 在 USB 设备上可用。
- APK 拖放安装有进度/成功/失败反馈。
- macOS 干净机器通过 Gatekeeper；Linux Debian 12/Ubuntu 24.04 可启动。
- 快捷键冲突有提示；Wayland 下显示“不支持”的原因。

### Phase 4：打磨与规模化（持续）

- 命令面板（`Ctrl/Cmd+K`）快速启动/停止/切设备。
- 主题细节、密度切换、界面缩放。
- 可访问性审计（NVDA/VoiceOver）、对比度、焦点顺序。
- 性能预算：1180×760 帧 < 3 ms；3 会话内存 < 120 MB；空闲 CPU 0%。
- RTL：等 CPUI 布局镜像落地后再做，不提前承诺。
- 崩溃报告本地化、beta 反馈闭环。

---

## 7. 主要风险与未决问题

### 7.1 风险表

| 风险 | 影响 | 缓解 | 验证 |
|---|---|---|---|
| CPUI 版本/API 变动（当时基线 0.2，当前 0.3） | 高 | 按 manifest 固定版本；平台适配层隔离；升级前跑全量视觉门禁；给上游提 issue/PR | Phase 0 把文档示例跑一遍；每季度评估升级 |
| `App::update` 语义与任务描述不一致 | 中 | 统一 `run_in_background` + 首次 `update` 开窗；不依赖 `run` 的默认退出 | Phase 0 日志验证；两种启动路径对比 |
| 孤儿 scrcpy/adb | 高 | 每会话 Job Object；Unix 进程组 + PDEATHSIG；残留清理 | 100 次启停 + 强杀 GUI 测试 |
| 录像被强制停止损坏 | 中 | 默认 MKV；优雅停止优先；强杀前警告 | 真机录像停止/强杀后播放测试 |
| 无线 mDNS/OEM 差异 | 中高 | 手动 IP 兜底；容错解析；真机矩阵；`track-services` 后置 | Pixel/Samsung/小米/Android 11–17 |
| scrcpy CLI 漂移 | 中 | 钉住测试版本；`--help` 能力探测；参数构建测试 | 5.0.x + 3.x 旧版 fixture |
| 下载/Gatekeeper/代理 | 中 | SHA256；官方资产；手动路径；代理设置后置；错误提示 | 干净 Windows/macOS；企业代理 |
| Wayland 限制 | 中 | 明确降级；窗口位置/托盘/快捷键按能力禁用 | GNOME/KDE Wayland 实测 |
| 字体/golden 跨平台 | 中 | 嵌入测试字体；灰度 AA；固定时间/主题 | CI 三平台 golden |
| 多会话资源 | 中 | 软上限 4；启动确认；不自动全启 | 4 设备 30 分钟压测 |
| 安全（命令注入/日志注入/下载） | 高 | 无 shell、OsString、白名单解压、SHA256、剥离控制字符/双向控制符 | 安全测试 + fuzz 解析器 |
| 许可/商标 | 中 | 运行时下载不重分发；附 scrcpy/CPUI/字体许可；名称标注“非官方” | 法律/许可 review |
| 真实设备覆盖不足 | 中 | 自托管设备 lab；nightly E2E；beta 用户反馈 | 设备矩阵 |

### 7.2 未决问题（附验证方法）

1. **CPUI 托盘/全局快捷键能否在它的 winit 循环里稳定工作？**
   验证：Phase 0 最小原型；Windows/macOS/Linux 各测创建、菜单事件、退出清理；失败则改为“仅窗口模式”，托盘后置。
2. **`run_in_background` + `update` 在窗口关闭/重开时的精确语义？**
   验证：日志打点，覆盖启动、开窗、关窗、托盘显示、`app.quit` 五条路径；确认不会提前退出或重复退出。
3. **Windows Job Object 的“spawn 后加入”竞态是否需要原子创建？**
   验证：强杀 GUI 100 次，检查是否有 scrcpy 残留；若有，采用 `PROC_THREAD_ATTRIBUTE_JOB_LIST`。
4. **macOS 下载的 scrcpy 二进制是否会被 Gatekeeper 阻止？**
   验证：干净 macOS 13/14；浏览器下载 vs 应用内下载；必要时改为“引导 Homebrew 安装”。
5. **Linux 官方 scrcpy tar.gz 在目标发行版的可运行性？**
   验证：Debian 12、Ubuntu 24.04、Fedora；检查动态库/glibc；必要时改为系统包。
6. **`adb mdns services` 在 Android 11–17/OEM 上的输出稳定性？**
   验证：设备矩阵；解析器 fixture；失败时手动 IP。
7. **`tray-icon` 的 ksni 后端菜单在 GNOME/KDE 是否可用？**
   验证：Phase 0/2 原型；无 host 时禁用。
8. **`interprocess` 命名空间 socket 在 macOS 的路径/权限？**
   验证：三平台单实例测试；peer credentials。
9. **应用名称/商标是否可用？**
   验证：法律检索；UI/关于页标注“Unofficial GUI for scrcpy”；不使用 scrcpy 官方 logo。
10. **是否提供离线安装包（内含 scrcpy）？**
    验证：许可 review；若提供，附 LICENSE/NOTICE，并保持“运行时下载”为默认。
11. **CPUI 何时支持 RTL 布局镜像？**
    验证：跟踪路线图；在支持前不发布 RTL 语言。
12. **真实设备 E2E runner 的硬件/网络条件？**
    验证：自托管 Windows 机器 + 一台测试机 + 可切换 Wi-Fi；nightly 跑。

---

## 8. 仓库骨架设想（历史，非当前目录）

```text
scrcpy-desk/
  Cargo.toml                     # workspace
  rust-toolchain.toml            # 固定 Rust 版本
  README.md
  LICENSE
  crates/
    scrcpy-desk/                 # 二进制 crate：CPUI 应用与视图
      src/main.rs                # 启动、run_in_background、ShutdownGuard
      src/app.rs                 # App 实现：ui/update/close_requested
      src/state.rs               # DeskState + 纯事件归约
      src/route.rs               # 路由枚举与导航
      src/actions.rs             # cpui::actions! 命令与 Keymap
      src/theme.rs               # 品牌主题令牌
      src/i18n.rs                # Fluent 安装、Locale 映射
      src/view/                  # mod（壳/路由分发）/chrome（顶栏/侧栏/控制台卡）/device/settings/diagnostics/pairing/toast/widgets
      src/theme.rs + theme/      # 令牌推导与 16 套内置配色（list/palettes）
      src/components/            # device_row/status_dot/session_card/log_view/empty_state
      src/platform/              # tray/hotkey/single_instance/notify/window_geometry
      locales/                   # en-US, zh-CN, ...
    scrcpy-desk-core/            # 无 CPUI 依赖的领域核心
      src/adb/                   # devices/mdns/pair/commands/parse
      src/scrcpy/                # args/probe/logs/exit
      src/session/               # spec/state_machine/actor/registry
      src/process/               # spawn/job_object/process_group/reaper
      src/tools/                 # discover/download/verify/extract/layout
      src/config/                # schema/paths/store/migrate
      src/diagnostics/           # classify/report
      src/model/                 # device/session/profile/wireless
      src/events.rs              # AppEvent/Command
      src/error.rs               # 错误类型与用户动作
    scrcpy-desk-testkit/         # 测试工具
      src/harness.rs             # Offscreen/Context/AccessKit 测试驱动
      src/fake_backend.rs        # 记录命令、注入事件
      src/fixtures.rs            # adb/scrcpy 输出与日志 fixture
      src/golden.rs              # PNG 对比/生成 diff
  xtask/                         # ci/visual/bless/e2e/dist
  tests/
    fixtures/                    # adb/scrcpy 输出、错误日志、压缩包样本
    golden/                      # PNG golden
    e2e/                         # 真机脚本/说明
  docs/
    adr/                         # 架构决策记录
    ux/                          # 流程图、线框、文案规范
    testing.md                   # 测试与门禁
  packaging/
    icons/                       # 应用图标/窗口图标
    windows/                     # NSIS 配置
    macos/                       # Info.plist/entitlements
    linux/                       # .desktop/依赖
```

**模块职责一句话：**

- `scrcpy-desk/src/app.rs`：CPUI 生命周期、事件泵、窗口/托盘协调。
- `scrcpy-desk/src/state.rs`：纯领域状态与 `apply(event)`，可在无 UI 下测试。
- `scrcpy-desk/src/view/`：每个路由一个渲染函数（`mod.rs::page` 按 `Route` 分发），只读状态、只发非阻塞命令；配对与退出/录制确认是模态对话框，不是路由。
- `scrcpy-desk-core/src/scrcpy/args.rs`：把 `LaunchSpec` 变成精确的 `Vec<OsString>`，唯一允许拼 scrcpy 参数的地方。
- `scrcpy-desk-core/src/session/actor.rs`：每设备一个 actor，串行处理启停，持有子进程/Job/进程组。
- `scrcpy-desk-core/src/process/`：平台级进程树清理、优雅停止、残留清理。
- `scrcpy-desk-core/src/tools/`：发现/下载/校验/解压，确保只运行可信二进制。
- `scrcpy-desk-testkit/src/harness.rs`：用 CPUI Offscreen/Context/AccessKit 驱动 UI，不启真实进程。

---

## 9. 最终建议

如果只做一件事：**先做 Phase 0 的“CPUI + 真 scrcpy + 强杀不留孤儿 + Offscreen golden”四件事**。这四件事决定项目是否成立；它们过了，再投入 UI 和功能。

如果只做一条产品线：**Windows USB + 多设备 + 日志/错误恢复**。这是用户雇这个 GUI 的最核心原因；无线、摄像头、虚拟显示都是在这个闭环成立之后的增量。

如果只能记住一个架构原则：**CPUI 是控制面，scrcpy 是数据面。** 所有设计取舍——不内嵌视频、不重写协议、不把进程管理塞进 `ui`、用 `update` 做事件归约、用 OS 原语兜底孤儿进程——都从这句话推导出来。

---

## 附录：实施状态快照（2026-12-10 起，2026-12-15 快照，2026-12-17 校准）

本方案后续据此完成重构；以下保留历史状态并标明未落地项，当前事实仍以代码、`README.md`、`AGENTS.md` 为准：

- **截至当时，Phase 0–2 的主要闭环已落地并实测**：CPUI 外壳（当时的三区布局已在 2026-12-15 收敛，见下条）、真实 Supervisor（adb/mDNS 轮询、每设备 actor、Job Object、1.2s 启动观察窗）、真机镜像启停且强杀无孤儿、首次启动自动下载钉住版本（SHA256 校验 + 白名单解压）、无线配对与自动重连退避、托盘/单实例/全局快捷键、持久化与窗口几何恢复、Recenter 接线、Fluent i18n（en-US/zh-CN）。
- **工程组织**：core 与 app 合并为根 workspace 的两个 crate（`crates/scrcpy-desk-core`、`crates/scrcpy-desk`），门禁为 `cargo xtask ci`（替代方案设想的 Python 检查链）；视觉回归用 Offscreen golden + 无障碍树断言；`cargo xtask dist` 在 Windows 且 `cargo-packager` 可用时构建 NSIS 安装包，否则回退裸 release binary。
- **截至当时，Phase 3 的部分能力已落地**：摄像头/虚拟显示/OTG 模式 UI 与真机枚举、NSIS 打包路径。仍未完成：原计划中的文件推送/APK 拖放、开机启动、macOS/Linux 打包，以及 Unix 平台的 PDEATHSIG 与托盘宿主（进程组已实现，Linux 整包交叉编译待 Linux CI）、应用自动更新、签名公证。相机 torch/zoom 控件已于 2026-12-17 落地（见下条）。
- 仓库根目录的旧 Rune 实现已归档至 `legacy/`（不参与构建），当前架构与命令以根目录 `AGENTS.md` 为准。
- **UI/架构同步（2026-12-15，Winc 主题 + 自绘标题栏 + 一屏 UX）**：主界面改为一屏式 Device 流程（空状态隐藏侧栏、已连接单操作、镜像中会话控制，见 §3.1–§3.3），启动表单移入独立 Advanced 页，控制台收进 Diagnostics 页内嵌卡片（`LogFilter::Debug` 等五档），顶栏保留应用标识 + 自绘窗口按钮（命令面板入口于 2026-12-17 加入，见下条；`native_title_bar` 回退系统标题栏、重启生效），16 套主题网格独立到 Themes 页，录制开关走“会重启会话”确认对话框，无线已保存端点仅在非空时出现在侧栏。对应 11 个 golden 场景（§5.2）。镜像中的「把镜像窗口调到眼前」按钮已接线；Wi-Fi 配对仍是模态对话框而非整页向导。
- **现状校准（2026-12-17）**：依赖已升级至 CPUI 0.3；顶栏新增 Ctrl+K 命令面板入口；Advanced 页已提供启动时生效的相机 torch/zoom 控件。当前事实以代码、根目录 `README.md` 与 `AGENTS.md` 为准。
