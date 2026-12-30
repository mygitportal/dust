# Run from anywhere. An installed Rust/MSVC toolchain is required.
# Output: dist\dust-desktop.exe, one portable file with the Dust engine inside.
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
$Flags = $env:RUSTFLAGS
try {
    # Link the C runtime statically so the app needs no Visual C++ Redistributable.
    # An explicit --target keeps the flag off build scripts and the normal target\release cache.
    $Target = (rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value
    $env:RUSTFLAGS = "$Flags -C target-feature=+crt-static".Trim()
    cargo build --locked --release --target $Target --bin dust
    if ($LASTEXITCODE -ne 0) { throw 'Dust engine build failed' }
    $env:DUST_ENGINE_BIN = Join-Path $Root "target/$Target/release/dust.exe"
    cargo build --locked --release --target $Target --manifest-path desktop/Cargo.toml --features bundled-engine
    if ($LASTEXITCODE -ne 0) { throw 'Dust Desktop build failed' }
    $Dist = Join-Path $PSScriptRoot 'dist'
    New-Item -ItemType Directory -Path $Dist -Force | Out-Null
    # Older builds placed the engine here as a second file. It is inside the app now.
    Remove-Item (Join-Path $Dist 'dust.exe') -ErrorAction SilentlyContinue
    Copy-Item "desktop/target/$Target/release/dust-desktop.exe" $Dist -ErrorAction Stop
    Copy-Item 'LICENSE' $Dist -ErrorAction Stop
    $Exe = Join-Path $Dist 'dust-desktop.exe'
    $Hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($Exe))).Replace('-', '')
    Write-Host "Build complete: $Exe"
    Write-Host "SHA256: $Hash"
} finally {
    $env:RUSTFLAGS = $Flags
    Remove-Item Env:DUST_ENGINE_BIN -ErrorAction SilentlyContinue
    Pop-Location
}
