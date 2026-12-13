# Scrcpy Desk UI copy: zh-TW, converted from zh-CN with Taiwan terms.
# Ids are stable and kebab-case; keep this file in step with `Msg` in src/i18n.rs.

## Window chrome and routes.

app-name = Scrcpy Desk
add-device = 新增裝置
settings = 設定
diagnostics = 診斷
devices = 裝置
refresh-devices = 重新整理裝置
search-devices = 搜尋裝置
wireless = 無線
pair-device = 透過 Wi-Fi 配對裝置
auto-reconnect = 自動重新連線

## Wireless pairing and saved endpoints (scheme §3.4).

pair-dialog-title = 新增裝置
pair-hint = 在手機上：無線偵錯 → 使用配對碼配對裝置。
pair-endpoint = 配對位址
pair-code = 配對碼
pair-code-hint = 手機上顯示的 6 位數字。配對碼只保留在記憶體中，不會寫入磁碟。
pair = 配對
pair-cancel = 取消
pair-close = 關閉
pair-busy = 正在配對…請讓手機停留在該畫面。
pair-prefill = 在網路上找到：
pair-result-paired = 配對成功。
pair-result-wrong-code = 配對碼遭到拒絕，請核對 6 位數字後再試一次。
pair-result-unreachable = 無法透過該位址連線到手機。
pair-result-timed-out = 手機沒有回應，配對逾時。
pair-result-awaiting-code = adb 沒有收到配對碼，請重新配對。
pair-result-adb-unavailable = adb 無法啟動，或其伺服器無法使用。
pair-result-failed = adb 拒絕了配對要求。
pair-result-unknown = adb 輸出了無法辨識的結果，請查看主控台。
pair-action-enter-code-again = 重新開啟無線偵錯，輸入目前的配對碼。
pair-action-check-network = 確認手機與電腦連線到同一個網路。
pair-action-restart-adb = 重新啟動 adb 伺服器後再次配對。
pair-action-retry = 請再次嘗試配對。
pair-action-open-logs = 開啟主控台，查看完整的 adb 輸出。
pair-finding-port = 正在尋找手機的偵錯連接埠…
pair-no-port = 配對成功，但沒有找到偵錯連接埠。請手動輸入手機的 IP:連接埠，再從無線清單連線。
wireless-connected = 已連線
wireless-connecting = 連線中…
wireless-disconnected = 未連線
wireless-forget = 忘記此裝置
wireless-empty = 還沒有儲存的無線端點。

## Device list and the empty state.

no-devices = 還沒有裝置
no-devices-hint = 用 USB 連接手機，或透過 Wi-Fi 配對。
select-device = 選擇裝置
select-device-hint = 在左側選擇裝置，查看工作階段與啟動設定。

## Device status.

status-running = 執行中
status-starting = 啟動中
status-stopping = 停止中
status-ready = 就緒
status-unauthorized = 等待授權
status-offline = 離線
status-failed = 失敗

## Device page.

session = 本次工作階段
session-config = 設定
session-audio = 音訊
session-behavior = 行為
session-window = 鏡像視窗
session-window-standalone = 獨立視窗（scrcpy）
copy-command = 複製指令
restart-apply = 重新啟動並套用
stop = 停止
start = 開始鏡像
record = 錄製
stop-recording = 停止錄製
screenshot = 截圖
more = 更多
launch-settings = 啟動設定
preset = 預設
max-size = 解析度上限
frame-rate = 影格率
bit-rate = 位元率
codec = 編碼
audio = 音訊
keep-awake = 保持喚醒
turn-screen-off = 關閉裝置螢幕
read-only = 唯讀
always-on-top = 最上層顯示
fullscreen = 全螢幕
record-to = 錄製到
choose-path = 選擇路徑
no-behavior-options = scrcpy 預設

## Preset, size and audio option labels.

preset-default = 預設
preset-smooth = 流暢
preset-high-quality = 高畫質優先
preset-custom = 自訂
size-native = 不限制
audio-on = 開
audio-off = 關

## Console.

console = 主控台
all-levels = 全部
follow = 自動捲動
copy = 複製
open-log-directory = 開啟日誌資料夾
search-logs = 搜尋日誌
console-empty = 沒有符合篩選條件的日誌。

## Status bar and Diagnostics.

tools-ready = 工具就緒
tools-missing = 缺少工具
background-tasks = 背景工作
version = 版本
adb-status = adb 狀態
adb-running = 執行中
backend = 後端
copy-report = 複製報告
restart-adb = 重新啟動 adb
diagnostics-hint = 複製報告可供問題回報；裝置無回應時再重新啟動 adb。

## Settings.

appearance = 外觀
appearance-system = 系統
appearance-light = 淺色
appearance-dark = 深色
language = 語言
tool-paths = 工具路徑
scrcpy-path = scrcpy 執行檔
adb-path = adb 執行檔
browse = 瀏覽
record-dir = 錄影資料夾
settings-hint = 修改會自動儲存到使用者資料夾下的 config.toml。
i18n-todo = 介面文案來自 locales/ 下的 Fluent 目錄。

## System integration (scheme §4.4).

system-integration = 系統整合
close-behavior = 關閉視窗時
close-behavior-quit = 結束 Scrcpy Desk
close-behavior-tray = 縮到系統匣
global-hotkey = 全域快速鍵
global-hotkey-hint = Ctrl+Alt+Shift+C 會將選取且執行中的鏡像視窗重新置中；若 C 被佔用則改用 K。
tray-show = 顯示 Scrcpy Desk
tray-stop-all = 停止所有工作階段
tray-quit = 結束

