# Scrcpy Desk UI copy: ko, translated from en-US.
# Ids are stable and kebab-case; keep this file in step with `Msg` in src/i18n.rs.

## Window chrome and routes.

app-name = Scrcpy Desk
add-device = 기기 추가
settings = 설정
diagnostics = 진단
devices = 기기
refresh-devices = 기기 새로 고침
search-devices = 기기 검색
wireless = 무선
pair-device = Wi-Fi 페어링
auto-reconnect = 자동 재연결

## Wireless pairing and saved endpoints (scheme §3.4).

pair-dialog-title = 기기 추가
pair-hint = 휴대폰에서 무선 디버깅 → 페어링 코드로 기기 페어링을 여세요.
pair-endpoint = 페어링 주소
pair-code = 페어링 코드
pair-code-hint = 휴대폰에 표시되는 6자리 숫자입니다. 코드는 메모리에만 남고 저장되지 않습니다.
pair = 페어링
pair-cancel = 취소
pair-close = 닫기
pair-busy = 페어링 중… 휴대폰을 해당 화면에 그대로 두세요.
pair-prefill = 네트워크에서 찾음:
pair-result-paired = 페어링되었습니다.
pair-result-wrong-code = 코드가 거부되었습니다. 6자리 숫자를 확인하고 다시 시도하세요.
pair-result-unreachable = 해당 주소에서 휴대폰에 연결할 수 없습니다.
pair-result-timed-out = 휴대폰이 응답하지 않아 페어링 시간이 초과되었습니다.
pair-result-awaiting-code = adb가 코드를 받지 못했습니다. 다시 페어링하세요.
pair-result-adb-unavailable = adb를 시작할 수 없거나 서버를 사용할 수 없습니다.
pair-result-failed = adb가 페어링 요청을 거부했습니다.
pair-result-unknown = adb가 알 수 없는 결과를 출력했습니다. 콘솔을 확인하세요.
pair-action-enter-code-again = 무선 디버깅을 다시 열고 현재 코드를 입력하세요.
pair-action-check-network = 휴대폰과 컴퓨터가 같은 네트워크에 연결되어 있는지 확인하세요.
pair-action-restart-adb = adb 서버를 다시 시작한 후 다시 페어링하세요.
pair-action-retry = 다시 페어링해 보세요.
pair-action-open-logs = 콘솔을 열어 adb 출력 전체를 확인하세요.
pair-finding-port = 휴대폰의 디버그 포트를 찾는 중…
pair-no-port = 페어링되었지만 디버그 포트가 나타나지 않았습니다. 휴대폰의 IP:포트를 입력하고 무선 목록에서 연결하세요.
wireless-connected = 연결됨
wireless-connecting = 연결 중…
wireless-disconnected = 연결 안 됨
wireless-forget = 이 기기 잊기
wireless-empty = 저장된 연결 지점이 없습니다.

## Device list and the empty state.

no-devices = 기기가 없습니다
no-devices-hint = USB로 휴대폰을 연결하거나 Wi-Fi로 페어링하세요.
select-device = 기기 선택
select-device-hint = 왼쪽에서 기기를 선택하면 세션과 실행 설정을 볼 수 있습니다.

## Device status.

status-running = 실행 중
status-starting = 시작 중
status-stopping = 중지 중
status-ready = 준비됨
status-unauthorized = 승인 대기 중
status-offline = 오프라인
status-failed = 실패

## Device page.

session = 이 세션
session-config = 구성
session-audio = 오디오
session-behavior = 동작
session-window = 미러 창
session-window-standalone = 독립 창(scrcpy)
copy-command = 명령 복사
restart-apply = 다시 시작하고 적용
stop = 중지
start = 미러링 시작
record = 녹화
stop-recording = 녹화 중지
screenshot = 스크린샷
more = 더 보기
launch-settings = 실행 설정
preset = 프리셋
max-size = 해상도 제한
frame-rate = 프레임 속도
bit-rate = 비트레이트
codec = 코덱
audio = 오디오
keep-awake = 화면 켜 두기
turn-screen-off = 기기 화면 끄기
read-only = 읽기 전용
always-on-top = 항상 위에 표시
fullscreen = 전체 화면
record-to = 녹화 위치
choose-path = 경로 선택
no-behavior-options = scrcpy 기본값

## Preset, size and audio option labels.

