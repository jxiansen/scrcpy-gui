# Build the release binary and replace the installed copy, so the Start menu
# shortcut opens the current build.
#   pwsh scripts/install_local.ps1 [-InstallDir <path>]
param(
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\ScrcpyGUI"
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
cargo build --release -p scrcpy-gui
if ($LASTEXITCODE -ne 0) { throw 'release build failed' }
Get-Process scrcpy-gui -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item target/release/scrcpy-gui.exe (Join-Path $InstallDir 'scrcpy-gui.exe') -Force
Write-Host "Installed to $InstallDir"
