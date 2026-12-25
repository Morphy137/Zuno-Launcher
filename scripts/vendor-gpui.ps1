# Rebuilds the patched GPUI crates in vendor/: the crates.io source of each one (version pinned in
# Cargo.toml) plus every patches/<crate>-*.patch, applied in name order.
#
#   ./scripts/vendor-gpui.ps1          # regenerate vendor/gpui-pre-windows and vendor/gpui-pre-d3d11
#   ./scripts/vendor-gpui.ps1 -Check   # fail if a committed copy differs from source + patches
#
# The vendored copies are committed so every cargo command works without running this script; run it
# after changing a patch or the GPUI pin, and commit the result together with the patch.
param([switch]$Check)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$version = '0.3.16'

function Build-Vendored([string]$crateName) {
    $name = "$crateName-$version"
    $src = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src\*\$name" -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $src) {
        # The [patch] entry hides the registry crate from `cargo fetch`, so download it directly.
        $tmp = Join-Path ([IO.Path]::GetTempPath()) "zuno-vendor-$([Guid]::NewGuid())"
        New-Item -ItemType Directory $tmp | Out-Null
        $crate = Join-Path $tmp "$name.crate"
        Invoke-WebRequest "https://static.crates.io/crates/$crateName/$name.crate" -OutFile $crate
        tar -xzf $crate -C $tmp
        $src = Get-Item (Join-Path $tmp $name)
    }

    # Patched outside the repository: inside one, `git apply` silently skips every file it does not track there.
    $committed = Join-Path $root "vendor\$crateName"
    $out = Join-Path ([IO.Path]::GetTempPath()) "zuno-vendor-$([Guid]::NewGuid())"
    Copy-Item $src.FullName $out -Recurse
    # Registry bookkeeping, not crate source.
    Remove-Item (Join-Path $out '.cargo-ok'), (Join-Path $out '.cargo_vcs_info.json') -ErrorAction SilentlyContinue

    foreach ($patch in Get-ChildItem (Join-Path $root "patches\$crateName-*.patch") | Sort-Object Name) {
        git -c core.autocrlf=false -C $out apply --unsafe-paths --directory=. -p1 $patch.FullName
        if ($LASTEXITCODE -ne 0) { throw "$($patch.Name) does not apply to $name" }
    }

    if ($Check) {
        git -c core.autocrlf=false -c core.safecrlf=false diff --no-index --stat $committed $out
        $differs = $LASTEXITCODE -ne 0
        Remove-Item $out -Recurse -Force
        if ($differs) { throw "vendor/$crateName differs from crates.io source + patches: run scripts/vendor-gpui.ps1" }
        Write-Host "vendor/$crateName matches crates.io source + patches"
    } else {
        if (Test-Path $committed) { Remove-Item $committed -Recurse -Force }
        Copy-Item $out $committed -Recurse
        Remove-Item $out -Recurse -Force
    }
}

foreach ($crateName in 'gpui-pre-windows', 'gpui-pre-d3d11') { Build-Vendored $crateName }
