<#
.SYNOPSIS
  Measures the GPUI spike like docs/mvp.md: private working set of the whole process tree
  (Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate), CPU time over idle windows,
  hotkey -> first dock pixels on screen, and the in-app timing log.
.EXAMPLE
  ./scripts/measure.ps1 -Idle 45 > results.txt
#>
param(
    [string]$Exe = "$PSScriptRoot/../target/release/spike-gpui.exe",
    [int]$Idle = 45,
    [switch]$AllOpenOnly
)
$ErrorActionPreference = 'Stop'
$Log = Join-Path $env:TEMP 'zuno-gpui-spike.log'

Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Diagnostics;
public static class Probe {
  [StructLayout(LayoutKind.Sequential)] struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct MI { public int dx, dy; public int data; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct U { [FieldOffset(0)] public KI ki; [FieldOffset(0)] public MI mi; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public U u; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int s);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  static void K(ushort vk, bool up) { var i = new INPUT { type = 1 }; i.u.ki.vk = vk; i.u.ki.flags = up ? 2u : 0u; SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))); }
  public static void Init() { SetProcessDpiAwarenessContext(new IntPtr(-4)); }
  public static void Combo(char c) { K(0x11,false); K(0x12,false); K((ushort)c,false); K((ushort)c,true); K(0x12,true); K(0x11,true); }
  public static void Wheel(int x, int y, int notches) {
    SetCursorPos(x, y);
    for (int n = 0; n < Math.Abs(notches); n++) {
      var i = new INPUT { type = 0 }; i.u.mi.flags = 0x0800; i.u.mi.data = notches > 0 ? -120 : 120;
      SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))); System.Threading.Thread.Sleep(30);
    }
  }
  // Presses the hotkey and polls a screen pixel until it changes: hotkey -> first pixels.
  public static double Reveal(char c, int x, int y) {
    var dc = GetDC(IntPtr.Zero); uint before = GetPixel(dc, x, y);
    var sw = Stopwatch.StartNew(); Combo(c);
    while (sw.ElapsedMilliseconds < 1000) { if (GetPixel(dc, x, y) != before) return sw.Elapsed.TotalMilliseconds; }
    return -1;
  }
}
'@
[Probe]::Init()

# Children must be younger than their parent: a recycled PID would otherwise adopt the
# orphans of a dead process (seen once: 825 MB "tree" from an unrelated app).
function Get-Tree([int]$RootId) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, CreationDate
    $born = @{}; $all | ForEach-Object { $born[[int]$_.ProcessId] = $_.CreationDate }
    $ids = [System.Collections.Generic.List[int]]::new(); $ids.Add($RootId)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        $all | Where-Object { $_.ParentProcessId -eq $ids[$i] -and $_.CreationDate -ge $born[$ids[$i]] } | ForEach-Object { $ids.Add([int]$_.ProcessId) }
    }
    $ids
}

function Get-Ws([int]$RootId) {
    $ids = Get-Tree $RootId
    $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess }
    [math]::Round((($perf | Measure-Object WorkingSetPrivate -Sum).Sum) / 1MB, 1)
}

