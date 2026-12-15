# Scrcpy Desk UI copy: en-US, the source language.
# Ids are stable and kebab-case; keep this file in step with `Msg` in src/i18n.rs.

## Window chrome and routes.

app-name = Scrcpy Desk
add-device = Add device
settings = Settings
diagnostics = Diagnostics
devices = Devices
refresh-devices = Refresh devices
wireless = Wireless
pair-device = Pair over Wi-Fi
auto-reconnect = Auto-reconnect

## Wireless pairing and saved endpoints (scheme §3.4).

pair-dialog-title = Add device
pair-hint = On the phone: Wireless debugging → Pair device with pairing code.
pair-endpoint = Pairing address
pair-code = Pairing code
pair-code-hint = Six digits from the phone. The code stays in memory and is never saved.
pair = Pair
pair-cancel = Cancel
pair-close = Close
pair-busy = Pairing… keep the phone on that screen.
pair-prefill = Found on the network:
pair-result-paired = Paired.
pair-result-wrong-code = The code was rejected. Check the six digits and try again.
pair-result-unreachable = The phone could not be reached at that address.
pair-result-timed-out = Pairing timed out before the phone answered.
pair-result-awaiting-code = adb never received the code. Try pairing again.
pair-result-adb-unavailable = adb could not be started or its server is unusable.
pair-result-failed = adb refused the pairing request.
pair-result-unknown = adb printed an unrecognised result; check the console.
pair-action-enter-code-again = Open Wireless debugging and enter the current code.
pair-action-check-network = Check that both devices are on the same network.
pair-action-restart-adb = Restart the adb server, then pair again.
pair-action-retry = Try pairing again.
pair-action-open-logs = Open the console and check the full adb output.
pair-finding-port = Looking for the phone's debug port…
pair-no-port = Paired, but no debug port appeared. Enter the phone's IP:port and connect from the Wireless list.
wireless-connected = Connected
wireless-connecting = Connecting…
wireless-disconnected = Not connected
wireless-forget = Forget this device
wireless-empty = No saved endpoints yet.

## Device list and the empty state.

no-devices = No devices yet
no-devices-hint = Plug in a phone over USB, or pair one over Wi-Fi.
select-device = Select a device
select-device-hint = Pick a device on the left to see its session and launch settings.

## Device status.

status-running = Running
status-starting = Starting
status-stopping = Stopping
status-ready = Ready
status-unauthorized = Waiting for authorization
status-offline = Offline
status-failed = Failed

## Device page.

session = This session
session-config = Config
session-audio = Audio
session-behavior = Behavior
session-window = Mirror window
session-window-standalone = Standalone (scrcpy)
copy-command = Copy command
restart-apply = Restart and apply
stop = Stop
start = Start mirroring
record = Record
stop-recording = Stop recording
screenshot = Screenshot
more = More
launch-settings = Launch settings
preset = Preset
max-size = Resolution cap
frame-rate = Frame rate
bit-rate = Bitrate
codec = Codec
audio = Audio
keep-awake = Keep awake
turn-screen-off = Turn device screen off
read-only = Read-only
always-on-top = Always on top
fullscreen = Fullscreen
record-to = Record to
choose-path = Choose path
no-behavior-options = scrcpy defaults

## Preset, size and audio option labels.

preset-default = Default
preset-smooth = Smooth
preset-high-quality = High quality
preset-custom = Custom
size-native = No limit
audio-on = On
audio-off = Off

## Console.

console = Console
all-levels = All
follow = Auto-scroll
copy = Copy
open-log-directory = Open log folder
search-logs = Search logs
console-empty = No log lines match the filter.

## Status bar and Diagnostics.

tools-ready = Tools ready
tools-missing = Tools not found
background-tasks = Background tasks
version = Version
adb-status = adb status
adb-running = running
backend = Backend
copy-report = Copy report
restart-adb = Restart adb
diagnostics-hint = Copy the report for bug reports; restart adb only if devices stop responding.

