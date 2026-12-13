# Scrcpy Desk UI copy: ja, translated from en-US.
# Ids are stable and kebab-case; keep this file in step with `Msg` in src/i18n.rs.

## Window chrome and routes.

app-name = Scrcpy Desk
add-device = デバイスを追加
settings = 設定
diagnostics = 診断
devices = デバイス
refresh-devices = デバイスを更新
search-devices = デバイスを検索
wireless = ワイヤレス
pair-device = Wi-Fi でペア設定
auto-reconnect = 自動再接続

## Wireless pairing and saved endpoints (scheme §3.4).

pair-dialog-title = デバイスを追加
pair-hint = スマートフォンで「ワイヤレス デバッグ」→「ペア設定コードによるデバイスのペア設定」を開きます。
pair-endpoint = ペア設定アドレス
pair-code = ペア設定コード
pair-code-hint = スマートフォンに表示される 6 桁の数字。コードはメモリ内だけに保持され、保存されません。
pair = ペア設定
pair-cancel = キャンセル
pair-close = 閉じる
pair-busy = ペア設定中…スマートフォンはその画面のままにしてください。
pair-prefill = ネットワークで検出:
pair-result-paired = ペア設定が完了しました。
pair-result-wrong-code = コードが拒否されました。6 桁の数字を確認して、もう一度お試しください。
pair-result-unreachable = そのアドレスのスマートフォンに接続できませんでした。
pair-result-timed-out = スマートフォンが応答しないまま、ペア設定がタイムアウトしました。
pair-result-awaiting-code = adb がコードを受信できませんでした。もう一度ペア設定してください。
pair-result-adb-unavailable = adb を起動できないか、そのサーバーが使用できません。
pair-result-failed = adb がペア設定要求を拒否しました。
pair-result-unknown = adb が認識できない結果を出力しました。コンソールを確認してください。
pair-action-enter-code-again = ワイヤレス デバッグを開き直し、現在のコードを入力してください。
pair-action-check-network = スマートフォンと PC が同じネットワークに接続されているか確認してください。
pair-action-restart-adb = adb サーバーを再起動してから、もう一度ペア設定してください。
pair-action-retry = もう一度ペア設定してください。
pair-action-open-logs = コンソールを開いて adb の出力全体を確認してください。
pair-finding-port = スマートフォンのデバッグポートを探しています…
pair-no-port = ペア設定は完了しましたが、デバッグポートが見つかりません。スマートフォンの IP:ポートを入力し、ワイヤレスの一覧から接続してください。
wireless-connected = 接続済み
wireless-connecting = 接続中…
wireless-disconnected = 未接続
wireless-forget = このデバイスを削除
wireless-empty = 保存された接続先はまだありません。

## Device list and the empty state.

no-devices = デバイスがありません
no-devices-hint = USB でスマートフォンを接続するか、Wi-Fi でペア設定してください。
select-device = デバイスを選択
select-device-hint = 左側でデバイスを選ぶと、セッションと起動設定を確認できます。

## Device status.

status-running = 実行中
status-starting = 起動中
status-stopping = 停止中
status-ready = 準備完了
status-unauthorized = 承認待ち
status-offline = オフライン
status-failed = 失敗

## Device page.

session = このセッション
session-config = 構成
session-audio = オーディオ
session-behavior = 動作
session-window = ミラーウィンドウ
session-window-standalone = 単独ウィンドウ (scrcpy)
copy-command = コマンドをコピー
restart-apply = 再起動して適用
stop = 停止
start = ミラーリングを開始
record = 録画
stop-recording = 録画を停止
screenshot = スクリーンショット
more = その他
launch-settings = 起動設定
preset = プリセット
max-size = 解像度の上限
frame-rate = フレームレート
bit-rate = ビットレート
codec = コーデック
audio = 音声
keep-awake = スリープさせない
turn-screen-off = デバイスの画面をオフ
read-only = 読み取り専用
always-on-top = 常に最前面
fullscreen = 全画面
record-to = 録画先
choose-path = パスを選択
no-behavior-options = scrcpy の既定値

