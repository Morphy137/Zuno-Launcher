# Builds the release zuno.exe and the per-user NSIS installer:
#   target\release\bundle\nsis\Zuno_<version>_x64-setup.exe
# Needs NSIS 3 (makensis on PATH or in its default folder). Prints the installer's path.
param(
  # Package an existing target\release\zuno.exe instead of building it.
  [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $repoRoot 'target\release\zuno.exe'

if (-not $SkipBuild) {
  Push-Location $repoRoot
  try {
    cargo build --release -p zuno-app
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
  } finally {
    Pop-Location
  }
}
if (-not (Test-Path $exe)) { throw "$exe not found" }

# The workspace version ([workspace.package] in Cargo.toml) is the product version.
$manifest = Get-Content (Join-Path $repoRoot 'Cargo.toml') -Raw
if ($manifest -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"(\d+\.\d+\.\d+)"') {
  throw 'workspace version not found in Cargo.toml'
}
$version = $Matches[1]

$makensis = Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $makensis) {
  $makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'
}
if (-not (Test-Path $makensis)) { throw 'makensis not found: install NSIS 3' }

$outDir = Join-Path $repoRoot 'target\release\bundle\nsis'
New-Item -ItemType Directory -Force $outDir | Out-Null
$out = Join-Path $outDir "Zuno_${version}_x64-setup.exe"

& $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DBINARY=$exe" "/DOUTFILE=$out" (Join-Path $PSScriptRoot 'zuno.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)" }
$out