## Settings.

appearance = Appearance
appearance-system = System
appearance-light = Light
appearance-dark = Dark
language = Language
tool-paths = Tool paths
scrcpy-path = scrcpy executable
adb-path = adb executable
browse = Browse
record-dir = Recording folder
settings-hint = Changes are saved automatically.
i18n-todo = UI copy comes from the Fluent catalogs under locales/.

## System integration (scheme §4.4).

system-integration = System integration
close-behavior = On close
close-behavior-quit = Quit Scrcpy Desk
close-behavior-tray = Keep in the tray
global-hotkey = Global shortcut
global-hotkey-hint = Ctrl+Alt+Shift+C recenters the selected running mirror window; K is used if C is taken.
tray-show = Show Scrcpy Desk
tray-stop-all = Stop all sessions
tray-quit = Quit

## Session modes and their options (scheme §6 Phase 3).

session-mode = Session mode
mode-mirror = Mirror
mode-camera = Camera
mode-virtual-display = Virtual display
mode-otg = OTG
camera-facing = Facing
camera-size = Camera size
camera-id = Camera ID
camera-id-hint = Default camera
camera-high-speed = High-speed capture
facing-default = scrcpy default
facing-back = Back
facing-front = Front
facing-external = External
display-size = Display size
flex-display = Resize with the window
start-app = Start app
start-app-hint = A package, ?prefix or +package. Empty shows the display's launcher; with system decorations off, nothing is drawn until an app starts.
system-decorations = System decorations
size-auto = Auto
otg-warning = USB only. The keyboard and mouse go straight to the phone and no picture is shown; recording and Read-only do not apply.
camera-detected = On this phone:
camera-none = The camera list could not be read; preset sizes are offered.
flex-needs-control = Resizing with the window needs control; turn Read-only off first.
camera-torch = Torch
camera-zoom = Zoom
check-update = Check for updates
update-available = New version available
update-up-to-date = You are on the latest version
update-unavailable = Update check is not available

## Session start actions, blocked-start guidance and feedback toasts.

start-camera = Start camera
start-virtual-display = Create virtual display
start-otg = Connect OTG
mode-mirror-hint = Shows the phone screen in a window you can control.
mode-camera-hint = Streams the phone camera instead of the screen.
mode-virtual-display-hint = Creates a second display on the phone and mirrors it.
status-action-authorize = Unlock the phone and allow USB debugging.
status-action-reconnect = Reconnect the cable, then refresh the device list.
retry = Retry
tools-missing-hint = scrcpy or adb was not found. Choose the tool paths in Settings.
open-settings = Open settings
toast-command-copied = Command copied
toast-report-copied = Report copied
toast-screenshot-saved = Screenshot saved
toast-screenshot-failed = Screenshot failed
toast-restarting = Restarting with the new settings
open-folder = Open folder

## Labels added for the rail, empty state and form groups.

