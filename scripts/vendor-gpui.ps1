# Rebuilds vendor/gpui-pre-windows: the crates.io source of gpui-pre-windows (version pinned in
# Cargo.toml) plus every patches/gpui-pre-windows-*.patch, applied in name order.
#
#   ./scripts/vendor-gpui.ps1          # regenerate vendor/gpui-pre-windows
#   ./scripts/vendor-gpui.ps1 -Check   # fail if the committed copy differs from source + patches
#
# The vendored copy is committed so every cargo command works without running this script; run it
# after changing a patch or the GPUI pin, and commit the result together with the patch.
param([switch]$Check)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$version = '0.3.16'
$name = "gpui-pre-windows-$version"

$src = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src\*\$name" -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $src) {
    # The [patch] entry hides the registry crate from `cargo fetch`, so download it directly.
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "zuno-vendor-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $tmp | Out-Null
    $crate = Join-Path $tmp "$name.crate"
    Invoke-WebRequest "https://static.crates.io/crates/gpui-pre-windows/$name.crate" -OutFile $crate
    tar -xzf $crate -C $tmp
    $src = Get-Item (Join-Path $tmp $name)
}

$out = if ($Check) { Join-Path ([IO.Path]::GetTempPath()) "zuno-vendor-check-$([Guid]::NewGuid())" } else { Join-Path $root 'vendor\gpui-pre-windows' }
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force (Split-Path $out) | Out-Null
Copy-Item $src.FullName $out -Recurse
# Registry bookkeeping, not crate source.
Remove-Item (Join-Path $out '.cargo-ok'), (Join-Path $out '.cargo_vcs_info.json') -ErrorAction SilentlyContinue

foreach ($patch in Get-ChildItem (Join-Path $root 'patches\gpui-pre-windows-*.patch') | Sort-Object Name) {
    git -c core.autocrlf=false -C $out apply --unsafe-paths --directory=. -p1 $patch.FullName
    if ($LASTEXITCODE -ne 0) { throw "$($patch.Name) does not apply to $name" }
}

if ($Check) {
    git -c core.autocrlf=false -c core.safecrlf=false diff --no-index --stat (Join-Path $root 'vendor\gpui-pre-windows') $out
    $differs = $LASTEXITCODE -ne 0
    Remove-Item $out -Recurse -Force
    if ($differs) { throw 'vendor/gpui-pre-windows differs from crates.io source + patches: run scripts/vendor-gpui.ps1' }
    Write-Host 'vendor/gpui-pre-windows matches crates.io source + patches'
}
