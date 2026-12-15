# Scrcpy Desk UI copy: zh-CN, translated from en-US.
# Ids are stable and kebab-case; keep this file in step with `Msg` in src/i18n.rs.

## Window chrome and routes.

app-name = Scrcpy Desk
add-device = 添加设备
settings = 设置
diagnostics = 诊断
devices = 设备
refresh-devices = 刷新设备
wireless = 无线
pair-device = 通过 Wi-Fi 配对设备
auto-reconnect = 自动重连

## Wireless pairing and saved endpoints (scheme §3.4).

pair-dialog-title = 添加设备
pair-hint = 在手机上打开：无线调试 → 使用配对码配对设备。
pair-endpoint = 配对地址
pair-code = 配对码
pair-code-hint = 手机上显示的 6 位数字。配对码只保存在内存中，不会写入磁盘。
pair = 配对
pair-cancel = 取消
pair-close = 关闭
pair-busy = 正在配对…请保持手机停留在该页面。
pair-prefill = 网络中发现：
pair-result-paired = 配对成功。
pair-result-wrong-code = 配对码被拒绝，请核对 6 位数字后重试。
pair-result-unreachable = 无法连接到该地址的手机。
pair-result-timed-out = 手机未响应，配对超时。
pair-result-awaiting-code = adb 没有收到配对码，请重试。
pair-result-adb-unavailable = adb 无法启动或其服务不可用。
pair-result-failed = adb 拒绝了配对请求。
pair-result-unknown = adb 输出了无法识别的结果，请查看控制台。
pair-action-enter-code-again = 重新打开无线调试，输入当前的配对码。
pair-action-check-network = 确认手机与电脑在同一网络。
pair-action-restart-adb = 重启 adb 服务后再次配对。
pair-action-retry = 请再次尝试配对。
pair-action-open-logs = 打开控制台查看完整的 adb 输出。
pair-finding-port = 正在查找手机的调试端口…
pair-no-port = 配对成功，但没有发现调试端口。请手动输入手机的 IP:端口，然后在无线列表连接。
wireless-connected = 已连接
wireless-connecting = 连接中…
wireless-disconnected = 未连接
wireless-forget = 忘记此设备
wireless-empty = 还没有保存的无线端点。

## Device list and the empty state.

no-devices = 还没有设备
no-devices-hint = 用 USB 连接手机，或通过 Wi-Fi 配对。
select-device = 选择设备
select-device-hint = 在左侧选择设备，查看会话与启动设置。

## Device status.

status-running = 运行中
status-starting = 启动中
status-stopping = 停止中
status-ready = 就绪
status-unauthorized = 待授权
status-offline = 离线
status-failed = 失败

## Device page.

session = 本次会话
session-config = 配置
session-audio = 音频
session-behavior = 行为
session-window = 镜像窗口
session-window-standalone = 独立窗口（scrcpy）
copy-command = 复制命令
restart-apply = 重启并应用
stop = 停止
start = 开始镜像
record = 录制
stop-recording = 停止录制
screenshot = 截图
more = 更多
launch-settings = 启动设置
preset = 预设
max-size = 分辨率上限
frame-rate = 帧率
bit-rate = 码率
codec = 编码
audio = 音频
keep-awake = 保持唤醒
turn-screen-off = 关闭设备屏幕
read-only = 只读
always-on-top = 始终置顶
fullscreen = 全屏
record-to = 录制到
choose-path = 选择路径
no-behavior-options = scrcpy 默认

## Preset, size and audio option labels.

preset-default = 默认
preset-smooth = 流畅
preset-high-quality = 高清优先
preset-custom = 自定义
size-native = 不限制
audio-on = 开
audio-off = 关

## Console.

console = 控制台
all-levels = 全部
follow = 自动滚动
copy = 复制
open-log-directory = 打开日志目录
search-logs = 搜索日志
console-empty = 没有符合筛选条件的日志。

## Status bar and Diagnostics.

tools-ready = 工具就绪
tools-missing = 缺少工具
background-tasks = 后台任务
version = 版本
adb-status = adb 状态
adb-running = 运行中
backend = 后端
copy-report = 复制报告
restart-adb = 重启 adb
diagnostics-hint = 复制报告可用于反馈问题；设备无响应时再重启 adb。

