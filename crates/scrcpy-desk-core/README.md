# scrcpy-desk-core

Framework-agnostic domain core for Scrcpy Desk and a member of the root Cargo
workspace. It owns everything decidable without a UI or a process: models,
output parsing, argument construction, log and exit semantics, error
classification, session state rules, and download/archive safety helpers. It
has no CPUI, Tokio or GUI dependency; the application layer supplies text,
paths and timestamps and turns returned values into events.

Current runtime dependencies are `flate2`, `hex`, `serde`, `serde_json`,
`sha2`, `tar`, `ureq`, and `zip`. The root `Cargo.lock` is authoritative.

## Commands

```powershell
cargo test   -p scrcpy-desk-core
cargo clippy -p scrcpy-desk-core --all-targets -- -D warnings
cargo fmt    -p scrcpy-desk-core -- --check
cargo xtask  ci
```

## Current layout

- `src/model/` — `Device`, `ScrcpyConfig`, transport/session enums, and
  `adb devices -l` parsing.
- `src/adb/` — pure adb command builders plus `mdns`, pairing, device-list and
  scrcpy listing parsers.
- `src/scrcpy/` — exact argument construction, log normalization, exit-code
  semantics and version/capability probes.
- `src/diagnostics/` — raw adb/scrcpy failures to classified errors and user
  actions.
- `src/session/` — pure per-device generation guard and session state machine;
  the app-side supervisor owns all processes.
- `src/tools/` — pinned release resolution, download orchestration, SHA256
  verification and whitelisted, path-safe zip and tar.gz extraction.
- `src/update.rs` — latest-release response parsing and version ordering.
- `tests/` — fixture-driven integration tests and captured adb/scrcpy inputs.

## Key boundaries

- `build_scrcpy_args` is total: invalid or conflicting values are normalized or
  dropped with warnings, and no process or UI state is involved.
- Recording resolves an exact target file and keeps `--record` and its path as
  separate arguments.
- Session events carry a generation; stale events cannot finish a newer
  session.
- Archive extraction enforces whitelists, path safety and size limits for both
  Windows zip and Unix tar.gz releases.

See the repository-root `AGENTS.md` for current architecture invariants and
`docs/cpui-scheme-from-scratch.md` for historical design context.
