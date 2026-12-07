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

Write-Host "Running in-place update: $($installer.FullName)"
$proc = Start-Process -FilePath $installer.FullName -ArgumentList '/P', '/UPDATE', '/R' -Wait -PassThru
exit $proc.ExitCode
