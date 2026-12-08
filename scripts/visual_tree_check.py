#!/usr/bin/env python3
"""Structural regression check for the rune-kit ScrcpyGUI shell.

Renders deterministic scenes and asserts the flat shell geometry, the launch
panel, the session panel, the collapsed console and the drawer states from
Rune's `--tree` JSON.

Usage:
  python scripts/visual_tree_check.py                 # all fixture scenes
  python scripts/visual_tree_check.py compare-dark   # one scene (CI/legacy form)
  python scripts/visual_tree_check.py --list         # list available scenes
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOL = 0.5

SCENES = [
    "compare-dark",
    "compare-light",
    "compare-camera",
    "compare-desktop",
    "compare-en",
    "compare-empty",
    "compare-ar",
    "compare-running",
    "compare-blocked",
    "compare-multi",
]

# Regenerated from --tree after the session-panel redesign. See
# docs/ui-ux-audit.md.
BASE_RECTS = {
    "topbar": [0, 0, 1200, 48],
    "rail": [0, 48, 264, 842],
    "main": [265, 48, 935, 842],
    "mode-row": [297, 148, 587, 34],
    "settings-card": [297, 214, 587, 401],
    "advanced-toggle": [317, 555, 547, 40],
    "session-panel": [908, 80, 260, 188],
    "session-cta": [924, 188, 228, 36],
    "console": [265, 849, 935, 41],
    "open-settings": [1030, 11.5, 24, 24],
    "mode-mirror": [299, 150, 193, 30],
    "mode-camera": [494, 150, 193, 30],
    "mode-desktop": [689, 150, 193, 30],
}

SCENE_START = {
    "compare-camera": ("启动摄像头", "Start camera"),
    "compare-desktop": ("打开虚拟桌面", "Open virtual display"),
}

COMMON_TEXTS_ZH = (
    "ScrcpyGUI",
    "设备",
    "启动配置",
    "输入与音频",
    "更多会话选项",
    "日志",
    "新建会话",
    "本次会话",
)

COMMON_TEXTS_EN = (
    "ScrcpyGUI",
    "Devices",
    "Launch settings",
    "Input & audio",
    "More session options",
    "Log",
    "New session",
    "This session",
)

CARD_SUB_ZH = {
    "compare-camera": "摄像头设备、画面与音频控制。",
    "compare-desktop": "虚拟显示器尺寸与画面控制。",
}
CARD_SUB_EN = {
    "compare-camera": "Camera, video and audio controls.",
    "compare-desktop": "Virtual display size and video controls.",
}
CARD_SUB_MIRROR_ZH = "画面、编码与输入控制。"
CARD_SUB_MIRROR_EN = "Display, video and input controls."
MODE_NOTE_ZH = "会话参数改动将在下次启动时生效。"
MODE_NOTE_EN = "Session settings apply the next time you start a session."

RAW_KEY_PREFIXES = (
    "header.",
    "sidebar.",
    "controlPanel.",
    "sessionBehavior.",
    "logPanel.",
    "onboarding.",
    "footer.",
    "alerts.",
    "logs.",
    "common.",
    "shortcuts.",
    "device.",
    "advanced.",
    "settings.",
    "errorBoundary.",
)


def render(scene: str, script: list[dict] | None = None, size: str | None = None) -> dict:
    with tempfile.TemporaryDirectory() as tmp:
        tree = Path(tmp) / "tree.json"
        argv = [
            "cargo",
            "run",
            "-q",
            "-p",
            "scrcpy-gui",
            "--",
            "--scene",
            scene,
            "--tree",
            str(tree),
        ]
        if size:
            argv += ["--size", size]
        if script:
            script_path = Path(tmp) / "script.json"
            script_path.write_text(json.dumps(script), encoding="utf-8")
            argv += ["--script", str(script_path), "--at", "mark:state"]
        proc = subprocess.run(
            argv,
            cwd=ROOT,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        if proc.returncode != 0:
            print("FAILED to render scene:", proc.stderr[-2000:], file=sys.stderr)
            raise SystemExit(2)
        return json.loads(tree.read_text(encoding="utf-8"))


def state_script(key: str) -> list[dict]:
    return [
        {"t": 0.02, "focus": True},
        {"t": 0.1, "type": "tap", "key": key},
        {"t": 0.7, "type": "mark", "name": "state"},
    ]


def advanced_script(group: str) -> list[dict]:
    """Open the advanced list, then one group inside it."""
    return [
        {"t": 0.02, "focus": True},
        {"t": 0.1, "type": "tap", "key": "advanced-toggle"},
        {"t": 0.35, "type": "tap", "key": f"advanced-group-{group}"},
        {"t": 0.9, "type": "mark", "name": "state"},
    ]


def recording_script() -> list[dict]:
    """Open the recording group, then turn recording on."""
    return [
        {"t": 0.02, "focus": True},
        {"t": 0.1, "type": "tap", "key": "advanced-toggle"},
        {"t": 0.35, "type": "tap", "key": "advanced-group-window"},
        {"t": 0.55, "type": "tap", "key": "switch-录制画面"},
        {"t": 1.0, "type": "mark", "name": "state"},
    ]


def escape_script() -> list[dict]:
    """Open the settings drawer, then press Escape and capture the result."""
    return [
        {"t": 0.02, "focus": True},
        {"t": 0.1, "type": "tap", "key": "open-settings"},
        {"t": 0.4, "type": "key", "name": "Escape"},
        {"t": 0.8, "type": "mark", "name": "state"},
    ]


def check_scene(scene: str) -> tuple[int, list[str]]:
    tree = render(scene)
    english = scene == "compare-en"
    arabic = scene == "compare-ar"

    elements = tree.get("elements", [])
    by_key = {}
    for el in elements:
        key = el.get("key")
        if key and key not in by_key:
            by_key[key] = el

    failures: list[str] = []
    checked = 0

    def check(name: str, actual, expected) -> None:
        nonlocal checked
        checked += 1
        if actual != expected:
            failures.append(f"{name}: expected {expected!r}, got {actual!r}")

    def check_rect(key: str, expected: list[float]) -> None:
        el = by_key.get(key)
        if el is None:
            failures.append(f"missing element: {key}")
            return
        actual = el.get("rect")
        if actual is None or len(actual) != 4:
            failures.append(f"{key}: no rect")
            return
        for i, (a, e) in enumerate(zip(actual, expected)):
            check(f"{key}.rect[{i}]", abs(float(a) - float(e)) <= TOL, True)

    texts = [e.get("text") for e in elements if isinstance(e.get("text"), str)]
    labels = [e.get("label") for e in elements if isinstance(e.get("label"), str)]
    all_text = texts + labels

    if arabic:
        # compare-ar is an RTL locale scene. Its copy is Arabic and its geometry
        # may mirror, so the zh/en baselines do not apply: check safety only.
        check("viewport", tree.get("viewport"), [1200.0, 890.0])
        check("tree warnings", tree.get("warnings"), [])
        vw, vh = tree.get("viewport", [0.0, 0.0])
        offscreen = [
            e.get("key")
            for e in elements
            if (rect := e.get("rect"))
            and len(rect) == 4
            and (
                rect[0] < -1
                or rect[1] < -1
                or rect[0] + rect[2] > vw + 1
                or rect[1] + rect[3] > vh + 1
            )
        ]
        check("no offscreen elements", offscreen, [])
        leaked_ar = [
            text
            for text in all_text
            if text == "?" or text.startswith(RAW_KEY_PREFIXES)
        ]
        check("no untranslated/raw-key text", leaked_ar, [])
        unlabeled = [
            e.get("key")
            for e in elements
            if e.get("role") == "button" and not e.get("label") and not e.get("text")
        ]
        check("no unlabeled buttons", unlabeled, [])
        check("element count", len(elements) > 100, True)
        return checked, failures

    check("viewport", tree.get("viewport"), [1200.0, 890.0])
    check("tree warnings", tree.get("warnings"), [])

    def check_geom(key: str, x=None, y=None, w=None, h=None) -> None:
        el = by_key.get(key)
        if el is None:
            failures.append(f"missing element: {key}")
            return
        rect = el.get("rect")
        if rect is None or len(rect) != 4:
            failures.append(f"{key}: no rect")
            return
        for label, actual, expected in (
            ("x", rect[0], x),
            ("y", rect[1], y),
            ("w", rect[2], w),
            ("h", rect[3], h),
        ):
            if expected is not None:
                check(f"{key}.{label}", abs(float(actual) - float(expected)) <= TOL, True)

    for key in ("topbar", "rail", "main", "console", "open-settings"):
        check_rect(key, BASE_RECTS[key])

    if scene != "compare-empty":
        for key in ("mode-row", "mode-mirror", "mode-camera", "mode-desktop"):
            check_rect(key, BASE_RECTS[key])

        # The card and session panel are content-sized; only the mirror scenes keep
        # exact heights. Every other mode still has to share the same columns.
        check_geom("settings-card", x=297, y=214, w=587)
        check_geom("advanced-toggle", x=317, w=547, h=40)
        if scene in ("compare-dark", "compare-light", "compare-en"):
            check_geom("settings-card", h=401)
            check_geom("advanced-toggle", y=555)
            check_geom("session-panel", x=908, y=80, w=260, h=188)
            check_geom("session-cta", x=924, y=188, w=228, h=36)
        else:
            check_geom("session-panel", x=908, y=80, w=260)

        common = list(COMMON_TEXTS_EN if english else COMMON_TEXTS_ZH)
        if scene in ("compare-running", "compare-multi"):
            # A live session retitles the launch column as the next launch.
            common = [
                ("Next launch" if english else "下次启动配置")
                if t in ("新建会话", "New session")
                else t
                for t in common
            ]
        card_sub = (CARD_SUB_EN if english else CARD_SUB_ZH).get(
            scene, CARD_SUB_MIRROR_EN if english else CARD_SUB_MIRROR_ZH
        )
        # The mode tab no longer repeats a description line.
        check("no mode description", card_sub in texts, False)
        for expected in common:
            check(f"text[{expected}]", expected in texts, True)

        advanced = by_key.get("advanced-toggle")
        if advanced is None:
            failures.append("missing advanced-toggle")
        else:
            expected = "More session options" if english else "更多会话选项"
            check("advanced-toggle.label", advanced.get("label"), expected)
            check("advanced-toggle.collapsed", advanced.get("expanded"), False)

    mode_note = MODE_NOTE_EN if english else MODE_NOTE_ZH
    check("session-settings hint is not stale", mode_note in texts, False)

    if scene != "compare-empty":
        for expected in ("PJA110", "USB", "Recent Devices" if english else "最近设备"):
            check(f"connected text[{expected}]", expected in texts, True)

    if scene == "compare-empty":
        for expected in (
            ("Connect a device", "No devices detected")
            if english
            else ("连接设备", "未检测到设备")
        ):
            check(f"empty text[{expected}]", expected in texts, True)
        check("empty connect CTA", "device-connect" in by_key, True)
        check("empty rail row", "no-devices" in by_key, True)
        check("first-run guide: one sentence + one button", "guide-action" in by_key, True)
        check("empty scene has no history", "192.168.1.42:5555" in texts, False)
        check("empty scene hides the session panel", "session-panel" in by_key, False)
    else:
        check("session panel", "session-panel" in by_key, True)
        check("device menu trigger", "device-menu-trigger" in by_key, True)
        check("history row", "192.168.1.42:5555" in texts, True)

    if scene in ("compare-running", "compare-multi"):
        check("running section", "running-section" in by_key, True)
        check("running row", "running-706fc5a1" in by_key, True)
        check("stop-all action", "stop-all" in by_key, True)
        check("running section text", "运行中" in texts, True)
        session_count = 2 if scene == "compare-multi" else 1
        stop_tree = render(scene, state_script("stop-all"))
        stop_by_key = {
            el.get("key"): el
            for el in stop_tree.get("elements", [])
            if el.get("key")
        }
        stop_texts = [
            el.get("text")
            for el in stop_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check("stop-all confirmation", "stop-all-confirm" in stop_by_key, True)
        check(
            "stop-all count in body",
            any(str(session_count) in text for text in stop_texts),
            True,
        )
    if scene == "compare-multi":
        check("second running row", "running-10.0.0.8:5555" in by_key, True)
        check("second device name", "Pixel 7" in texts, True)
        selected = render(
            scene,
            [
                {"t": 0.02, "focus": True},
                {"t": 0.1, "type": "tap", "key": "running-10.0.0.8:5555"},
                {"t": 0.8, "type": "mark", "name": "state"},
            ],
        )
        # The launched parameters now live in the device row's tooltip.
        selected_texts = [
            value
            for el in selected.get("elements", [])
            for value in el.values()
            if isinstance(value, str)
        ]
        check(
            "running session keeps its launched mode",
            any("自动选择 · 16:9" in text for text in selected_texts),
            True,
        )

    cta = by_key.get("session-cta")
    if scene == "compare-empty":
        check("empty scene has no session CTA", cta is None, True)
    elif cta is None:
        failures.append("missing session-cta")
    else:
        check("session-cta.role", cta.get("role"), "button")
        if scene in ("compare-running", "compare-multi"):
            expected = "Stop mirroring" if english else "停止镜像"
        elif scene == "compare-blocked":
            expected = "Install Core" if english else "安装核心"
        else:
            zh_start, en_start = SCENE_START.get(scene, ("开始镜像", "Start mirroring"))
            expected = en_start if english else zh_start
        check("session-cta.label", cta.get("label"), expected)

    if scene in ("compare-running", "compare-multi"):
        check("running timer", any("00:12:" in text for text in texts), True)
        check("running quality word", any("画质：" in text for text in texts), True)
        check("running hint", "Ctrl+Alt+Shift+C" in " ".join(texts), True)
    if scene == "compare-blocked":
        check(
            "blocked install message",
            any("scrcpy" in text for text in texts),
            True,
        )

    check("console collapsed", by_key.get("console", {}).get("rect", [0, 0, 0, 0])[3], 41)
    check("console body absent", "console-lines" in by_key, False)
    check(
        "advanced fields absent",
        "display_orientation-trigger" in by_key,
        False,
    )
    check("settings gear", "open-settings" in by_key, True)

    leaked = [
        text
        for text in all_text
        if text == "?" or text.startswith(RAW_KEY_PREFIXES)
    ]
    check("no untranslated/raw-key text", leaked, [])

    unlabeled = [
        e.get("key")
        for e in elements
        if e.get("role") == "button" and not e.get("label") and not e.get("text")
    ]
    check("no unlabeled buttons", unlabeled, [])

    if english:
        cjk = [
            text
            for text in all_text
            if any("\u4e00" <= ch <= "\u9fff" for ch in text)
        ]
        check("English scene has no Chinese text", cjk, [])

    # The settings drawer is an overlay below the titlebar, above a scrim.
    if scene == "compare-dark":
        drawer_tree = render(scene, state_script("open-settings"))
        drawer_by_key = {
            el.get("key"): el
            for el in drawer_tree.get("elements", [])
            if el.get("key")
        }
        drawer_texts = [
            el.get("text")
            for el in drawer_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check(
            "settings-scrim",
            drawer_by_key.get("settings-scrim", {}).get("rect"),
            [0.0, 48.0, 1200.0, 842.0],
        )
        check(
            "settings-drawer",
            drawer_by_key.get("settings-drawer", {}).get("rect"),
            [820.0, 48.0, 380.0, 842.0],
        )
        for expected in (
            "设置",
            "外观",
            "会话选项",
            "打开启动配置",
            "核心",
            "结束 ADB",
            "选择文件夹",
        ):
            check(f"drawer text[{expected}]", expected in drawer_texts, True)
        check("behavior wall removed", "行为设置" in drawer_texts, False)
        check("recording moved out of the drawer", "录制画面" in drawer_texts, False)
        check(
            "drawer open-launch action",
            "open-launch-settings" in drawer_by_key,
            True,
        )
        launch_tree = render(
            scene,
            [
                {"t": 0.02, "focus": True},
                {"t": 0.1, "type": "tap", "key": "open-settings"},
                {"t": 0.35, "type": "tap", "key": "open-launch-settings"},
                {"t": 0.9, "type": "mark", "name": "state"},
            ],
        )
        launch_by_key = {
            el.get("key"): el
            for el in launch_tree.get("elements", [])
            if el.get("key")
        }
        check("drawer closes from session options", "settings-drawer" in launch_by_key, False)
        check(
            "session options open the advanced list",
            launch_by_key.get("advanced-toggle", {}).get("expanded"),
            True,
        )
        check("shortcuts no longer in the drawer", "投屏会话" in drawer_texts, False)
        check("drawer close button", "close-settings" in drawer_by_key, True)
        for fail in containment_failures(drawer_tree, "settings-drawer"):
            failures.append(f"[drawer] {fail}")
        narrow_drawer = render(scene, state_script("open-settings"), size="1080x760")
        for fail in containment_failures(narrow_drawer, "settings-drawer"):
            failures.append(f"[drawer narrow] {fail}")

        about_tree = render(
            scene,
            [
                {"t": 0.02, "focus": True},
                {"t": 0.1, "type": "tap", "key": "about"},
                {"t": 0.8, "type": "mark", "name": "state"},
            ],
        )
        about_texts = [
            el.get("text")
            for el in about_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check("About shows only version info", "投屏会话" in about_texts, False)
        check(
            "About shows the build date",
            any("Rust · 20" in text for text in about_texts),
            True,
        )
        sheet_tree = render(scene, state_script("open-shortcuts"))
        sheet_texts = [
            el.get("text")
            for el in sheet_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check("session panel opens the shortcuts sheet", "投屏会话" in sheet_texts, True)
        for fail in containment_failures(sheet_tree, "shortcuts-dialog"):
            failures.append(f"[shortcuts] {fail}")
        check(
            "About keeps the version line",
            any("ScrcpyGUI v" in text for text in about_texts),
            True,
        )

        locale_tree = render(
            scene,
            [
                {"t": 0.02, "focus": True},
                {"t": 0.1, "type": "tap", "key": "open-settings"},
                {"t": 0.35, "type": "tap", "key": "locale-trigger"},
                {"t": 0.8, "type": "mark", "name": "state"},
            ],
        )
        locale_texts = [
            el.get("text")
            for el in locale_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check("language dialog opens", "语言" in locale_texts, True)
        check("language options are readable", "English" in locale_texts, True)
        check("CJK locale option is readable", "简体中文" in locale_texts, True)

        advanced_tree = render(scene, state_script("advanced-toggle"))
        advanced_by_key = {
            el.get("key"): el
            for el in advanced_tree.get("elements", [])
            if el.get("key")
        }
        check(
            "advanced-toggle.expanded",
            advanced_by_key.get("advanced-toggle", {}).get("expanded"),
            True,
        )
        for group in (
            "picture",
            "window",
            "device",
            "debug",
        ):
            check(
                f"advanced group[{group}]",
                f"advanced-group-{group}" in advanced_by_key,
                True,
            )
        check(
            "settings-card grows with advanced groups",
            advanced_by_key.get("settings-card", {}).get("rect", [0, 0, 0, 0])[3] > 395,
            True,
        )
        check(
            "advanced fields stay collapsed",
            "display_orientation-trigger" in advanced_by_key,
            False,
        )

        picture_tree = render(scene, advanced_script("picture"))
        picture_by_key = {
            el.get("key"): el
            for el in picture_tree.get("elements", [])
            if el.get("key")
        }
        check(
            "picture group opens its fields",
            "display_orientation-trigger" in picture_by_key,
            True,
        )

        debug_tree = render(scene, advanced_script("debug"), size="1200x1100")
        debug_texts = [
            el.get("text")
            for el in debug_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check("debug group opens vsync", "垂直同步" in debug_texts, True)

        recording_tree = render(scene, advanced_script("window"))
        recording_texts = [
            el.get("text")
            for el in recording_tree.get("elements", [])
            if isinstance(el.get("text"), str)
        ]
        check("recording group owns the record switch", "录制画面" in recording_texts, True)

        record_tree = render(scene, recording_script(), size="1200x1400")
        record_by_key = {
            el.get("key"): el
            for el in record_tree.get("elements", [])
            if el.get("key")
        }
        check(
            "recording options appear when enabled",
            "record_format-trigger" in record_by_key,
            True,
        )
        menu_tree = render(scene, state_script("device-menu-trigger"))
        menu_texts = [
            value
            for el in menu_tree.get("elements", [])
            for value in (el.get("text"), el.get("label"))
            if isinstance(value, str)
        ]
        check("device menu opens", "断开设备" in menu_texts, True)
        check(
            "settings-card grows with advanced content",
            advanced_by_key.get("settings-card", {}).get("rect", [0, 0, 0, 0])[3] > 425,
            True,
        )

        console_tree = render(scene, state_script("console-toggle"))
        console_by_key = {
            el.get("key"): el
            for el in console_tree.get("elements", [])
            if el.get("key")
        }
        check(
            "console expands",
            console_by_key.get("console", {}).get("rect", [0, 0, 0, 0])[3] > 100,
            True,
        )
        check("console body built", "console-lines" in console_by_key, True)
        for key in ("console-input", "console-export", "console-clear"):
            check(f"console key[{key}]", key in console_by_key, True)

        esc_tree = render(scene, escape_script())
        esc_keys = {
            el.get("key")
            for el in esc_tree.get("elements", [])
            if el.get("key")
        }
        check("Escape closes the settings drawer", "settings-drawer" in esc_keys, False)

        connect_tree = render(scene, state_script("open-connect"))
        connect_keys = {
            el.get("key")
            for el in connect_tree.get("elements", [])
            if el.get("key")
        }
        check("USB page offers a refresh action", "connect-refresh" in connect_keys, True)
        check("USB page hides the IP form", "connect-ip" in connect_keys, False)

    # Overflow guard: inside these roots no element may spill out of its parent,
    # and fixed-height rows must keep their height (no flex squashing).
    if scene in ("compare-dark", "compare-camera", "compare-desktop"):
        probes = [
            (
                "advanced",
                [
                    {"t": 0.02, "focus": True},
                    {"t": 0.1, "type": "tap", "key": "advanced-toggle"},
                    {"t": 0.3, "type": "wheel", "key": "main", "dy": -300},
                    {"t": 0.5, "type": "tap", "key": "advanced-group-picture"},
                    {"t": 1.0, "type": "mark", "name": "state"},
                ],
                "settings-card",
            )
        ]
        if scene == "compare-dark":
            probes.append(
                (
                    "about",
                    [
                        {"t": 0.02, "focus": True},
                        {"t": 0.1, "type": "tap", "key": "about"},
                        {"t": 0.8, "type": "mark", "name": "state"},
                    ],
                    "about-dialog",
                )
            )
        for name, script, root in probes:
            # The advanced list squashed only in short windows: probe at the minimum size.
            probe = render(scene, script, size="1080x760" if name == "advanced" else None)
            for fail in containment_failures(probe, root):
                failures.append(f"[{name}] {fail}")
            checked += 1
            if name == "advanced":
                raw = [
                    e.get("text")
                    for e in probe.get("elements", [])
                    if (e.get("text") or "").strip().lower() in ("default", "auto")
                ]
                check(f"[{name}] no raw English option values", raw, [])
                for el in probe.get("elements", []):
                    key = el.get("key") or ""
                    rect = el.get("rect") or [0, 0, 0, 0]
                    if key == "advanced-toggle":
                        check(f"[{name}] {key}.h", abs(rect[3] - 40) <= TOL, True)
                    elif key.startswith("advanced-group-"):
                        check(f"[{name}] {key}.h", abs(rect[3] - 34) <= TOL, True)

    return checked, failures


def check_overlay_scenes() -> tuple[int, list[str]]:
    """Standalone scenes: no overflow, no squashed rows, no raw option words."""
    failures: list[str] = []
    checked = 0
    cases = [
        ("compare-adv-mirror", None, "settings-card"),
        ("compare-adv-camera", None, "settings-card"),
        ("compare-adv-desktop", None, "settings-card"),
        ("compare-narrow", "1080x760", "settings-card"),
        ("compare-about", None, "about-dialog"),
        ("compare-shortcuts", None, "shortcuts-dialog"),
        ("compare-drawer", None, "settings-drawer"),
    ]
    for scene, size, root in cases:
        tree = render(scene, size=size)
        checked += 1
        failures += [f"[{scene}] {f}" for f in containment_failures(tree, root)]
        for el in tree.get("elements", []):
            key = el.get("key") or ""
            h = (el.get("rect") or [0, 0, 0, 0])[3]
            want = 40 if key == "advanced-toggle" else 34 if key.startswith("advanced-group-") else None
            if want is not None:
                checked += 1
                if abs(h - want) > TOL:
                    failures.append(f"[{scene}] {key}.h squashed to {h}")
            if (el.get("text") or "").strip().lower() in ("default", "auto"):
                failures.append(f"[{scene}] raw option text {el.get('text')!r}")
    return checked, failures


def containment_failures(tree: dict, root_key: str) -> list[str]:
    """Every element under `root_key` must sit inside its parent's rect."""
    els = tree.get("elements", [])
    by_path = {e.get("path"): e for e in els if e.get("path")}
    root = next((e for e in els if e.get("key") == root_key), None)
    if root is None:
        return [f"missing element: {root_key}"]
    prefix = root["path"] + "/"
    out = []
    for path, el in by_path.items():
        if not path.startswith(prefix):
            continue
        parent = by_path.get(path.rsplit("/", 1)[0])
        r, p = el.get("rect"), (parent or {}).get("rect")
        if not r or not p or r[2] <= 0 or r[3] <= 0:
            continue
        if (
            r[0] < p[0] - 1
            or r[1] < p[1] - 1
            or r[0] + r[2] > p[0] + p[2] + 1
            or r[1] + r[3] > p[1] + p[3] + 1
        ):
            label = (el.get("text") or el.get("key") or path)[:30]
            out.append(f"overflow: {label!r} {r} outside parent {p}")
    return out[:10]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "scenes",
        nargs="*",
        help=f"one or more scenes (default: all): {', '.join(SCENES)}",
    )
    parser.add_argument("--list", action="store_true", help="list scenes and exit")
    args = parser.parse_args()

    if args.list:
        for scene in SCENES:
            print(scene)
        return 0

    scenes = args.scenes or SCENES
    unknown = [scene for scene in scenes if scene not in SCENES]
    if unknown:
        parser.error(f"unknown scene(s): {', '.join(unknown)}")

    failed = 0
    total = 0
    for scene in scenes:
        checked, failures = check_scene(scene)
        total += checked
        if failures:
            failed += 1
            print(f"FAIL [{scene}] {len(failures)} of {checked} checks failed:")
            for line in failures:
                print("  -", line)
        else:
            print(f"PASS [{scene}] {checked} structural checks")

    if not args.scenes:
        checked, failures = check_overlay_scenes()
        total += checked
        if failures:
            failed += 1
            print(f"FAIL [overlay scenes] {len(failures)} of {checked} checks failed:")
            for line in failures:
                print("  -", line)
        else:
            print(f"PASS [overlay scenes] {checked} structural checks")

    if failed:
        print(f"\nFAIL {failed} of {len(scenes)} scene(s)")
        return 1
    print(f"\nPASS {len(scenes)} scene(s), {total} structural checks")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
