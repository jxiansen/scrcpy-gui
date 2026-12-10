# Legacy archive

Everything here belongs to the previous Rune-based ScrcpyGUI (v4.x). It is
kept for reference and recovery only: it is **not** a workspace member and
does not build with the current toolchain setup. The active application is
`crates/scrcpy-desk` (CPUI) plus `crates/scrcpy-desk-core`.

- `rune-app/` — the Rune application (UI, backend, platform layer)
- `scripts/` — the old Python gate (`check.py` and visual scripts)
- `tests-visual/` — Rune-era PNG goldens and visual harness
- `docs/` — Rune-era design documents
- `cpui-spike/` — the Phase-0 CPUI spike (tray/hotkey lifecycle proof;
  build artifacts under `target/` were not archived)
- `github-workflows/` — superseded CI/release workflows
- `AGENTS-rune.md`, `README-rune.md`, `GUIDE.md`, `CONTRIBUTING.md` — old docs
- `stray-0.txt` — an unidentified stray file found at the repo root
