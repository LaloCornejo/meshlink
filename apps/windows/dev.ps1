# Run the Windows client from source with a debug meshlinkd sidecar.
#
#   powershell -ExecutionPolicy Bypass -File apps\windows\dev.ps1
#
# Run this inside the normal interactive desktop session. A service session
# cannot inject input.

[CmdletBinding()]
param(
    [switch]$SkipEngine
)

$ErrorActionPreference = "Stop"
$appDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Resolve-Path (Join-Path $appDir "..\..")
$triple = "x86_64-pc-windows-msvc"
$rustcInfo = rustc -vV 2>$null
foreach ($line in $rustcInfo) {
    if ($line -like "host:*") {
        $triple = $line.Substring(5).Trim()
    }
}

Push-Location $repoRoot
try {
    if (!$SkipEngine) {
        Write-Host "Building meshlinkd (debug)" -ForegroundColor Cyan
        cargo build -p meshlinkd
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build for meshlinkd failed with exit code $LASTEXITCODE"
        }

        $engine = Join-Path $repoRoot "target\debug\meshlinkd.exe"
        $binDir = Join-Path $appDir "src-tauri\bin"
        New-Item -ItemType Directory -Force -Path $binDir | Out-Null
        Copy-Item $engine (Join-Path $binDir "meshlinkd.exe") -Force
        Copy-Item $engine (Join-Path $binDir "meshlinkd-$triple.exe") -Force
    }
} finally {
    Pop-Location
}

Push-Location $appDir
try {
    if (!(Test-Path "node_modules")) {
        if (Test-Path "package-lock.json") {
            npm ci
        } else {
            npm install
        }
        if ($LASTEXITCODE -ne 0) {
            throw "npm install failed with exit code $LASTEXITCODE"
        }
    }
    npx tauri dev
    if ($LASTEXITCODE -ne 0) {
        throw "tauri dev failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}
