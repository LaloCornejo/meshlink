# Build the meshlink Windows client and its NSIS installer.
#
# Run from any directory on the Windows PC:
#   powershell -ExecutionPolicy Bypass -File apps\windows\build.ps1
#
# The script builds the Rust engine first, then stages it for the Tauri
# sidecar, builds the frontend, and produces the installer.

[CmdletBinding()]
param(
    [switch]$DebugBuild,
    [switch]$NoInstaller
)

$ErrorActionPreference = "Stop"
$appDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Resolve-Path (Join-Path $appDir "..\..")
$triple = "x86_64-pc-windows-msvc"
$priorErrorAction = $ErrorActionPreference
$ErrorActionPreference = "Continue"
$rustcInfo = & rustc -vV 2>$null
$ErrorActionPreference = $priorErrorAction
foreach ($line in $rustcInfo) {
    if ($line -like "host:*") {
        $triple = $line.Substring(5).Trim()
    }
}
$engineName = "meshlinkd-$triple.exe"

Write-Host "meshlink Windows build" -ForegroundColor Cyan
Write-Host "  repo:   $repoRoot"
Write-Host "  app:    $appDir"
Write-Host "  mode:   $(if ($DebugBuild) { 'debug' } else { 'release' })"

Push-Location $repoRoot
try {
    Write-Host "`n[1/4] Building meshlinkd" -ForegroundColor Cyan
    if ($DebugBuild) {
        cargo build -p meshlinkd
        $buildProfile = "debug"
    } else {
        cargo build --release -p meshlinkd
        $buildProfile = "release"
    }
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build for meshlinkd failed with exit code $LASTEXITCODE"
    }

    $engine = Join-Path $repoRoot "target\$buildProfile\meshlinkd.exe"
    if (!(Test-Path $engine)) {
        throw "meshlinkd.exe was not produced at $engine"
    }

    Write-Host "`n[2/4] Staging the sidecar" -ForegroundColor Cyan
    $binDir = Join-Path $appDir "src-tauri\bin"
    New-Item -ItemType Directory -Force -Path $binDir | Out-Null
    Copy-Item $engine (Join-Path $binDir "meshlinkd.exe") -Force
    Copy-Item $engine (Join-Path $binDir $engineName) -Force

    Push-Location $appDir
    try {
        Write-Host "`n[3/4] Building the frontend" -ForegroundColor Cyan
        if (Test-Path "package-lock.json") {
            npm ci
        } else {
            npm install
        }
        if ($LASTEXITCODE -ne 0) {
            throw "npm install failed with exit code $LASTEXITCODE"
        }
        npm run build
        if ($LASTEXITCODE -ne 0) {
            throw "frontend build failed with exit code $LASTEXITCODE"
        }

        Write-Host "`n[4/4] Building the Tauri app" -ForegroundColor Cyan
        if ($NoInstaller) {
            if ($DebugBuild) {
                npx tauri build --no-bundle --debug
            } else {
                npx tauri build --no-bundle
            }
        } else {
            if ($DebugBuild) {
                npx tauri build --bundles nsis --debug
            } else {
                npx tauri build --bundles nsis
            }
        }
        if ($LASTEXITCODE -ne 0) {
            throw "tauri build failed with exit code $LASTEXITCODE"
        }

        $exe = Join-Path $appDir "src-tauri\target\$buildProfile\meshlink.exe"
        if (Test-Path $exe) {
            Copy-Item $engine (Join-Path (Split-Path $exe) "meshlinkd.exe") -Force
        }

        Write-Host "`nBuild complete." -ForegroundColor Green
        if (Test-Path $exe) {
            Write-Host "  app: $exe"
        }
        if (!$NoInstaller) {
            $bundle = Join-Path $appDir "src-tauri\target\$buildProfile\bundle\nsis"
            if (Test-Path $bundle) {
                Get-ChildItem $bundle -Filter "*.exe" | ForEach-Object {
                    Write-Host "  installer: $($_.FullName)"
                }
            }
        }
    } finally {
        Pop-Location
    }
} finally {
    Pop-Location
}
