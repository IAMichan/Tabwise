# Installs Tabwise for the current user: %LOCALAPPDATA%\Programs\Tabwise, a Start menu shortcut, start at sign-in.
# No administrator rights needed. Run from the repository (after `cargo build --release` in native/) or next to tabwise.exe.
#   powershell -ExecutionPolicy Bypass -File native\scripts\install-windows.ps1 [-Uninstall]
param([switch]$Uninstall)
$ErrorActionPreference = "Stop"

$target = Join-Path $env:LOCALAPPDATA "Programs\Tabwise"
$shortcut = Join-Path ([Environment]::GetFolderPath("Programs")) "Tabwise.lnk"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

$running = @(Get-Process tabwise -ErrorAction SilentlyContinue) + @(Get-Process llama-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "*Tabwise*" })
$running | Stop-Process -Force -ErrorAction SilentlyContinue
$running | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

if ($Uninstall) {
    Remove-Item $target -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $shortcut -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path $run -Name "Tabwise" -ErrorAction SilentlyContinue
    Write-Host "Tabwise is removed. Models and settings stay in $env:LOCALAPPDATA\Tabwise and $env:APPDATA\Tabwise."
    return
}

$candidates = @(
    (Join-Path $PSScriptRoot "..\target\release\tabwise.exe"),
    (Join-Path $PSScriptRoot "tabwise.exe"),
    (Join-Path (Get-Location) "tabwise.exe")
)
$source = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $source) { throw "tabwise.exe not found; build it first: cargo build --release (in native/)" }

New-Item -ItemType Directory -Force $target | Out-Null
Copy-Item $source (Join-Path $target "tabwise.exe") -Force
$exe = Join-Path $target "tabwise.exe"

$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = $exe
$link.WorkingDirectory = $target
$link.Description = "Tabwise: suggesties terwijl je typt"
$link.Save()

Set-ItemProperty -Path $run -Name "Tabwise" -Value "`"$exe`""
Start-Process $exe
Write-Host "Tabwise is installed in $target and running (tray icon, bottom right)."
