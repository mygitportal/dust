# Dust Desktop — Engineering Handoff

**Updated:** 2026-12-30 (WIB)  
**Current version:** 0.4.0 beta (version number not bumped for the layout overhaul)  
**Source baseline:** [2f0e3235b9a1061e91bb625df9d8367b7351076a](https://github.com/mygitportal/dust/commit/2f0e3235b9a1061e91bb625df9d8367b7351076a), branch `master`. Later work from branch `mygitportal/koi` is merged into `master` by fast-forward (2026-12-30): `9783195` (Windows P0 fixes), `1380beb` (layout overhaul), `73928cc` (light accent contrast), `a2cab06` (Analyze storage re-layout), `9b1f409` (single-file build) and `30967d9` (File manager ".." row).  
**Upstream CLI baseline:** bootandy/dust at `4ffd80333c4e812e5b2b111faf7ab0f736d86a0b` (du-dust 1.2.8, Apache-2.0).

## Purpose and current state

Build a lightweight native Windows-first file manager and storage analyzer in Rust + egui. Preserve the original Dust CLI and its accounting behavior; the desktop wrapper is a separate crate. Windows x64 is the primary testing target.

| Version | Completed |
| --- | --- |
| 0.1 | Native GUI around original Dust engine, async scan, exact byte parsing |
| 0.2 | Explorer-style redesign, proportional treemap, adaptive light/dark layout |
| 0.3 | Double-click folders, scan-on-demand for undisplayed leaves, cached Back/Forward |
| 0.4 | Separate live File Manager mode, drive navigation, selection, native Windows operations, properties |
| 0.4 (layout overhaul, unreleased) | One 44 px navbar with mode tabs, the same location bar in both modes, grouped command bar with a "More" overflow, breadcrumb headings, shared 32 px table rhythm with sort carets, keyboard row navigation, accessible names and values for UI Automation, Windows font fallback for non-Latin names. Analyze storage: list and map at the top, a one-line folder summary below them, warnings in the status line, a ".." parent row in both lists (none at a scan root or drive root) and row context menus |
| 0.4 (single file, unreleased) | `dust-desktop.exe` carries the Dust engine (`bundled-engine` feature) and a static C runtime, so it runs alone. The engine is extracted per user and checked byte for byte before each scan |

The app already supports live folder browsing, Back/Forward/Up, refresh, path entry, breadcrumbs, multi-selection with mouse and keyboard, sorting/filtering, hidden files, context menus, copy/cut/paste, rename, new folder, recycle, properties, Open in Explorer, and scanning a selected folder. Analysis is read-only. File operations are explicit user actions; no background mutation.

## Source map

| Path | Responsibility |
| --- | --- |
| `src/`, root `Cargo.toml` / `Cargo.lock` | Original Dust CLI; keep unchanged unless explicitly developing the engine |
| `desktop/src/main.rs` | Native eframe entry point |
| `desktop/src/app.rs` | Navbar, Analyze storage layout, state, scan worker, keyboard navigation, integration tests |
| `desktop/src/scanner.rs` | Embedded or sibling Dust engine (extract, byte check, lock while starting), isolated config, bounded streams, cancellation |
| `desktop/src/model.rs` | JSON tree, exact byte parsing, display and search helpers |
| `desktop/src/navigation.rs` | Bounded immutable scan snapshots and history |
| `desktop/src/files.rs` | Live filesystem listing, history, selection, internal file clipboard, command bar, breadcrumbs, modal UX, virtualized rows |
| `desktop/src/file_ops.rs` | Path/name validation, native Windows IFileOperation, safe rename, recycle and open |
| `desktop/src/view.rs` | Shared widgets: code-drawn nav buttons, mode tabs, sort headers, table rows, list keyboard focus, analyzer table/map/inspector |
| `desktop/src/treemap.rs`, `theme.rs` | Map geometry; palette, typography, Windows font fallback |
| `desktop/build.rs` | With `bundled-engine`, embeds the release engine (`target/release/dust.exe` or `DUST_ENGINE_BIN`) |
| `desktop/Build-Desktop.ps1` | Local Windows build of the single portable exe (static CRT, embedded engine) |
| `desktop/tools/render-preview.py` | QA-only rendering of actual headless egui draw data |

The GUI uses eframe 0.32.3, rfd 0.15.4, serde/serde_json, tempfile, and Windows bindings 0.61.3. Keep dependencies locked.

## Build and verify

Start from the checkout's latest branch head. Inspect existing changes first; do not reset or overwrite work in progress. Windows prerequisites: stable Rust (edition 2024), Visual Studio C++ build tools and Windows SDK. From repository root:

```powershell
cargo fmt --manifest-path desktop/Cargo.toml --check
cargo build --locked --bin dust
$env:DUST_TEST_ENGINE = (Resolve-Path target\debug\dust.exe).Path
cargo test --locked --manifest-path desktop/Cargo.toml
.\desktop\Build-Desktop.ps1
```

`desktop\dist\dust-desktop.exe` is the whole app: it needs no `dust.exe` beside it and no Visual C++ Redistributable. The first scan extracts the engine to `%LOCALAPPDATA%\DustDesktop\engine\dust-<tag>.exe` (FNV-1a of the engine bytes); each scan compares that copy byte for byte with the embedded engine and keeps it open read-only until Dust has started. A distributed ZIP should also include README, dependency license notices and SHA256 checksums. Never commit build output, secrets, machine-specific paths, or user directory listings. Builds without the feature (tests, plain `cargo build`) still run a sibling `dust.exe`; do not replace it with an untrusted executable.

For the optional native Windows transfer smoke test, run this **only on Windows**; it uses disposable fixture data:

```powershell
$env:DUST_NATIVE_SMOKE = "1"
cargo test --locked --manifest-path desktop/Cargo.toml
Remove-Item Env:DUST_NATIVE_SMOKE
```

Linux: use the same cargo commands, with `DUST_TEST_ENGINE="$PWD/target/debug/dust"` for the tests. Native Windows transfer, rename, recycle and file launching are disabled on Linux/macOS in this version. See [desktop README](desktop/README.md) for the full build/setup guide.

## Verified baseline and open testing gaps

### File manager ".." row, 2026-12-30

- Owner decisions: the File manager list starts with ".." like Analyze storage; Analyze storage keeps no ".." at the scan root. Both lists share one row widget (`view::up_row`).
- 35/35 desktop tests passed, including two new ones: ".." opens the parent by Enter and double-click, Ctrl+A and Shift ranges never include it, a Ctrl click on it keeps the selection, and it shows in an empty folder but not at a drive root. `cargo fmt --check` passed; clippy reports nothing on the changed lines.
- In the release single exe on Windows: ".." was the first row in the home folder and the test folder, a click selected it, Enter and a real double-click opened the parent, Home moved from an entry to ".." and Down back, Ctrl+A selected 9 of 9 entries without "..", and `C:\` showed no "..".

### Single-file build, 2026-12-30

- 33/33 desktop tests passed with and without `--features bundled-engine`; `cargo fmt --check` passed and clippy reports nothing in `scanner.rs` or `build.rs`.
- `Build-Desktop.ps1` wrote only `dust-desktop.exe` (9,350,656 bytes) and LICENSE to `dist`. `dumpbin /dependents` lists Windows system DLLs only, with no `VCRUNTIME140.dll` or `api-ms-win-crt-*`, for both the app and the engine.
- The exe, copied alone into an empty folder, scanned a disposable folder. The extracted engine was byte-identical to the release engine, a second scan reused it unchanged, and after it was overwritten and a fake older copy was planted, the next scan rewrote it and removed the fake.
- Not verified: SmartScreen and Defender on a downloaded copy (the exe is unsigned; the tested file was built locally), AppLocker or WDAC policies that block programs under `%LOCALAPPDATA%`, bundled builds on Linux/macOS.

### Windows GUI and layout overhaul, 2026-12-30

Same machine and toolchain as the P0 run below. 30/30 desktop tests and the opt-in native tests passed; `cargo fmt --check` and the release build passed. The release app was driven through UI Automation (Orca computer use) on disposable folders under `%TEMP%\dust-p0` and `D:\dust-p0`, in the default 1336 x 889 window and at 800 x 650:

- Analyze storage: path field plus Scan folder, row selection, Open folder, Back, Forward, Up, deep breadcrumb, Storage map hide/show, search and Clear, Name/Size header sort, Scan options (measure radios, depth and entry spinners), Light/Dark/System theme, Open in File manager, Cancel scan (previous result kept), Enter on a file (refused, nothing launched), arrow keys, Home, End.
- File manager: address plus Go, Copy then Paste, second Paste refused with "Nothing will be overwritten", New folder and Rename dialogs, Cut then Paste from C: to D:, Recycle with confirmation then restore from the Recycle Bin, Properties, filter, Hidden, breadcrumb, Home and drive places, Open in Explorer, junction row (Cut/Copy/Rename/Recycle disabled), access-denied folder (error names the folder), "More" menu at 800 px, Delete, Alt+Enter, Ctrl+Shift+N and Escape on dialogs, Enter on a folder and on a file (asks before opening), Alt+Up/Left/Right.
- Close during a 64 GiB copy was refused while Windows managed the operation.
- Analyze storage re-layout (owner request): list and map now start under the location bar, the folder summary is one line below them, warnings moved to the status line, and a ".." row opens the parent folder. Checked on Windows: ".." select and Enter, the Dust warnings popup (from an access-denied folder), and arrow keys after a click no longer moving focus into the summary bar (arrows are held back from egui while a list has focus).
- Fixed while testing: non-Latin names drew as empty boxes (now loads a Windows font on first need), egui text fields ignored UI Automation SetValue, the theme menu and spinners had no accessible name, commands behind an open dialog looked enabled, the access-denied message did not name the folder, and "1 items" wording.
- Not verified: F2 through automation (the tool sends no function keys; the handler matches Delete, which passed), opening a file after confirmation, removable or network volumes, Authenticode signing. Windows sometimes refuses to bring the window forward for keyboard input; UI Automation actions do not need it.

### Windows runtime, 2026-12-30 (P0 smoke)

Windows 11 Pro x64 (build 26300), Rust 1.101.0 `x86_64-pc-windows-msvc`, Visual Studio Build Tools 2026 (MSVC 14.52) and Windows SDK 10.0.28000. Use a rustup directory override for the checkout if the machine default is the GNU toolchain.

- `cargo fmt --check`, engine build, 26/26 desktop tests and the opt-in native tests passed. `Build-Desktop.ps1` produced the portable pair; Windows PowerShell's default `Restricted` policy blocks the script, so run it with a per-process `-ExecutionPolicy Bypass` (documented in the desktop README).
- The release app started and rendered on Windows; mode switch and live listing were driven through UI Automation.
- Native operations on disposable data: copy and move on one volume, folder move C: to D: and copy back, Unicode names, refused name collisions (no overwrite), locked file rename refused, recycle of a locked file stopped at "File In Use" with the file intact, junction guards, access-denied listing, paths over 260 characters, and Recycle Bin restore to the original folder.
- Fixed two Windows defects found by this run: rename failed beyond 260 characters (`MoveFileW` now gets a verbatim path), and Cancel in the Windows copy progress dialog was reported as a generic failure (`COPYENGINE_E_USER_CANCELLED`) instead of a cancellation. Cancelling left the source intact and no partial destination.
- Not verified: file actions through the GUI with the real pointer and keyboard (egui text fields ignore UI Automation `SetValue`, and file rows had no accessible names), close during an operation, removable or network volumes, Authenticode signing.

### v0.4 baseline, 2026-12-29

At the v0.4 baseline on 2026-12-29:
- **23/23 automated tests passed** on Linux/headless egui, including actual Dust fixture, pointer double-click, Back/Forward, live listing, multi-selection, name/collision/self-nesting and symlink guards.
- Windows GNU x86-64 release cross-build passed; both binaries inspected as PE32+ x86-64; portable ZIP integrity checked. The original Dust engine binary remained byte-identical to v0.3.
- Six actual headless egui views rendered from synthetic fixture data; dark/light, wide/narrow, analyzer and file-manager layout reviewed. These are not Windows screenshots.
- GitHub source checked against the build checkout: 10 changed files matched; 16 upstream engine files matched prior revision.
- Distributed unsigned portable beta; no new GitHub release or desktop CI workflow was created. Authenticode signing and actual Windows v0.4 runtime are not verified.

Reference checksums for the previously built portable package (not a promise of reproducible builds on another toolchain):

| Artifact | SHA256 |
| --- | --- |
| Dust-Desktop-v0.4-Windows-x64.zip | `e3bfc9fde5ae7639b7115ab654181006db35e79c97effc0b9003919a8a424ed2` |
| dust-desktop.exe | `0c9cd7a89a0a8514edda9ff89338fde7abff00609826e2f2999700dece1fa674` |
| dust.exe | `ee2f0174b6e73b195eb147495ce7177b0ef4c2eb0c644bc08d7ca1db6f5bf949` |

## Non-negotiable design and data safety

- Follow [DESIGN.md](desktop/DESIGN.md): compact native desktop utility, matte neutral surfaces, single meaningful accent, left-aligned names and right-aligned sizes; no decorative dashboards, fake metrics, or excessive cards. Keep UI responsive; retain keyboard and narrow-window behavior.
- Storage analyzer remains read-only. The Dust CLI is the authority for allocated/apparent byte totals. Limits affect displayed results, not disk traversal; show real warnings and stale results. Never claim a scoped scan is whole-drive free space.
- Keep actual filesystem browsing separate from Dust's truncated JSON result tree. Do not infer a leaf is a file. Never use lossy display text as a mutation target; operate on exact paths.
- File clipboard is **internal to Dust**, not Explorer's file clipboard. Cut moves only on explicit Paste. Do not silently overwrite, recurse into itself, auto-follow junctions/reparse points, or invoke a command interpreter for file operations.
- Native Windows copy/move can partially complete; preserve error/aborted state and refresh. Recycle is intended for fixed local volumes only. Warn and cancel if Windows cannot recycle; no direct permanent-delete fallback. Opening a file needs confirmation. Do not request admin rights. Keep all filesystem mutations off the UI thread.
- After any mutation, invalidate cached storage history and clearly label prior analysis stale until a new scan. Preserve user data and report unverified behavior honestly.

## Next iteration — priority order

1. **Windows smoke test (P0):** native operations and the GUI click-through were verified on 2026-12-30 (see above). Remaining: open a file after confirmation, F2 by hand, removable and network volumes. Never test using important data.
2. **Stability (P1):** test rapid navigation, very large folders (tens of thousands of entries), removable drive disconnect, network-path failure. Verify refresh and scan invalidation. Inspect memory/latency, not synthetic FPS claims.
3. **File-manager UX (P1 candidates):** real Windows clipboard interoperability, tabbed navigation, bookmarks or known folders (Desktop, Documents, Downloads), drag-and-drop with explicit conflict handling, more detailed properties/modified timestamps. Keep action controls discoverable and keyboard-accessible. These are proposed, not implemented.
4. **Delivery (P2 candidates):** add opt-in Windows CI build/test and downloadable artifacts; retain upstream license, notices and source attribution. Do not publish/sign releases without owner approval.

## Handoff acceptance checklist

- Work on the current branch or a reviewable feature branch; document exact commit.
- Run tests through the actual application entry points, including Windows-native smoke where available; distinguish cross-build from runtime verification.
- Confirm upstream CLI source remains unchanged, build artifacts stay out of Git, no credentials or personal paths are committed, and no permanent-delete shortcuts are introduced.
- Update this handoff and `desktop/README.md` after each milestone with implemented features, limitations, tests, and concrete next work.