## Settings.

appearance = 外观
appearance-system = 系统
appearance-light = 浅色
appearance-dark = 深色
language = 语言
tool-paths = 工具路径
scrcpy-path = scrcpy 可执行文件
adb-path = adb 可执行文件
browse = 浏览
record-dir = 录像目录
settings-hint = 修改会自动保存。
i18n-todo = 界面文案来自 locales/ 下的 Fluent 目录。

## System integration (scheme §4.4).

system-integration = 系统集成
close-behavior = 关闭窗口时
close-behavior-quit = 退出 Scrcpy Desk
close-behavior-tray = 收进托盘
global-hotkey = 全局快捷键
global-hotkey-hint = Ctrl+Alt+Shift+C 将选中且运行中的镜像窗口重新居中；若 C 被占用则改用 K。
tray-show = 显示 Scrcpy Desk
tray-stop-all = 停止全部会话
tray-quit = 退出

## Session modes and their options (scheme §6 Phase 3).

session-mode = 会话模式
mode-mirror = 镜像
mode-camera = 摄像头
mode-virtual-display = 虚拟显示
mode-otg = OTG
camera-facing = 朝向
camera-size = 摄像头分辨率
camera-id = 摄像头 ID
camera-id-hint = 默认摄像头
camera-high-speed = 高帧率采集
facing-default = scrcpy 默认
facing-back = 后置
facing-front = 前置
facing-external = 外接
display-size = 显示尺寸
flex-display = 随窗口缩放
start-app = 启动应用
start-app-hint = 应用包名、?前缀或 +包名。留空显示虚拟显示自带的启动器；关闭系统装饰后需指定应用，否则没有画面。
system-decorations = 系统装饰
size-auto = 自动
otg-warning = 仅支持 USB。键盘鼠标直通手机、不显示画面；录制与只读在此模式下不生效。
camera-detected = 本机摄像头：
camera-none = 未能读取摄像头列表，改用预设分辨率。
flex-needs-control = 随窗口缩放需要控制权限，请先关闭只读。
camera-torch = 手电筒
camera-zoom = 缩放
check-update = 检查更新
update-available = 有新版本可用
update-up-to-date = 已是最新版本
update-unavailable = 无法检查更新

## 会话启动动作、无法启动时的指引与操作反馈。

start-camera = 打开摄像头
start-virtual-display = 创建虚拟显示
start-otg = 连接 OTG
mode-mirror-hint = 在窗口中显示手机画面并可控制。
mode-camera-hint = 把手机摄像头作为画面源。
mode-virtual-display-hint = 在手机上创建第二块屏幕并镜像。
status-action-authorize = 解锁手机并允许 USB 调试。
status-action-reconnect = 重新插线后刷新设备列表。
retry = 重试
tools-missing-hint = 未找到 scrcpy 或 adb，请在设置中选择工具路径。
open-settings = 打开设置
toast-command-copied = 已复制启动命令
toast-report-copied = 已复制诊断报告
toast-screenshot-saved = 截图已保存
toast-screenshot-failed = 截图失败
toast-restarting = 正在按新设置重启
open-folder = 打开文件夹

## Labels added for the rail, empty state and form groups.

