#!/usr/bin/env python3
"""Enforce docs/design.md: spacing comes from the scale, no ad-hoc type styles,
no retired button variants in rune-app/src/ui/kit.rs."""
from __future__ import annotations
import re, sys
from pathlib import Path

KIT = Path(__file__).resolve().parents[1] / 'rune-app' / 'src' / 'ui' / 'kit.rs'
SPACING = re.compile(r'\.(gap|mt|mb|pt|pb|px|py|padding)\(([0-9.]+)\)')

def main() -> int:
    problems = []
    for no, line in enumerate(KIT.read_text(encoding='utf-8').splitlines(), 1):
        for m in SPACING.finditer(line):
            if float(m.group(2)) != 0.0:
                problems.append(f'kit.rs:{no}: raw spacing .{m.group(1)}({m.group(2)}); use a design::SP_* token')
        if 'TextStyle::new(' in line:
            problems.append(f'kit.rs:{no}: ad-hoc TextStyle; use k.ty.* or design::title()/timer()')
        if re.search(r'ButtonVariant::(Submit|Neutral)\b', line):
            problems.append(f'kit.rs:{no}: retired button variant')
    text = KIT.read_text(encoding='utf-8')
    if text.count('Switch::new(') != 1:
        problems.append('switches must go through switch_row (one Switch::new)')
    # One constructor per control: pages go through the wrappers.
    for ctor, wrapper in (('Button::new(', 'action_button'), ('Slider::new(', 'slider_control'), ('Select::new(', 'select_panel')):
        raw = len(re.findall(r'(?<![A-Za-z])' + re.escape(ctor), text))
        if raw > (0 if ctor == 'Select::new(' else 1):
            problems.append(f'{ctor[:-1]} used {raw}x; build it through {wrapper}()')
    if text.count('IconButton::new(') != 1:
        problems.append('IconButton must go through icon_action()')
    if text.count('role("combobox")') != 1:
        problems.append('select triggers must go through select_trigger()')
    outside = text.split('fn action_button(')[0] + text.split('fn slider_control(')[1]
    if re.search(r'(?<!Icon)ButtonVariant::', outside):
        problems.append('ButtonVariant/ControlSize outside the wrappers; pick a Tone/Size instead')
    if problems:
        print(f'FAIL design: {len(problems)} problem(s):')
        for p in problems[:30]:
            print('  -', p)
        return 1
    print('PASS design: spacing, type and button rules')
    return 0

if __name__ == '__main__':
    raise SystemExit(main())
