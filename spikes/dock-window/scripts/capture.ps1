<#
.SYNOPSIS
  Captures the top-centre of the primary screen for each backdrop variant (dock shown) and the
  hidden micro notch. PNGs go to -Out (default: %TEMP%\zuno-dock-captures).
#>
param(
    [string]$Exe = "$PSScriptRoot/../src-tauri/target/release/zuno-dock-spike.exe",
    [string]$Out = (Join-Path $env:TEMP 'zuno-dock-captures'),
    [string[]]$Backdrops = @('none', 'mica', 'acrylic', 'blur', 'tabbed'),
    [string]$Suffix = '',
    [hashtable]$Env = @{}
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/input.ps1"
[Spike.Input]::Init()
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force $Out | Out-Null

function Save-Top([string]$Name, [int]$W, [int]$H) {
    $x = [int](([Spike.Input]::ScreenWidth() - $W) / 2)
    $bmp = New-Object System.Drawing.Bitmap $W, $H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, 0, 0, 0, $bmp.Size)
    $g.Dispose(); $bmp.Save((Join-Path $Out "$Name.png")); $bmp.Dispose()
}

$k = [Spike.Input]::Scale()
foreach ($b in $Backdrops) {
    $psi = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe)); $psi.UseShellExecute = $false
    $psi.Environment['ZUNO_START'] = 'shown'; $psi.Environment['ZUNO_BACKDROP'] = $b
    foreach ($key in $Env.Keys) { $psi.Environment[$key] = $Env[$key] }
    $p = [Diagnostics.Process]::Start($psi)
    try {
        Start-Sleep -Seconds 3
        $gap = @([int]([Spike.Input]::ScreenWidth() / 2 - 231 * $k), [int](20 * $k))
        "$b shoulder gap -> " + [Spike.Input]::RootAt($gap[0], $gap[1])
        Save-Top "dock-$b$Suffix" ([int](560 * $k)) ([int](90 * $k))
        if ($b -eq 'none') {
            [Spike.Input]::Hotkey(); Start-Sleep -Seconds 1
            Save-Top 'notch' ([int](120 * $k)) ([int](16 * $k))
        }
    } finally { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 500
}
Get-ChildItem $Out | Select-Object -ExpandProperty FullName
