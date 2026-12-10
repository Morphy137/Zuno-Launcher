# Builds Zuno and its installer, then updates the installed copy in place
# (%LOCALAPPDATA%\Zuno by default; a Tauri-era install is upgraded the same way).
# The installer closes the running Zuno, keeps the config and starts Zuno again.
param(
  # Package the existing target\release\zuno.exe instead of building it.
  [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$installer = & (Join-Path $repoRoot 'installer\build.ps1') -SkipBuild:$SkipBuild | Select-Object -Last 1
if (-not $installer -or -not (Test-Path $installer)) {
  throw 'installer not built'
}

Write-Host "Running silent in-place update: $installer"
$proc = Start-Process -FilePath $installer -ArgumentList '/S', '/UPDATE', '/R' -PassThru
if (-not $proc.WaitForExit(60000)) {
  Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  throw 'Installer timed out after 60 s'
}
if ($proc.ExitCode -ne 0) {
  throw "Installer failed with exit code $($proc.ExitCode)"
}

$installDir = (Get-ItemProperty -Path 'HKCU:\Software\Zuno\Zuno' -ErrorAction SilentlyContinue).'(default)'
if (-not $installDir) { $installDir = Join-Path $env:LOCALAPPDATA 'Zuno' }
$built = Join-Path $repoRoot 'target\release\zuno.exe'
$installed = Join-Path $installDir 'zuno.exe'
if ((Get-FileHash $built).Hash -ne (Get-FileHash $installed).Hash) {
  throw "Installed binary differs from the build: $installed"
}
Write-Host "Updated in place: $installed"
