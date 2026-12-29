# Run from anywhere. An installed Rust/MSVC toolchain is required.
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    cargo build --locked --release --bin dust
    if ($LASTEXITCODE -ne 0) { throw 'Dust engine build failed' }
    cargo build --locked --release --manifest-path desktop/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'Dust Desktop build failed' }
    $Dist = Join-Path $PSScriptRoot 'dist'
    New-Item -ItemType Directory -Path $Dist -Force | Out-Null
    Copy-Item 'target/release/dust.exe' $Dist -ErrorAction Stop
    Copy-Item 'desktop/target/release/dust-desktop.exe' $Dist -ErrorAction Stop
    Copy-Item 'LICENSE' $Dist -ErrorAction Stop
    Write-Host "Build complete: $Dist"
    Get-FileHash (Join-Path $Dist '*.exe') -Algorithm SHA256
} finally { Pop-Location }
