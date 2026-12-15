$ErrorActionPreference = 'Stop'
$env:PATH = 'C:\Users\Lalo\.cargo-local\bin;' + $env:PATH
$env:CARGO_HOME = 'C:\Users\Lalo\.cargo-local'
$env:RUSTUP_HOME = 'C:\Users\Lalo\.rustup-local'

$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repo
cargo build --release -p meshlinkd
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Set-Location (Join-Path $repo 'apps\windows-gpui')
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item (Join-Path $repo 'target\release\meshlinkd.exe') (Join-Path $PSScriptRoot 'target\release\meshlinkd.exe') -Force

$makensis = 'C:\Users\Lalo\AppData\Local\tauri\NSIS\makensis.exe'
if (Test-Path $makensis) {
    Push-Location (Join-Path $PSScriptRoot 'installer')
    & $makensis meshlink.nsi
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) { exit $code }
    New-Item -ItemType Directory -Force -Path (Join-Path $PSScriptRoot 'dist') | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'installer\meshlink_0.1.0_x64-setup.exe') (Join-Path $PSScriptRoot 'dist\meshlink_0.1.0_x64-setup.exe') -Force
}
