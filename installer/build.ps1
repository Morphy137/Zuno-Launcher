# Builds the release zuno.exe and the per-user installer:
#   target\release\bundle\nsis\Zuno_<version>_x64-setup.exe
# That file is the installer's window (crates/zuno-setup) with the NSIS package appended to it; the
# package holds zuno.exe and the same window without a package, which is the uninstaller.
# Needs NSIS 3 (makensis on PATH or in its default folder). Prints the installer's path.
param(
  # Package an existing target\release\zuno.exe instead of building it.
  [switch]$SkipBuild,
  # Another name for the registry keys, folders and shortcuts, to test it next to the installed Zuno.
  [ValidatePattern('^[A-Za-z0-9]+$')]
  [string]$Product = 'Zuno'
)
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $repoRoot 'target\release\zuno.exe'
$window = Join-Path $repoRoot 'target\release\zuno-setup.exe'

Push-Location $repoRoot
$previousProduct = $env:ZUNO_SETUP_PRODUCT
try {
  if (-not $SkipBuild) {
    cargo build --release -p zuno-app
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
  }
  # Seconds, and always matching this product name and version.
  $env:ZUNO_SETUP_PRODUCT = $Product
  cargo build --release -p zuno-setup
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
} finally {
  $env:ZUNO_SETUP_PRODUCT = $previousProduct
  Pop-Location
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
$out = Join-Path $outDir "${Product}_${version}_x64-setup.exe"
$package = Join-Path $outDir "${Product}-package.exe"

& $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DPRODUCT=$Product" "/DBINARY=$exe" "/DWINDOW=$window" "/DOUTFILE=$package" (Join-Path $PSScriptRoot 'zuno.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)" }

# [window][package][installed size: u64][package length: u64]["ZUNOPACK"], read by package.rs.
$packageBytes = [IO.File]::ReadAllBytes($package)
$installed = (Get-Item $exe).Length + (Get-Item $window).Length
$stream = [IO.File]::Create($out)
try {
  foreach ($part in [IO.File]::ReadAllBytes($window), $packageBytes, [BitConverter]::GetBytes([uint64]$installed),
    [BitConverter]::GetBytes([uint64]$packageBytes.LongLength), [Text.Encoding]::ASCII.GetBytes('ZUNOPACK')) {
    $stream.Write($part, 0, $part.Length)
  }
} finally {
  $stream.Dispose()
}
Remove-Item $package
$out
