# Recreates vendor/gpui-pre-windows: the crates.io source of gpui-pre-windows 0.3.16 plus
# patches/gpui-pre-windows-idle.patch (vsync loop sleeps without frame demand). Run once
# after `cargo fetch`, before building.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$src = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src\*\gpui-pre-windows-0.3.16" | Select-Object -First 1
if (-not $src) { throw 'Run `cargo fetch` first (gpui-pre-windows 0.3.16 not in the cargo registry).' }
$dst = Join-Path $root 'vendor\gpui-pre-windows'
if (Test-Path $dst) { Remove-Item $dst -Recurse -Force }
New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
Copy-Item $src.FullName $dst -Recurse
git -C $dst apply --unsafe-paths --directory=. -p1 (Join-Path $root 'patches\gpui-pre-windows-idle.patch')
