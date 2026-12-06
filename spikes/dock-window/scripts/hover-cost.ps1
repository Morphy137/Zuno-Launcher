<#
.SYNOPSIS
  Compares the CPU cost of the two hover detectors while the mouse moves away from the edge
  (~1000 synthetic moves/s in the middle of the screen), dock hidden.
#>
param(
    [string]$Exe = "$PSScriptRoot/../src-tauri/target/release/zuno-dock-spike.exe",
    [int]$Ms = 10000
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/input.ps1"
[Spike.Input]::Init()
[Spike.Input+POINT]$saved = New-Object Spike.Input+POINT
[void][Spike.Input]::GetCursorPos([ref]$saved)

foreach ($mode in 'hotzone', 'llhook') {
    $psi = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe)); $psi.UseShellExecute = $false
    $psi.Environment['ZUNO_HOVER'] = $mode
    $p = [Diagnostics.Process]::Start($psi)
    try {
        Start-Sleep -Seconds 5
        [Spike.Input]::MoveTo([int]([Spike.Input]::ScreenWidth() / 2), [int]([Spike.Input]::ScreenHeight() / 2))
        $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalMilliseconds
        [Spike.Input]::Jiggle(0, 0, $Ms)
        $p.Refresh(); $c1 = $p.TotalProcessorTime.TotalMilliseconds
        '{0,-8} host CPU while mouse moves: {1:N1} ms over {2} s ({3:N3} % of one core)' -f $mode, ($c1 - $c0), ($Ms / 1000), (($c1 - $c0) / $Ms * 100)
    } finally { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
[Spike.Input]::MoveTo($saved.X, $saved.Y)
