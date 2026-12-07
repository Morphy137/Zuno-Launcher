<#
.SYNOPSIS
  Measures idle CPU and private working set of the dock spike and all its child processes
  (msedgewebview2.exe included), shown vs. hidden, with and without WebView2 mitigations.
.EXAMPLE
  ./scripts/measure.ps1 -Exe src-tauri/target/release/zuno-dock-spike.exe
#>
param(
    [string]$Exe = "$PSScriptRoot/../src-tauri/target/release/zuno-dock-spike.exe",
    [int]$Settle = 10,
    [int]$Seconds = 30
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/input.ps1"

function Get-Tree([int]$RootId) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $ids = [System.Collections.Generic.List[int]]::new(); $ids.Add($RootId)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        $all | Where-Object ParentProcessId -eq $ids[$i] | ForEach-Object { $ids.Add([int]$_.ProcessId) }
    }
    $ids
}

function Measure-Tree([int]$RootId, [int]$Seconds) {
    $ids = Get-Tree $RootId
    $cpu = { ($ids | ForEach-Object { (Get-Process -Id $_ -ErrorAction SilentlyContinue).TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum }
    $snap = { $h = @{}; foreach ($i in $ids) { $q = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($q) { $h[$i] = $q.TotalProcessorTime.TotalMilliseconds } }; $h }
    $s0 = & $snap
    $c0 = & $cpu; $t0 = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $Seconds
    $c1 = & $cpu; $wall = $t0.Elapsed.TotalMilliseconds
    $s1 = & $snap
    $perCpu = @{}; foreach ($i in $s1.Keys) { $perCpu[$i] = $s1[$i] - $s0[$i] }
    $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess }
    [pscustomobject]@{
        Processes   = $ids.Count
        CpuPctCore  = [math]::Round(($c1 - $c0) / $wall * 100, 3)
        CpuPctTotal = [math]::Round(($c1 - $c0) / $wall * 100 / [Environment]::ProcessorCount, 4)
        PrivateWsMB = [math]::Round((($perf | Measure-Object WorkingSetPrivate -Sum).Sum) / 1MB, 1)
        HostWsMB    = [math]::Round((($perf | Where-Object IDProcess -eq $RootId).WorkingSetPrivate) / 1MB, 1)
        CommitMB    = [math]::Round((($ids | ForEach-Object { (Get-Process -Id $_ -ErrorAction SilentlyContinue).PrivateMemorySize64 }) | Measure-Object -Sum).Sum / 1MB, 1)
        TopCpu      = ($perCpu.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 2 | ForEach-Object { '{0}={1:N0}ms' -f $(if ($_.Key -eq $RootId) { 'host' } else { "webview#$($_.Key)" }), $_.Value }) -join ' '
    }
}

function Start-Spike([hashtable]$Env) {
    $psi = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe))
    $psi.UseShellExecute = $false
    foreach ($k in $Env.Keys) { $psi.Environment[$k] = $Env[$k] }
    [Diagnostics.Process]::Start($psi)
}

function Stop-Tree([int]$RootId) {
    Get-Tree $RootId | Sort-Object -Descending | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }
}

$results = foreach ($mit in '0', '1') {
    $p = Start-Spike @{ ZUNO_START = 'shown'; ZUNO_MITIGATIONS = $mit }
    try {
        Start-Sleep -Seconds $Settle
        $shown = Measure-Tree $p.Id $Seconds
        [Spike.Input]::Hotkey()   # hide
        Start-Sleep -Seconds $Settle
        $hidden = Measure-Tree $p.Id $Seconds
        [Spike.Input]::Hotkey()   # show again: reveal latency from a suspended webview
        Start-Sleep -Seconds 2
        [Spike.Input]::Hotkey()
        Start-Sleep -Seconds 1
        foreach ($s in @(@{ State = 'shown'; M = $shown }, @{ State = 'hidden'; M = $hidden })) {
            $s.M | Add-Member Mitigations ($mit -eq '1') -PassThru | Add-Member State $s.State -PassThru
        }
    } finally { Stop-Tree $p.Id }
    Start-Sleep -Seconds 2
}
$results | Format-Table Mitigations, State, Processes, CpuPctCore, CpuPctTotal, PrivateWsMB, HostWsMB, CommitMB, TopCpu -AutoSize