preset-default = 기본
preset-smooth = 부드럽게
preset-high-quality = 고화질 우선
preset-custom = 사용자 지정
size-native = 제한 없음
audio-on = 켬
audio-off = 끔

## Console.

console = 콘솔
all-levels = 전체
follow = 자동 스크롤
copy = 복사
open-log-directory = 로그 폴더 열기
search-logs = 로그 검색
console-empty = 필터와 일치하는 로그가 없습니다.

## Status bar and Diagnostics.

tools-ready = 도구 준비됨
tools-missing = 도구를 찾을 수 없음
background-tasks = 백그라운드 작업
version = 버전
adb-status = adb 상태
adb-running = 실행 중
backend = 백엔드
copy-report = 보고서 복사
restart-adb = adb 다시 시작
diagnostics-hint = 버그 리포트에는 보고서를 복사하세요. 기기가 응답하지 않을 때만 adb를 다시 시작하세요.

## Settings.

appearance = 모양
appearance-system = 시스템
appearance-light = 밝게
appearance-dark = 어둡게
language = 언어
tool-paths = 도구 경로
scrcpy-path = scrcpy 실행 파일
adb-path = adb 실행 파일
browse = 찾아보기
record-dir = 녹화 폴더
settings-hint = 변경 사항은 사용자 데이터 폴더의 config.toml에 자동으로 저장됩니다.
i18n-todo = UI 문구는 locales/ 아래의 Fluent 카탈로그에서 가져옵니다.

## System integration (scheme §4.4).

system-integration = 시스템 통합
close-behavior = 닫을 때
close-behavior-quit = Scrcpy Desk 종료
close-behavior-tray = 트레이에 보관
global-hotkey = 전역 단축키
global-hotkey-hint = Ctrl+Alt+Shift+C는 선택된 실행 중인 미러 창을 다시 가운데로 옮깁니다. C가 사용 중이면 K를 사용합니다.
tray-show = Scrcpy Desk 표시
tray-stop-all = 모든 세션 중지
tray-quit = 종료

## Session modes and their options (scheme §6 Phase 3).

session-mode = 세션 모드
mode-mirror = 미러
mode-camera = 카메라
mode-virtual-display = 가상 디스플레이
mode-otg = OTG
camera-facing = 방향
camera-size = 카메라 해상도
camera-id = 카메라 ID
camera-id-hint = 기본 카메라
camera-high-speed = 고속 촬영
facing-default = scrcpy 기본값
facing-back = 후면
facing-front = 전면
facing-external = 외부
display-size = 디스플레이 크기
flex-display = 창 크기에 맞춰 조정
start-app = 앱 실행
start-app-hint = 패키지 이름, ?접두사 또는 +패키지 이름입니다. 비워 두면 디스플레이의 런처가 표시됩니다. 시스템 장식을 끄면 앱을 실행할 때까지 아무것도 표시되지 않습니다.
system-decorations = 시스템 장식
size-auto = 자동
otg-warning = USB 전용입니다. 키보드와 마우스가 휴대폰으로 직접 전달되며 화면은 표시되지 않습니다. 녹화와 읽기 전용은 적용되지 않습니다.
camera-detected = 이 휴대폰의 카메라:
camera-none = 카메라 목록을 읽을 수 없어 프리셋 크기를 사용합니다.
flex-needs-control = 창 크기에 맞춰 조정하려면 제어 권한이 필요합니다. 먼저 읽기 전용을 끄세요.
camera-torch = 손전등
camera-zoom = 줌
check-update = 업데이트 확인
update-available = 새 버전 사용 가능
update-up-to-date = 최신 버전입니다
update-unavailable = 업데이트를 확인할 수 없음

## 세션 시작 동작, 시작할 수 없을 때의 안내와 작업 피드백.

start-camera = 카메라 시작
start-virtual-display = 가상 디스플레이 만들기
start-otg = OTG 연결
mode-mirror-hint = 휴대폰 화면을 창에 표시하고 조작합니다.
mode-camera-hint = 화면 대신 휴대폰 카메라를 스트리밍합니다.
mode-virtual-display-hint = 휴대폰에 두 번째 디스플레이를 만들어 미러링합니다.
status-action-authorize = 휴대폰 잠금을 해제하고 USB 디버깅을 허용하세요.
status-action-reconnect = 케이블을 다시 연결한 뒤 기기 목록을 새로 고치세요.
retry = 다시 시도
tools-missing-hint = scrcpy 또는 adb를 찾을 수 없습니다. 설정에서 도구 경로를 선택하세요.
open-settings = 설정 열기
toast-command-copied = 명령을 복사했습니다
toast-report-copied = 보고서를 복사했습니다
toast-screenshot-saved = 스크린샷을 저장했습니다
toast-screenshot-failed = 스크린샷에 실패했습니다
toast-restarting = 새 설정으로 다시 시작합니다
open-folder = 폴더 열기

