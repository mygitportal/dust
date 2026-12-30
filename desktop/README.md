# Dust Desktop · v0.4

A small native desktop file manager (Windows-first) and read-only storage analyzer.
The interface is Rust + egui/eframe; all disk accounting is performed by the
**original Dust executable** from this fork. The upstream CLI remains unchanged.

## Start

On Windows the app is one file, `dust-desktop.exe`, with the Dust engine
inside. Launch it, choose a folder or drive (e.g. `D:\`), and press
**Scan folder**. You can also type a path directly. No elevation is requested,
and no scan happens until you press the button. The first scan places the
engine in `%LOCALAPPDATA%\DustDesktop\engine` (see Accuracy and safety).
A build without the embedded engine, such as the Linux steps below, needs
`dust` next to `dust-desktop`.

- Allocated disk usage vs apparent file length, with exact-byte JSON from Dust.
- Explorer layout with left-aligned paths, fixed size/share columns, a
  proportional interactive storage map, and an entry inspector. The list and
  map start directly under the location bar; the open folder's breadcrumb,
  size and share are in one summary line below them, with the map toggle and
  search. Click the Name or Size column heading to sort; a caret marks the
  active order. Right-click a row to open it, scan it as a folder or copy its path.
- Inside a scan the list starts with a `..` row: double-click it or press Enter
  to open the parent folder.
- Scan warnings sit in the status line: **Display limit reached** opens Scan
  options; **N Dust warnings** shows what Dust could not read.
- Search **displayed** descendants. Double-click a folder or press Enter on a
  selected row/treemap block to open it. Already displayed children open instantly;
  a folder at the display boundary is scanned only when opened. The analysis mode never launches files.
- Back/Forward (Alt+Left / Alt+Right), Up (Alt+Up) and breadcrumbs; Back/Forward restore
  the previous cached scan, path, selection and search, without re-scanning.
  Rescanning the same path does not add a duplicate Back step. History is bounded
  (48 locations and up to four older scan snapshots), local and session-only.
- Arrow keys, Home/End and Page Up/Down move the selection in the table.
- System theme / dark / light, native system typography, compact collapsible
  scan options and adaptive table/map view. Ctrl+O opens the folder picker;
  Ctrl+F focuses search. The map is independent of search and shows current-folder sizes.
- Background scanning with elapsed time, cancellation, and visible errors.
- Depth and entry limit are adjustable; same-filesystem is enabled by default.
  Select a row to copy its path or scan it as a directory. Analysis mode never changes files.
  An entry without displayed children need not be a file; it may be a folder
  whose children were excluded by display limits.

## File manager (Windows)

Select **File manager** in the top bar. This is a live nonrecursive listing,
independent of the scanned Dust tree and its depth/entry limit. Both modes share
the same top bar and location bar (Back, Forward, Up, address), so navigation
stays in one place.

- Drive list, Home, Back / Forward / Up, editable address (Ctrl+L), Refresh (F5).
  The breadcrumb above the list opens any parent folder. History reloads live
  directory data. Double-click folders or press Enter to navigate.
- The list starts with a `..` row, except at a drive root: double-click it or
  press Enter to open the parent folder. It can hold the keyboard cursor but is
  never selected, so Ctrl+A, Cut, Copy and Recycle never include the parent
  folder. A Shift range stops at the first entry.
- Filter (Ctrl+F), hidden/system items toggle, sortable name/type/apparent-size/
  modified columns, Ctrl+click and Shift+click selection, Ctrl+A select visible.
  Arrow keys, Home/End and Page Up/Down move the selection; Shift extends it.
  Folder sizes are deliberately not fabricated; select **Analyze storage** to use Dust.
- Grouped commands: New folder (Ctrl+Shift+N); Cut, Copy, Paste; Rename (F2),
  Recycle (Delete), Properties (Alt+Enter); Copy path, Open in Explorer. On
  narrow windows the last groups move into **More**. Right-click a row for the
  same actions.
- Ctrl+C / Ctrl+X / Ctrl+V use a **Dust-session file clipboard** (not Windows
  Explorer's file clipboard). The text path action uses the system clipboard.
  Cut only moves on Paste. Paste preflights conflicts and refuses existing
  destination names and self-nesting. Native Windows shell handles transfer
  progress, including cross-volume moves. Native collision renaming is requested
  for conflicts that arise after preflight; no silent overwrite is requested.
- Delete opens an explicit confirmation and requests Windows Recycle Bin
  through IFileOperation with recycle/undo and permanent-delete warning flags.
  Only fixed local volumes are eligible. Cancel if Windows warns that recycling
  is not possible. No direct permanent-delete command or fallback exists.
  Use Windows Recycle Bin to restore items. A batch may partially complete;
  the UI reports cancellation/errors and refreshes the listing.
- Opening a file always asks confirmation before invoking its Windows association.
  No files launch from the analyzer. Links/junctions/special entries are shown
  but direct file actions and automatic navigation are blocked for them.
- Directory listing and file operations run off the UI thread. Large folders use
  virtualized rows and a cached filtered/sorted list. The app prevents window
  close during a mutation. A mutation invalidates cached scan history and marks
  any displayed storage result stale until rescanned.
- On Linux/macOS live browsing and new folders work, but native file transfer,
  rename, recycle and file launching are disabled in this release.

### Accessibility and text

- Every control, table row and side-list place has an accessible name and
  selected/disabled state for UI Automation and screen readers. Text fields
  accept a whole value set by assistive technology.
- A table is one Tab stop; keyboard focus is a 2 px accent outline in both themes.
- Names that use scripts Segoe UI does not cover (Chinese, Japanese, Korean,
  Indic, Thai, emoji, symbols) load a matching installed Windows font when such
  a name first appears. The font files are read locally and never copied.

The Windows shell APIs are documented in [Microsoft's IFileOperation reference](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags).
All operations are initiated by the user and run without requested elevation.

## Build from source

Install stable Rust (edition 2024; tested with Rust 1.101.0). On Windows, use the
MSVC toolchain and install the Visual Studio C++ build tools/Windows SDK. From
this repository's root in PowerShell:

```powershell
.\desktop\Build-Desktop.ps1
```

If Windows PowerShell refuses to run scripts (the default `Restricted` policy),
allow it for that one process only:
`powershell -NoProfile -ExecutionPolicy Bypass -File .\desktop\Build-Desktop.ps1`.

The script builds the engine, embeds it in the app (`--features bundled-engine`)
and links the C runtime statically, so `desktop/dist/dust-desktop.exe` runs
alone, without `dust.exe` or the Visual C++ Redistributable. It also copies the
Apache-2.0 license and prints the SHA256 of the exe. No installer,
administrator rights, signing key, or extra runtime service is required.

To embed the engine by hand, build it first, then add `--features bundled-engine`
to the desktop build. The build reads `target/release/dust.exe` (`dust` on
Linux/macOS) or the file named by `DUST_ENGINE_BIN`. The feature is tested on
Windows only.

For Linux install the standard OpenGL, X11/Wayland and xkbcommon development /
runtime dependencies for eframe; the folder dialog uses the desktop portal.
Direct path entry is available even if the folder picker is unavailable.

```sh
cargo build --locked --release --bin dust
cargo build --locked --release --manifest-path desktop/Cargo.toml
mkdir -p desktop/dist
cp target/release/dust desktop/target/release/dust-desktop LICENSE desktop/dist/
./desktop/dist/dust-desktop
```

## Verify

```powershell
cargo build --locked --bin dust
$env:DUST_TEST_ENGINE = (Resolve-Path target\debug\dust.exe).Path
cargo test --locked --manifest-path desktop\Cargo.toml
```

On Linux use `DUST_TEST_ENGINE="$PWD/target/debug/dust" cargo test --locked
--manifest-path desktop/Cargo.toml`. Tests exercise exact JSON parsing, view
navigation/search/sorting, proportional treemap layout, actual row-click, double-click, keyboard Enter, arrow keys and Alt+Left/Right in a headless egui context, bounded navigation history, responsive states, bounded output,
extraction, repair and locking of the embedded engine, and a real Dust scan of a temporary directory with a space and `&` in its name.
File-manager tests cover live directory changes, cached filtering and multi-select, actual pointer double-click navigation, keyboard row movement with Shift ranges, the `..` row, breadcrumbs, name validation, collision/no-self-transfer and symbolic-link guards.

Windows-only native tests are opt-in and use disposable temporary folders:

- `$env:DUST_NATIVE_SMOKE = "1"`: native copy and move, Unicode names, refused
  name collisions, rename of a locked file, paths longer than 260 characters,
  junction guards, an access-denied listing and one recycle. The recycled
  `dust-p0-recycle-<pid>.txt` stays in the Recycle Bin so you can check that
  **Restore** puts it back.
- Add `$env:DUST_SMOKE_OTHER_VOLUME = "D:\"` (another fixed volume) to move a
  folder across volumes and copy it back.
- Set `$env:DUST_NATIVE_CANCEL_GIB = "64"` together with
  `DUST_SMOKE_OTHER_VOLUME` for the interactive test: it creates a 64 GiB file
  (allocated, not written), so check free space first.
  Press **Cancel** in the Windows copy progress dialog, then **Cancel** in the
  "File In Use" dialog. The test checks that the source survives and the result
  says the operation was cancelled.

Native copy/move/recycle need Windows runtime testing; cross-compilation is not such a test.
See [DESIGN.md](DESIGN.md) for the design decisions. For headless visual QA,
set `DUST_PREVIEW_DIR` before the tests to export real egui mesh/texture data
using clearly synthetic fixture names. Optionally run the QA-only
`python desktop/tools/render-preview.py <DUST_PREVIEW_DIR>` (NumPy and Pillow)
to rasterize the draw data. The preview is not a Windows runtime test.

## Accuracy and safety

The GUI uses `dust -j -o b -p -P -c` with bounded depth/entry options and a
separate empty temporary config. It never invokes a shell, follows user CLI
config, searches PATH for a substitute engine, requests admin rights, changes
files, or uploads paths/results in analysis mode. File management is isolated in
`files.rs` and `file_ops.rs`. There is no telemetry or network feature in the GUI.

The Windows build carries the original engine inside the exe. Before each scan
it compares the copy in `%LOCALAPPDATA%\DustDesktop\engine` byte for byte with
the embedded engine, rewrites it if it differs, and holds it open read-only so
nothing can replace it until Dust has started. Copies left by other builds in
that folder are removed. A build without the embedded engine runs the `dust`
executable next to the app; keep the original, trusted engine there and do not
replace it with an untrusted executable.

Totals are *reported by Dust*, not a whole-drive free-space measurement. Actual
filesystem accounting depends on platform, filesystem, permissions, hard links
and sparse/compressed files. Directory metadata may count toward total. The
result limit restricts display, not traversal; the neutral remainder in the map contains other or undisplayed entries or directory metadata. Search results may contain both parent and child, so don't
sum them. Permissions failures can yield partial results; warnings are visible
and a failed/cancelled rescan retains the previous result. Symlinks are not
followed by default, and junction/reparse behavior during a scan remains Dust's own. Opening a cached leaf rejects symlinks/reparse points; browse explicitly if that is the intended target.
Non-Unicode output paths can be lossy in upstream JSON.

This is a community fork; original CLI copyright/license retained. The desktop
code is distributed under the same Apache-2.0 license.
