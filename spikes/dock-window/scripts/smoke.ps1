<#
.SYNOPSIS
  Functional checks for the dock spike with synthetic input: click-through probes, hover reveal,
  auto-hide, non-activation, fullscreen suppression. Briefly moves the real mouse cursor.
#>
param(
    [string]$Exe = "$PSScriptRoot/../src-tauri/target/release/zuno-dock-spike.exe",
    [hashtable]$Env = @{}
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/input.ps1"
[Spike.Input]::Init()
Add-Type -AssemblyName System.Windows.Forms

$k = [Spike.Input]::Scale()
$cx = [int]([Spike.Input]::ScreenWidth() / 2)
$log = Join-Path $env:TEMP 'zuno-dock-spike.log'
function P([double]$x, [double]$y) { @([int]($cx + $x * $k), [int]($y * $k)) }
function Probe($name, $pt) { '{0,-34} ({1},{2}) -> {3}' -f $name, $pt[0], $pt[1], [Spike.Input]::RootAt($pt[0], $pt[1]) }

[Spike.Input+POINT]$saved = New-Object Spike.Input+POINT
[void][Spike.Input]::GetCursorPos([ref]$saved)
$psi = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe)); $psi.UseShellExecute = $false
foreach ($key in $Env.Keys) { $psi.Environment[$key] = $Env[$key] }
$p = [Diagnostics.Process]::Start($psi)
try {
    [Spike.Input]::MoveTo($cx, 400)
    Start-Sleep -Seconds 5
    "scale $k, centre x $cx"
    '--- hidden'
    Probe 'notch body' (P 0 6)
    Probe 'edge band, beside notch' (P -200 0)
    Probe 'below band, beside notch' (P -200 5)

    '--- hover reveal + leave'
    $fg = [Spike.Input]::GetForegroundWindow()
    $pt = P 0 0; [Spike.Input]::MoveTo($pt[0], $pt[1])
    Start-Sleep -Milliseconds 600
    Probe 'body centre' (P 0 32)
    Probe 'shoulder gap (logical 3,20)' (P -231 20)
    Probe 'bottom pad below shadow' (P 0 70)
    Probe 'outer corner gap (logical 1,63)' (P -233 63)
    $pt = P 0 32; [Spike.Input]::MoveTo($pt[0], $pt[1]); [Spike.Input]::Click()
    Start-Sleep -Milliseconds 300
    'foreground unchanged after click on dock: {0} ({1})' -f ([Spike.Input]::GetForegroundWindow() -eq $fg), [Spike.Input]::Describe([Spike.Input]::GetForegroundWindow())
    [Spike.Input]::MoveTo($cx, 400)
    Start-Sleep -Milliseconds 900
    Probe 'body centre after leaving' (P 0 32)

    '--- fullscreen window in front'
    $form = New-Object System.Windows.Forms.Form
    $form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.BackColor = 'Black'
    $form.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $form.Show(); $form.Activate()
    for ($i = 0; $i -lt 20; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 50 }
    Probe 'notch body while fullscreen' (P 0 6)
    $form.Close()
    for ($i = 0; $i -lt 10; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 50 }
    Start-Sleep -Milliseconds 500
    Probe 'notch body after fullscreen' (P 0 6)
} finally {
    [Spike.Input]::MoveTo($saved.X, $saved.Y)
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
}
'--- log'
Get-Content $log