function Get-CpuMs([int]$RootId, [int]$Seconds) {
    $ids = Get-Tree $RootId
    $sum = { ($ids | ForEach-Object { (Get-Process -Id $_ -ErrorAction SilentlyContinue).TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum }
    $c0 = & $sum; Start-Sleep -Seconds $Seconds; $c1 = & $sum
    [math]::Round($c1 - $c0, 0)
}

function Start-Spike([string]$Arguments) {
    Remove-Item $Log -ErrorAction SilentlyContinue
    Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList $Arguments -PassThru
}

function Stop-Spike($p) { [Probe]::Combo('Q'); Start-Sleep -Milliseconds 800; if (!$p.HasExited) { Stop-Process -Id $p.Id -Force } ; Start-Sleep 1 }

function Out-Row([string]$Scenario, [string]$Metric, $Value) { [pscustomobject]@{ Scenario = $Scenario; Metric = $Metric; Value = $Value } }

$rows = @()
if (-not $AllOpenOnly) {

# 1. Dock + hidden hub (Zuno's resting state): cold start, memory, idle CPU, reveal latency.
$p = Start-Spike '--hub-hidden'
Start-Sleep -Seconds 10
$rows += Out-Row 'dock+hub hidden' 'private WS 10 s (MB)' (Get-Ws $p.Id)
$rows += Out-Row 'dock+hub hidden' "CPU over $Idle s, collapsed (ms)" (Get-CpuMs $p.Id $Idle)
$rows += Out-Row 'dock+hub hidden' 'private WS ~60 s (MB)' (Get-Ws $p.Id)
$reveal = foreach ($n in 1..8) { $ms = [Probe]::Reveal('G', 960, 14); Start-Sleep -Milliseconds 700; [Probe]::Combo('G'); Start-Sleep -Milliseconds 700; $ms }
$rows += Out-Row 'dock+hub hidden' 'hotkey -> first dock pixels (ms, 8 runs)' (($reveal | ForEach-Object { '{0:N1}' -f $_ }) -join ' ')
[Probe]::Combo('G'); Start-Sleep -Seconds 1
$rows += Out-Row 'dock+hub hidden' "CPU over $Idle s, dock expanded untouched (ms)" (Get-CpuMs $p.Id $Idle)
[Probe]::Combo('G'); Start-Sleep -Seconds 1
# Hub: show, scroll, hide.
$show = foreach ($n in 1..3) { $ms = [Probe]::Reveal('H', 960, 700); Start-Sleep -Milliseconds 800; [Probe]::Combo('H'); Start-Sleep -Milliseconds 800; $ms }
$rows += Out-Row 'dock+hub hidden' 'hotkey -> first hub pixels (ms, 3 runs)' (($show | ForEach-Object { '{0:N1}' -f $_ }) -join ' ')
[Probe]::Combo('H'); Start-Sleep -Seconds 1
[Probe]::Wheel(960, 600, 25); [Probe]::Wheel(960, 600, -25)
Start-Sleep -Seconds 2
$rows += Out-Row 'dock+hub hidden' 'private WS, hub shown + scrolled (MB)' (Get-Ws $p.Id)
$rows += Out-Row 'dock+hub hidden' "CPU over $Idle s, hub shown untouched (ms)" (Get-CpuMs $p.Id $Idle)
[Probe]::Combo('H'); Start-Sleep -Seconds 2
$rows += Out-Row 'dock+hub hidden' 'private WS right after hub hidden (MB)' (Get-Ws $p.Id)
Start-Sleep -Seconds 58
$rows += Out-Row 'dock+hub hidden' 'private WS 1 min after hub hidden (MB)' (Get-Ws $p.Id)
$rows += Out-Row 'dock+hub hidden' 'in-app log' ((Get-Content $Log | Where-Object { $_ -match 'first_frame|anim|start|show_to' } | Select-Object -First 8) -join ' | ')
Stop-Spike $p

# 2. Hub shown at start: cold start to first hub paint.
$p = Start-Spike '--hub'
Start-Sleep -Seconds 4
$rows += Out-Row 'dock+hub shown at start' 'in-app log' ((Get-Content $Log | Where-Object { $_ -match 'first_frame' }) -join ' | ')
$rows += Out-Row 'dock+hub shown at start' 'private WS 4 s (MB)' (Get-Ws $p.Id)
Stop-Spike $p

# 3. Desktop widgets: per-widget memory and CPU, static and with one ticking every second.
foreach ($n in 0, 1, 5, 10) {
    $p = Start-Spike "--hub-hidden --widgets $n"
    Start-Sleep -Seconds 10
    $rows += Out-Row "widgets=$n static" 'private WS (MB)' (Get-Ws $p.Id)
    $rows += Out-Row "widgets=$n static" "CPU over $Idle s (ms)" (Get-CpuMs $p.Id $Idle)
    Stop-Spike $p
}
foreach ($n in 1, 10) {
    $p = Start-Spike "--hub-hidden --widgets $n --tick"
    Start-Sleep -Seconds 10
    $rows += Out-Row "widgets=$n, #1 ticking 1 Hz" 'private WS (MB)' (Get-Ws $p.Id)
    $rows += Out-Row "widgets=$n, #1 ticking 1 Hz" "CPU over $Idle s (ms)" (Get-CpuMs $p.Id $Idle)
    Stop-Spike $p
}

}

# 4. Everything open and untouched: dock expanded, hub shown, 10 widgets.
$p = Start-Spike '--hub --widgets 10'
Start-Sleep -Seconds 3
[Probe]::Combo('G'); Start-Sleep -Seconds 5
$rows += Out-Row 'all open (dock, hub, 10 widgets)' 'private WS (MB)' (Get-Ws $p.Id)
$rows += Out-Row 'all open (dock, hub, 10 widgets)' "CPU over $Idle s untouched (ms)" (Get-CpuMs $p.Id $Idle)
Stop-Spike $p

$rows | Format-Table -AutoSize -Wrap | Out-String -Width 220
