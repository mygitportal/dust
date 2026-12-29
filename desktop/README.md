# Dust Desktop · v0.3

A small native, read-only desktop storage explorer for Windows, Linux and macOS.
The interface is Rust + egui/eframe; all disk accounting is performed by the
**original Dust executable** from this fork. The upstream CLI remains unchanged.

## Start

Keep `dust-desktop.exe` and `dust.exe` in the same folder on Windows (without
`.exe` on Linux/macOS). Launch Dust Desktop, choose a folder or drive (e.g.
`D:\`), and press **Scan folder**. You can also type a path directly. No elevation
is requested, and no scan happens until you press the button.

- Allocated disk usage vs apparent file length, with exact-byte JSON from Dust.
- Explorer layout with left-aligned paths, fixed size/share columns, sortable
  rows, a proportional interactive storage map, and an entry inspector.
- Search **displayed** descendants. Double-click a folder or press Enter on a
  selected row/treemap block to open it. Already displayed children open instantly;
  a folder at the display boundary is scanned only when opened. Files are never launched.
- Back/Forward (Alt+Left / Alt+Right), Up and breadcrumbs; Back/Forward restore
  the previous cached scan, path, selection and search, without re-scanning.
  Rescanning the same path does not add a duplicate Back step. History is bounded
  (48 locations and up to four older scan snapshots), local and session-only.
- System theme / dark / light, native system typography, compact collapsible
  scan options and adaptive table/map view. Ctrl+O opens the folder picker;
  Ctrl+F focuses search. Click or tab into an entry and press Enter to open
  displayed folders. The map is independent of search and shows current-folder sizes.
- Background scanning with elapsed time, cancellation, and visible errors.
- Depth and entry limit are adjustable; same-filesystem is enabled by default.
  Select a row to copy its path or scan it as a directory. No file changes.
  An entry without displayed children need not be a file; it may be a folder
  whose children were excluded by display limits.

## Build from source

Install stable Rust (edition 2024; tested with Rust 1.101.0). On Windows, use the
MSVC toolchain and install the Visual Studio C++ build tools/Windows SDK. From
this repository's root in PowerShell:

```powershell
.\desktop\Build-Desktop.ps1
```

The portable pair and Apache-2.0 license are written to `desktop/dist/`.
No installer, administrator rights, signing key, or extra runtime service is
required by the script. The normal MSVC runtime requirements of Dust apply.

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
navigation/search/sorting, proportional treemap layout, actual row-click, double-click, keyboard Enter and Alt+Left/Right in a headless egui context, bounded navigation history, responsive states, bounded output,
and a real Dust scan of a temporary directory with a space and `&` in its name.
See [DESIGN.md](DESIGN.md) for the design decisions. For headless visual QA,
set `DUST_PREVIEW_DIR` before the tests to export real egui mesh/texture data
using clearly synthetic fixture names. Optionally run the QA-only
`python desktop/tools/render-preview.py <DUST_PREVIEW_DIR>` (NumPy and Pillow)
to rasterize the draw data. The preview is not a Windows runtime test.

## Accuracy and safety

The GUI uses `dust -j -o b -p -P -c` with bounded depth/entry options and a
separate empty temporary config. It never invokes a shell, follows user CLI
config, searches PATH for a substitute engine, requests admin rights, deletes
files, or uploads paths/results. Keep the original, trusted sibling engine with
the GUI; do not replace it with an untrusted executable. There is no telemetry or
network feature in the GUI.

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
