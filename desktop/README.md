# Dust Desktop · v0.1

A small native, read-only desktop storage explorer for Windows, Linux and macOS.
The interface is Rust + egui/eframe; all disk accounting is performed by the
**original Dust executable** from this fork. The upstream CLI remains unchanged.

## Start

Keep `dust-desktop.exe` and `dust.exe` in the same folder on Windows (without
`.exe` on Linux/macOS). Launch Dust Desktop, choose a folder or drive (e.g.
`D:\`), and press **Scan now**. You can also type a path directly. No elevation
is requested, and no scan happens until you press the button.

- Allocated disk usage vs apparent file length, with exact-byte JSON from Dust.
- Largest-first table, segments showing the largest direct children, and search
  through the **displayed** descendants. Double-click a branch to navigate;
  Root/Up or breadcrumbs return to a parent.
- Background scanning with elapsed time, cancellation, and visible errors.
- Light/dark themes. Depth and entry limit are adjustable; same-filesystem is
  enabled by default. Select a row to copy its path or scan it as a directory.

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
navigation/search, the egui layout in a headless context, bounded output, and a
real Dust scan of a temporary directory with a space and `&` in its name.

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
result limit restricts display, not traversal; grey segments contain other or
undisplayed entries. Search results may contain both parent and child, so don't
sum them. Permissions failures can yield partial results; warnings are visible
and a failed/cancelled rescan retains the previous result. Symlinks are not
followed by default, and junction/reparse behavior remains Dust's own.
Non-Unicode output paths can be lossy in upstream JSON.

This is a community fork; original CLI copyright/license retained. The desktop
code is distributed under the same Apache-2.0 license.