serial = 序列号
picture = 画面
audio-quality = 音质
recording = 录制
next-start-hint = 修改将在下次启动时生效；当前会话保持启动时的设置。
view-logs = 查看日志
clear-logs = 清空日志
console-no-logs = 还没有日志。
toast-log-copied = 已复制日志
toast-connecting = 正在连接
connect = 连接
disconnect = 断开
forget-confirm = 忘记这个端点？
manual-connect = 手动连接
manual-connect-hint = 已配对的手机：填写调试地址（IP:端口）。
connect-address = 调试地址
empty-step-usb-debug = 打开开发者选项并启用 USB 调试。
empty-step-authorize = 用 USB 连接手机，并在手机上允许调试。
empty-step-start = 在左侧选择设备，然后开始镜像。
start-info = 启动说明
next-step = 下一步
checking-update = 正在检查更新…
update-not-configured = 这个构建没有配置更新渠道。
update-fetch-failed = 连不上更新服务器，请检查网络后重试。
confirm-restart-adb = 确认重启 ADB
close-stops-sessions = 关闭窗口会停止全部正在运行的镜像会话。
recenter-failed = 无法居中镜像窗口
no-sessions-running = 没有正在运行的会话
pair-busy-close-hint = 关闭此对话框不会取消配对；配对结束后结果会提示你。
record-dir-sync-hint = 这里的修改会同步到设备页的录制路径。
rediscover-tools = 重新检测工具
downloading-tools = 正在下载工具
wireless-forgotten = 已忘记这个端点
recording-restarting = 正在重启会话…
record-restarts-hint = 开始或停止录制会重启当前会话。
record-needs-session = 先开始会话才能录制。
record-otg-none = OTG 模式没有画面，无法录制。
screenshot-needs-ready = 设备未就绪，暂时无法截图。
screenshot-needs-tools = 未找到 adb，无法截图。
toast-recording-started = 已开始录制，会话已重启
toast-recording-stopped = 已停止录制，会话已重启
copy-session-command = 复制会话命令
restart-apply-hint = 会重启当前会话；录制中会结束录制。
camera-advanced = 高级参数
dismiss = 忽略
reset-defaults = 恢复默认
confirm-reset-defaults = 确认恢复默认？
quit-confirm-title = 仍有会话在运行
quit-confirm-stop = 停止并退出
toast-save-failed = 设置未能保存
toast-adb-restarted = adb 服务已重启
toast-adb-restart-failed = 重启 adb 失败
toast-recentered = 已居中镜像窗口
tool-paths-apply-hint = 手输路径后按回车或点「重新检测工具」生效。
settings-top-bar-hint = 外观与语言在下方「外观与主题」里。
undo = 撤销
theme = 主题
theme-light = 浅色主题
theme-dark = 深色主题
theme-name-day = 晴昼
theme-name-xuan = 宣纸
theme-name-sky = 晴空
theme-name-paper = 素纸
theme-name-vermilion = 朱砂
theme-name-mist = 晨雾
theme-name-veil-snow = 雪幕
theme-name-veil-linen = 纱幕
theme-name-night = 夜航
theme-name-ridge = 远山
theme-name-ink = 墨蓝
theme-name-ember = 炭火
theme-name-midnight = 深夜
theme-name-dusk = 暮紫
theme-name-veil-night = 夜幕
theme-name-veil-umber = 檀幕
window-minimize = 最小化
window-maximize = 最大化
window-restore = 还原
window-close = 关闭窗口
theme-hint = 浅色与深色外观各保存一套主题；点击当前外观的主题立即生效，另一套在切换外观后生效。
theme-saved-light = 已保存，切换到浅色外观后生效
theme-saved-dark = 已保存，切换到深色外观后生效
native-title-bar = 使用系统标题栏
native-title-bar-hint = 关闭时使用应用自绘标题栏与窗口按钮；重启 Scrcpy Desk 后生效。
connect-title = 连接一台手机
launch-settings-hint = 这些设置只在下次启动时使用；默认值已经适合大多数人。
appearance-themes = 外观与主题
change-theme = 更换主题…
diagnostics-console = 诊断与控制台…
back = 返回
done = 完成
external-window-title = 手机画面在独立窗口显示
external-window-hint = scrcpy 负责画面与操控；这个窗口只做启动与会话控制。
recenter-hint = 快捷键 Ctrl+Alt+Shift+C 可把镜像窗口调到眼前
record-confirm-title = 重启会话并录制？
record-confirm-body = 开始或停止录制需要重启当前会话，镜像画面会中断约 1 秒。
record-confirm-action = 重启并继续
keep-awake-hint = 连接期间手机不会自动熄屏
turn-screen-off-hint = 手机熄屏，但电脑上的镜像继续显示
read-only-hint = 只能看画面，不能在电脑上操作手机
always-on-top-hint = 镜像窗口浮在其它窗口之上
fullscreen-hint = 镜像窗口全屏显示
pair-needs-fields = 请先填写有效的配对地址和 6 位配对码
connect-needs-address = 填写调试地址后可连接
advanced-settings = 高级设置…
manual-paths = 手动指定路径…
recenter-window = 把镜像窗口调到眼前
command-palette = 命令面板
palette-placeholder = 输入操作名称…
palette-empty = 没有匹配的操作
