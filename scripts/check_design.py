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
    if problems:
        print(f'FAIL design: {len(problems)} problem(s):')
        for p in problems[:30]:
            print('  -', p)
        return 1
    print('PASS design: spacing, type and button rules')
    return 0

if __name__ == '__main__':
    raise SystemExit(main())