## Session modes and their options (scheme §6 Phase 3).

session-mode = 工作階段模式
mode-mirror = 鏡像
mode-camera = 相機
mode-virtual-display = 虛擬顯示器
mode-otg = OTG
camera-facing = 鏡頭方向
camera-size = 相機解析度
camera-id = 相機 ID
camera-id-hint = 預設相機
camera-high-speed = 高影格率擷取
facing-default = scrcpy 預設
facing-back = 後置
facing-front = 前置
facing-external = 外接
display-size = 顯示器尺寸
flex-display = 隨視窗縮放
start-app = 啟動應用程式
start-app-hint = 應用程式套件名稱、?前綴或 +套件名稱。留空時顯示虛擬顯示器內建的啟動器；關閉系統裝飾後，需啟動應用程式才會有畫面。
system-decorations = 系統裝飾
size-auto = 自動
otg-warning = 僅支援 USB。鍵盤與滑鼠直接連到手機，不會顯示畫面；錄影與唯讀在此模式下不適用。
camera-detected = 本機相機：
camera-none = 無法讀取相機清單，改用預設解析度。
flex-needs-control = 隨視窗縮放需要控制權限，請先關閉唯讀。
camera-torch = 手電筒
camera-zoom = 縮放
check-update = 檢查更新
update-available = 有新版本可用
update-up-to-date = 已是最新版本
update-unavailable = 無法檢查更新

## 工作階段啟動動作、無法啟動時的指引與操作回饋。

start-camera = 開啟相機
start-virtual-display = 建立虛擬顯示器
start-otg = 連接 OTG
mode-mirror-hint = 在視窗中顯示手機畫面並可控制。
mode-camera-hint = 把手機相機作為畫面來源。
mode-virtual-display-hint = 在手機上建立第二塊螢幕並鏡像。
status-action-authorize = 解鎖手機並允許 USB 偵錯。
status-action-reconnect = 重新插線後重新整理裝置清單。
retry = 重試
tools-missing-hint = 找不到 scrcpy 或 adb，請在設定中選擇工具路徑。
open-settings = 開啟設定
toast-command-copied = 已複製啟動命令
toast-report-copied = 已複製診斷報告
toast-screenshot-saved = 截圖已儲存
toast-screenshot-failed = 截圖失敗
toast-restarting = 正在以新設定重新啟動
open-folder = 開啟資料夾

## Labels added for the rail, empty state and form groups.

serial = 序號
picture = 畫面
audio-quality = 音質
recording = 錄製
next-start-hint = 修改將在下次啟動時生效；目前的工作階段會保留啟動時的設定。
view-logs = 查看日誌
clear-logs = 清除日誌
console-no-logs = 還沒有日誌。
toast-log-copied = 已複製日誌
toast-connecting = 正在連線
connect = 連線
disconnect = 中斷連線
forget-confirm = 忘記這個端點？
manual-connect = 手動連線
manual-connect-hint = 已配對的手機：填寫偵錯位址（IP:連接埠）。
connect-address = 偵錯位址
empty-step-usb-debug = 開啟開發者選項並啟用 USB 偵錯。
empty-step-authorize = 用 USB 連接手機，並在手機上允許偵錯。
empty-step-start = 在左側選擇裝置，然後開始鏡像。
start-info = 啟動說明
next-step = 下一步
no-matching-devices = 沒有符合的裝置
checking-update = 正在檢查更新…
update-not-configured = 這個版本沒有設定更新頻道。
update-fetch-failed = 連不上更新伺服器，請檢查網路後再試一次。
confirm-restart-adb = 確認重新啟動 ADB
close-stops-sessions = 關閉視窗會停止全部正在執行的工作階段。
recenter-failed = 無法將鏡像視窗置中
no-sessions-running = 沒有正在執行的工作階段
pair-busy-close-hint = 關閉這個對話框不會取消配對；配對結束後會提示結果。
record-dir-sync-hint = 這裡的修改也會同步到裝置頁的錄製路徑。
rediscover-tools = 重新偵測工具
downloading-tools = 正在下載工具
wireless-forgotten = 已忘記這個端點
recording-restarting = 正在重新啟動工作階段…
record-restarts-hint = 開始或停止錄製會重新啟動目前的工作階段。
record-needs-session = 先開始工作階段才能錄製。
record-otg-none = OTG 模式沒有畫面，無法錄製。
screenshot-needs-ready = 裝置未就緒，暫時無法截圖。
screenshot-needs-tools = 找不到 adb，無法截圖。
toast-recording-started = 已開始錄製，工作階段已重新啟動
toast-recording-stopped = 已停止錄製，工作階段已重新啟動
copy-session-command = 複製工作階段指令
restart-apply-hint = 會重新啟動目前的工作階段；錄製中的錄製會結束。
camera-advanced = 進階參數
dismiss = 忽略
reset-defaults = 還原預設值
confirm-reset-defaults = 確認還原預設值？
quit-confirm-title = 仍有工作階段在執行中
quit-confirm-stop = 停止並結束
toast-save-failed = 設定無法儲存
toast-adb-restarted = adb 服務已重新啟動
toast-adb-restart-failed = 重新啟動 adb 失敗
toast-recentered = 已將鏡像視窗置中
tool-paths-apply-hint = 手動輸入路徑後按 Enter 或點「重新偵測工具」生效。
settings-top-bar-hint = 外觀與語言在右上角。
undo = 復原