## Labels added for the rail, empty state and form groups.

serial = 일련번호
picture = 화면
audio-quality = 음질
recording = 녹화
next-start-hint = 변경 사항은 다음 시작 때 적용됩니다. 현재 세션은 시작할 때의 설정을 유지합니다.
view-logs = 로그 보기
clear-logs = ログ 지우기
console-no-logs = 아직 로그가 없습니다.
toast-log-copied = 로그를 복사했습니다
toast-connecting = 연결 중
connect = 연결
disconnect = 연결 끊기
forget-confirm = 이 연결 지점을 잊을까요?
manual-connect = 수동 연결
manual-connect-hint = 이미 페어링된 휴대폰: 디버그 주소(IP:포트)를 입력하세요.
connect-address = 디버그 주소
empty-step-usb-debug = 개발자 옵션에서 USB 디버깅을 켜세요.
empty-step-authorize = USB로 연결하고 휴대폰에서 디버깅을 허용하세요.
empty-step-start = 왼쪽에서 기기를 선택한 뒤 미러링을 시작하세요.
start-info = 시작 안내
next-step = 다음 단계
no-matching-devices = 일치하는 기기가 없습니다
checking-update = 업데이트 확인 중…
update-not-configured = 이 빌드에는 업데이트 채널이 설정되지 않았습니다.
update-fetch-failed = 업데이트 서버에 연결할 수 없습니다. 연결을 확인한 뒤 다시 시도하세요.
confirm-restart-adb = ADB 재시작 확인
close-stops-sessions = 창을 닫으면 실행 중인 세션이 모두 중지됩니다.
recenter-failed = 미러 창을 중앙으로 되돌리지 못했습니다
no-sessions-running = 실행 중인 세션이 없습니다
pair-busy-close-hint = 이 대화 상자를 닫아도 페어링이 취소되지 않으며, 완료되면 결과가 표시됩니다.
record-dir-sync-hint = 여기서 변경하면 기기 페이지의 녹화 경로에도 반영됩니다.
rediscover-tools = 도구 다시 검색
downloading-tools = 도구 다운로드 중
wireless-forgotten = 연결 지점을 잊었습니다
recording-restarting = 세션을 다시 시작하는 중…
record-restarts-hint = 녹화를 시작하거나 중지하면 현재 세션이 다시 시작됩니다.
record-needs-session = 녹화하려면 먼저 세션을 시작하세요.
record-otg-none = OTG 모드에는 녹화할 화면이 없습니다.
screenshot-needs-ready = 기기가 준비되지 않아 아직 스크린샷을 찍을 수 없습니다.
screenshot-needs-tools = adb를 찾을 수 없어 스크린샷을 찍을 수 없습니다.
toast-recording-started = 녹화를 시작했습니다(세션 다시 시작됨)
toast-recording-stopped = 녹화를 중지했습니다(세션 다시 시작됨)
copy-session-command = 세션 명령 복사
restart-apply-hint = 현재 세션을 다시 시작합니다. 녹화 중이면 녹화가 종료됩니다.
camera-advanced = 고급 옵션
dismiss = 닫기
reset-defaults = 기본값으로 재설정
confirm-reset-defaults = 기본값으로 재설정할까요?
quit-confirm-title = 세션이 아직 실행 중입니다
quit-confirm-stop = 중지하고 종료
toast-save-failed = 설정을 저장할 수 없습니다
toast-adb-restarted = adb 서버를 다시 시작했습니다
toast-adb-restart-failed = adb 다시 시작에 실패했습니다
toast-recentered = 미러 창을 가운데로 옮겼습니다
tool-paths-apply-hint = 입력한 경로는 Enter 키를 누르거나 '도구 다시 검색'을 눌러야 적용됩니다.
settings-top-bar-hint = 모양과 언어는 오른쪽 위에 있습니다.
undo = 실행 취소
