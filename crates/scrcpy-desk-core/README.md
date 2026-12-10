# scrcpy-desk-core

Framework-agnostic domain core for Scrcpy Desk. It depends on no CPUI, Tokio,
GUI or platform crate; the CPUI app will feed it text, paths and timestamps and
turn its values into events.

## Status

- Temporary standalone workspace: the empty `[workspace]` table at the top of
  `Cargo.toml` makes the crate buildable before the CPUI workspace exists.
  Remove that table and add `"crates/scrcpy-desk-core"` to the main workspace
  members when integrating. The nested `Cargo.lock` is only for this temporary
  standalone build.
- 196 unit/integration tests, `cargo clippy --all-targets -- -D warnings` clean.
- Only `serde`, `sha2`, `hex` and `zip` are runtime dependencies. `serde_json`
  is a dev-dependency for round-trip tests.

## Layout

```text
src/
  model/
    device.rs      Device, DeviceState, Transport, adb devices parser,
                   friendly names (getprop / emulator / mDNS conflict serials)
    config.rs      ScrcpyConfig (serde), SessionMode, ConfigWarning
  adb/
    mod.rs         device parser re-exports + adb command entry points
    mdns.rs        `adb mdns services` parser, pairing/connect/legacy split
    listings.rs    scrcpy --list-displays/encoders/cameras/camera-sizes/apps
    commands.rs    pure adb argv builders with endpoint/serial validation
  scrcpy/
    args.rs        the only ScrcpyConfig -> Vec<OsString> builder; env helper,
                   record path/extension resolution, allowlists, warnings
    logs.rs        INFO/WARN/ERROR/DEBUG parsing, ANSI/control/bidi stripping,
                   length bounding
    exit.rs        exit code 0/1/2/other -> semantic enum
    probe.rs       --version, dependency block, --help capability detection
  diagnostics/
    classify.rs    raw adb/scrcpy error -> layer + code + user action
  session/
    state.rs       per-device generation guard + pure session state machine
  tools/
    checksum.rs    SHA256SUMS.txt parsing, SHA-256 verification
    archive.rs     whitelisted, path-safe zip extraction + layout validation
tests/
  fixtures.rs      whole-capture fixtures under tests/fixtures/
```

## Ported from `rune-app/src/backend/commands.rs`

The module is a clean rewrite, but these functions/behaviours were carried over
deliberately:

- `parse_adb_device_line`, `extract_device_model`, `is_emulator_serial`,
  `friendly_name_from_getprop` and the getprop command.
- `parse_display_list`, `parse_video_encoders`, `parse_camera_list`,
  `parse_camera_sizes` and `parse_app_list`.
- `ScrcpyConfig` field coverage and `build_scrcpy_args` ordering, including the
  OTG/HID wireless fallback, camera size mapping, virtual display defaults and
  the read-only / stay-awake / screen-off combinations.
- Encoder, bit-rate, crop, window-title, start-app, camera-size and record
  filename sanitizers; `RECORD_FORMATS` / render-driver / hwdec allowlists.
- `parse_sha256_manifest` and the old extractor's expected-file checks.

## Design notes for the integrating app

### Arguments are total

`build_scrcpy_args` never fails. Invalid or conflicting fields are dropped or
normalised and reported in `ArgBuild::warnings`; inspect the warnings before
starting if the UI must block a launch. Values are allowlisted, and every flag
is one `OsString` cursor item. `--record` is emitted as two arguments
(`--record`, path) so a non-UTF-8 path stays intact.

`ScrcpyConfig::record_path` is the **exact target file**, not a directory.
Build it with `scrcpy::suggested_record_path(dir, serial, timestamp, format)`;
the core is clock-free so the app supplies its local timestamp.

### Session generations

`SessionBook::start` returns `Accepted { generation }`. Every event for that
process must carry that generation. `SessionBook::stop` **bumps** the generation
again before returning `Accepted { generation }`; the supervisor must consider
the stop complete only when it feeds `StopFinished` with the stop generation
(or `Exited` with it). Events from the start generation are then discarded as
stale. This is the exact rule that prevents a late exit from marking a newer
session as stopped.

`SessionBook` is not internally synchronised. The future per-device actor must
serialise access; that serialisation is what makes the ordering deterministic.

### Recording

`resolve_record_target` makes the `--record` extension and `--record-format`
agree. A known extension wins when no format is requested; otherwise unknown or
mismatching extensions are replaced (with a warning). `--no-window` is only
emitted when recording is effectively enabled (recording on and a non-empty
path exist).

### Tool download (P1 scope)

`tools::checksum` parses release manifests and verifies a reader/file.
`tools::archive`:

- rejects `../`, absolute paths, backslashes, drive letters, `:`, empty/`.`/`..`
  components, symlinks, special files, Windows reserved names, trailing
  spaces/dots, duplicate/preexisting targets and size/entry limits;
- skips files outside the whitelist (scrcpy/adb/server, `*.dll`, LICENSE);
- strips the single release root directory;
- `verify_scrcpy_layout` checks scrcpy, adb and scrcpy-server are present.

Tar/gzip extraction (`flate2`/`tar`) is not included yet; only the zip path
required for Windows releases. Downloading, retry and temporary-file cleanup
remain in the supervisor.

## Commands

```bash
cargo test --manifest-path crates/scrcpy-desk-core/Cargo.toml
cargo clippy --manifest-path crates/scrcpy-desk-core/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path crates/scrcpy-desk-core/Cargo.toml -- --check
```
