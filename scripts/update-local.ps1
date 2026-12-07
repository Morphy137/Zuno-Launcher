$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$appDir = Join-Path $repoRoot 'app'
$nsisDir = Join-Path $repoRoot 'target\release\bundle\nsis'

Push-Location $appDir
try {
  npx tauri build
  if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
  }
} finally {
  Pop-Location
}

$installer = Get-ChildItem -Path $nsisDir -Filter 'Zuno_*_x64-setup.exe' |
  Sort-Object LastWriteTime -Descending |
  Select-Object -First 1

if (-not $installer) {
  throw "NSIS installer not found in $nsisDir"
}

$running = Get-Process -Name 'zuno' -ErrorAction SilentlyContinue
if ($running) {
  Write-Host 'Stopping running Zuno process...'
  $running | Stop-Process -Force -ErrorAction SilentlyContinue
  $deadline = (Get-Date).AddSeconds(5)
  while ((Get-Process -Name 'zuno' -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 150
  }
}

Write-Host "Running silent in-place update: $($installer.FullName)"
$proc = Start-Process -FilePath $installer.FullName -ArgumentList '/S', '/UPDATE', '/R' -PassThru
if (-not $proc.WaitForExit(20000)) {
  Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  throw 'Installer timed out after 20 s'
}
if ($proc.ExitCode -ne 0) {
  throw "Installer failed with exit code $($proc.ExitCode)"
}

$built = Get-Item (Join-Path $repoRoot 'target\release\zuno.exe')
$installed = Get-Item (Join-Path $env:LOCALAPPDATA 'Zuno\zuno.exe')
# Tauri patches the 3-byte bundle-type marker (UNK -> NSS) inside the packaged copy, so match size and mtime.
if ($built.Length -ne $installed.Length -or [Math]::Abs(($built.LastWriteTimeUtc - $installed.LastWriteTimeUtc).TotalSeconds) -ge 30) {
  throw "Installed binary verification failed: $($installed.FullName)"
}
Write-Host "Updated in-place successfully: $($installed.FullName)"