## Preset, size and audio option labels.

preset-default = 既定
preset-smooth = なめらか
preset-high-quality = 高画質優先
preset-custom = カスタム
size-native = 制限なし
audio-on = オン
audio-off = オフ

## Console.

console = コンソール
all-levels = すべて
follow = 自動スクロール
copy = コピー
open-log-directory = ログフォルダーを開く
search-logs = ログを検索
console-empty = フィルターに一致するログはありません。

## Status bar and Diagnostics.

tools-ready = ツール準備完了
tools-missing = ツールが見つかりません
background-tasks = バックグラウンドタスク
version = バージョン
adb-status = adb の状態
adb-running = 実行中
backend = バックエンド
copy-report = レポートをコピー
restart-adb = adb を再起動
diagnostics-hint = バグ報告にはレポートをコピーしてください。デバイスが応答しない場合のみ adb を再起動してください。

## Settings.

appearance = 外観
appearance-system = システム
appearance-light = ライト
appearance-dark = ダーク
language = 言語
tool-paths = ツールのパス
scrcpy-path = scrcpy の実行ファイル
adb-path = adb の実行ファイル
browse = 参照
record-dir = 録画フォルダー
settings-hint = 変更はユーザーデータフォルダーの config.toml に自動保存されます。
i18n-todo = UI の文言は locales/ 配下の Fluent カタログから読み込まれます。

## System integration (scheme §4.4).

system-integration = システム連携
close-behavior = 閉じるとき
close-behavior-quit = Scrcpy Desk を終了
close-behavior-tray = トレイに格納
global-hotkey = グローバルショートカット
global-hotkey-hint = Ctrl+Alt+Shift+C で、選択中で実行中のミラーウィンドウを中央に戻します。C が使用中の場合は K を使います。
tray-show = Scrcpy Desk を表示
tray-stop-all = すべてのセッションを停止
tray-quit = 終了

## Session modes and their options (scheme §6 Phase 3).

session-mode = セッションモード
mode-mirror = ミラー
mode-camera = カメラ
mode-virtual-display = 仮想ディスプレイ
mode-otg = OTG
camera-facing = 向き
camera-size = カメラの解像度
camera-id = カメラ ID
camera-id-hint = 既定のカメラ
camera-high-speed = 高フレームレート撮影
facing-default = scrcpy の既定
facing-back = 背面
facing-front = 前面
facing-external = 外部
display-size = ディスプレイのサイズ
flex-display = ウィンドウに合わせてサイズ変更
start-app = アプリを起動
start-app-hint = パッケージ名、?接頭辞、または +パッケージ名。空欄の場合はディスプレイのランチャーを表示します。システム装飾をオフにすると、アプリが起動するまで何も表示されません。
system-decorations = システム装飾
size-auto = 自動
otg-warning = USB のみ対応です。キーボードとマウスはスマートフォンに直接送られ、画面は表示されません。録画と読み取り専用は適用されません。
camera-detected = このスマートフォンのカメラ:
camera-none = カメラ一覧を読み取れませんでした。プリセットのサイズを使用します。
flex-needs-control = ウィンドウに合わせたサイズ変更には操作権限が必要です。先に読み取り専用をオフにしてください。
camera-torch = トーチ
camera-zoom = ズーム
check-update = アップデートを確認
update-available = 新しいバージョンがあります
update-up-to-date = 最新バージョンです
update-unavailable = アップデートを確認できません

## セッション開始アクション、開始できない場合の案内、操作フィードバック。

