# ScrcpyGUI design language

Application-level rules on top of rune-kit's tokens (`k.c`, `k.ty`, `k.radius`).
Code lives in `rune-app/src/ui/design.rs`; `scripts/check_design.py` enforces it.

## 1. Spacing scale

Only these values may appear in `gap / mt / mb / pt / pb / px / py / padding`:

| Token | px | Use |
|---|---|---|
| `SP_HAIR` | 2 | segmented tabs, list rows |
| `SP_XS` | 4 | label ↔ helper text |
| `SP_SM` | 8 | inside a control row, icon ↔ text |
| `SP_MD` | 12 | between related rows |
| `SP_LG` | 16 | card padding, between fields |
| `SP_XL` | 20 | between groups in a card |
| `SP_2XL` | 24 | between cards / columns |
| `SP_3XL` | 32 | page gutters |

## 2. Sizes

| Token | px | Use |
|---|---|---|
| `ROW_SM` | 28 | switch / shortcut rows |
| `ROW_MD` | 34 | group headers, segmented control |
| `ROW_LG` | 40 | disclosure rows, console header |
| `TOPBAR_H` | 48 | title bar |
| `ICON_TILE` | 36 | leading icon tile |

Fixed-height rows also set `min_h` and `shrink_by(0.0)` (see `design::fixed_row`).

The `ROW_*` heights stay hard on purpose. They size the app's own custom rows
(mode tabs, advanced disclosures, group headers, console header), not official
controls — buttons, switches, sliders and selects keep the kit's
`ControlSize` metrics untouched. The hard heights are an anti-squash guard:
in short windows a flex column would otherwise compress these rows, which
regressed once before and is now pinned by the tree-check probes
(toggle h=40, group h=34, console h=41 at minimum size). Removing the hard
binding means replacing that guard, not just deleting constants.

## 3. Type hierarchy (four levels, no ad-hoc sizes)

| Level | Style | Colour |
|---|---|---|
| Page title | `design::title()` 20/600 | `text_base` |
| Device name | `design::device_name()` 17/650 | `text_base` |
| Section title | `k.ty.ui_medium` | `text_base` |
| Field label / overline | `k.ty.small_medium` | `text_muted` |
| Body / helper | `k.ty.ui` / `k.ty.small` | base / muted |

The running timer (`design::timer()`) is the only display style.

## 4. Surfaces

- **Card** (`design::card`): `layer_01`, 1px `border_base`, kit `elevation.raised` shadow, `radius.lg`, `SP_XL` padding. Settings card and empty state.
- **Panel** (`design::panel`): `border_base`, `SP_LG` padding.
- Brand palette (kit override in `view()`): surfaces run `bg_deep` -> `bg_base` -> `layer_01`; the accent is violet (`#8B5CF6` dark / `#7C3AED` light) and also drives `border_focus`.
- Dialogs and the drawer come from rune-kit and are not restyled.

## 5. Buttons

- One primary action per view: `ButtonVariant::Contrast`, whose `bg_contrast` token is overridden to the brand violet (see above), so it reads as Brand, not neutral grey.
- Secondary: `Outline`. Tertiary / inline: `Ghost`. Destructive: `Danger`.
- `Submit` and `Neutral` are not used.

## 6. Status

Healthy states are silent. Problems use `warning` colour plus a shape (icon),
never colour alone.