serial = Serial
picture = Picture
audio-quality = Audio quality
recording = Recording
next-start-hint = Changes take effect on the next start. The current session keeps its settings.
view-logs = View logs
clear-logs = Clear logs
console-no-logs = No log lines yet.
toast-log-copied = Logs copied
toast-connecting = Connecting
connect = Connect
disconnect = Disconnect
forget-confirm = Forget this endpoint?
manual-connect = Manual connect
manual-connect-hint = For a phone that is already paired: enter its debug address (IP:port).
connect-address = Debug address
empty-step-usb-debug = Enable Developer options and USB debugging.
empty-step-authorize = Connect by USB and allow debugging on the phone.
empty-step-start = Pick the device on the left, then start mirroring.
start-info = Starting
next-step = Next step
checking-update = Checking for updates…
update-not-configured = Update checks are not configured for this build.
update-fetch-failed = Could not reach the update server. Check your connection and try again.
confirm-restart-adb = Confirm restarting ADB
close-stops-sessions = Closing the window stops every session that is running.
recenter-failed = Could not recenter the mirror window
no-sessions-running = No sessions are running
pair-busy-close-hint = Closing this dialog does not cancel pairing; the result will appear when it finishes.
record-dir-sync-hint = Changes here also update the recording path on the device page.
rediscover-tools = Re-detect tools
downloading-tools = Downloading tools
wireless-forgotten = Endpoint forgotten
recording-restarting = Restarting the session…
record-restarts-hint = Starting or stopping recording restarts the current session.
record-needs-session = Start a session before recording.
record-otg-none = OTG mode has no picture to record.
screenshot-needs-ready = The device is not ready, so a screenshot is not available yet.
screenshot-needs-tools = adb was not found, so a screenshot is not available.
toast-recording-started = Recording started; the session was restarted
toast-recording-stopped = Recording stopped; the session was restarted
copy-session-command = Copy session command
restart-apply-hint = Restarts the current session; a recording in progress ends.
camera-advanced = Advanced options
dismiss = Dismiss
reset-defaults = Reset to defaults
confirm-reset-defaults = Confirm reset?
quit-confirm-title = Sessions are still running
quit-confirm-stop = Stop and quit
toast-save-failed = Settings could not be saved
toast-adb-restarted = The adb server was restarted
toast-adb-restart-failed = Restarting adb failed
toast-recentered = The mirror window was recentered
tool-paths-apply-hint = A typed path applies when you press Enter or click Re-detect tools.
settings-top-bar-hint = Appearance and language are under Appearance & themes below.
undo = Undo
theme = Theme
theme-light = Light themes
theme-dark = Dark themes
theme-name-day = Day
theme-name-xuan = Xuan Paper
theme-name-sky = Sky
theme-name-paper = Paper
theme-name-vermilion = Vermilion
theme-name-mist = Mist
theme-name-veil-snow = Snow Veil
theme-name-veil-linen = Linen Veil
theme-name-night = Night Sail
theme-name-ridge = Distant Ridge
theme-name-ink = Ink
theme-name-ember = Ember
theme-name-midnight = Midnight
theme-name-dusk = Dusk
theme-name-veil-night = Night Veil
theme-name-veil-umber = Umber Veil
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close = Close window
theme-hint = Light and dark appearance each keep their own theme. Clicking the active appearance applies at once; the other slot is kept for when you switch appearance.
theme-saved-light = Saved; shown when the appearance is light
theme-saved-dark = Saved; shown when the appearance is dark
native-title-bar = Use the system title bar
native-title-bar-hint = Off draws the app's own title bar and window buttons. Takes effect after restarting Scrcpy Desk.
connect-title = Connect a phone
launch-settings-hint = These settings apply on the next launch; the defaults suit most people.
appearance-themes = Appearance & themes
change-theme = Change theme…
diagnostics-console = Diagnostics & console…
back = Back
done = Done
external-window-title = The phone screen opens in its own window
external-window-hint = scrcpy draws and controls the screen; this window starts and manages the session.
recenter-hint = Ctrl+Alt+Shift+C brings the mirror window to the front.
record-confirm-title = Restart the session to record?
record-confirm-body = Starting or stopping recording restarts the current session; the mirror is interrupted for about a second.
record-confirm-action = Restart and continue
keep-awake-hint = The phone stays awake while connected
turn-screen-off-hint = The phone screen turns off; the mirror keeps showing
read-only-hint = Watch only; the phone cannot be controlled from the PC
always-on-top-hint = Keep the mirror window above other windows
fullscreen-hint = Open the mirror window fullscreen
pair-needs-fields = Enter a valid pairing address and the 6-digit code first
connect-needs-address = Enter a debug address to connect
advanced-settings = Advanced settings…
manual-paths = Set paths manually…
recenter-window = Bring the mirror window to front
command-palette = Command palette
palette-placeholder = Type a command…
palette-empty = No matching commands