start-camera = カメラを開始
start-virtual-display = 仮想ディスプレイを作成
start-otg = OTG を接続
mode-mirror-hint = スマートフォンの画面をウィンドウに表示し、操作できます。
mode-camera-hint = 画面ではなくスマートフォンのカメラを配信します。
mode-virtual-display-hint = スマートフォンに 2 つ目のディスプレイを作成してミラーリングします。
status-action-authorize = スマートフォンのロックを解除し、USB デバッグを許可してください。
status-action-reconnect = ケーブルを接続し直してから、デバイス一覧を更新してください。
retry = 再試行
tools-missing-hint = scrcpy または adb が見つかりません。設定でツールのパスを選択してください。
open-settings = 設定を開く
toast-command-copied = コマンドをコピーしました
toast-report-copied = レポートをコピーしました
toast-screenshot-saved = スクリーンショットを保存しました
toast-screenshot-failed = スクリーンショットに失敗しました
toast-restarting = 新しい設定で再起動しています
open-folder = フォルダーを開く

## Labels added for the rail, empty state and form groups.

serial = シリアル番号
picture = 映像
audio-quality = 音質
recording = 録画
next-start-hint = 変更は次回の開始時に反映されます。現在のセッションは開始時の設定を維持します。
view-logs = ログを見る
clear-logs = ログを消去
console-no-logs = ログはまだありません。
toast-log-copied = ログをコピーしました
toast-connecting = 接続中
connect = 接続
disconnect = 切断
forget-confirm = この接続先を忘れますか？
manual-connect = 手動接続
manual-connect-hint = すでにペア設定済みのスマートフォン: デバッグアドレス (IP:ポート) を入力します。
connect-address = デバッグアドレス
empty-step-usb-debug = 開発者向けオプションを開き、USB デバッグを有効にします。
empty-step-authorize = USB で接続し、スマートフォンでデバッグを許可します。
empty-step-start = 左側でデバイスを選び、ミラーリングを開始します。
start-info = 開始について
next-step = 次の手順
no-matching-devices = 一致するデバイスがありません
checking-update = 更新を確認中…
update-not-configured = このビルドでは更新チャンネルが設定されていません。
update-fetch-failed = 更新サーバーに接続できません。接続を確認して再試行してください。
confirm-restart-adb = ADB の再起動を確認
close-stops-sessions = ウィンドウを閉じると、実行中のセッションがすべて停止します。
recenter-failed = ミラーウィンドウを中央に戻せませんでした
no-sessions-running = 実行中のセッションはありません
pair-busy-close-hint = このダイアログを閉じてもペアリングはキャンセルされません。結果は完了時に表示されます。
record-dir-sync-hint = ここでの変更はデバイスページの録画パスにも反映されます。
rediscover-tools = ツールを再検出
downloading-tools = ツールをダウンロード中
wireless-forgotten = 接続先を忘れました
recording-restarting = セッションを再起動中…
record-restarts-hint = 録画の開始・停止は現在のセッションを再起動します。
record-needs-session = 録画するには先にセッションを開始してください。
record-otg-none = OTG モードには録画する画面がありません。
screenshot-needs-ready = デバイスの準備ができていないため、まだスクリーンショットを撮れません。
screenshot-needs-tools = adb が見つからないため、スクリーンショットを撮れません。
toast-recording-started = 録画を開始しました（セッションは再起動済み）
toast-recording-stopped = 録画を停止しました（セッションは再起動済み）
copy-session-command = セッションのコマンドをコピー
restart-apply-hint = 現在のセッションを再起動します。録画中は録画が終了します。
camera-advanced = 詳細オプション
dismiss = 閉じる
reset-defaults = 既定値に戻す
confirm-reset-defaults = 既定値に戻しますか？
quit-confirm-title = セッションが実行中です
quit-confirm-stop = 停止して終了
toast-save-failed = 設定を保存できませんでした
toast-adb-restarted = adb サーバーを再起動しました
toast-adb-restart-failed = adb の再起動に失敗しました
toast-recentered = ミラーウィンドウを中央に戻しました
tool-paths-apply-hint = 入力したパスは Enter キーまたは「ツールを再検出」で反映されます。
settings-top-bar-hint = 外観と言語は右上にあります。
undo = 元に戻す
