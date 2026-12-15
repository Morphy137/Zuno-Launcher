# Fast debug build & run helper for Zuno Launcher.
# Supports incremental rebuilds, optional file watching on crates/, and isolated dev sessions.
param(
  # Watch crates/ for .rs and Cargo.toml edits, rebuilding and restarting on save.
  [switch]$Watch,
  # Run as an isolated dev instance (ZUNO_ISOLATED=<tag>) without touching the daily install.
  [string]$Isolated,
  # Launch the existing debug binary immediately without running cargo build.
  [switch]$SkipBuild,
  # Build only and print elapsed time without launching zuno.exe.
  [switch]$NoLaunch
)
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if ($env:CARGO_TARGET_DIR) {
  $targetDir = $env:CARGO_TARGET_DIR
  if (-not [System.IO.Path]::IsPathRooted($targetDir)) {
    $targetDir = Join-Path $repoRoot $targetDir
  }
} else {
  $targetDir = Join-Path $repoRoot 'target'
}
$targetDir = [System.IO.Path]::GetFullPath($targetDir)
$debugExe = Join-Path $targetDir 'debug\zuno.exe'
$resourcesDir = Join-Path $repoRoot 'resources'

$installDir = (Get-ItemProperty -Path 'HKCU:\Software\Zuno\Zuno' -ErrorAction SilentlyContinue).'(default)'
if (-not $installDir) { $installDir = Join-Path $env:LOCALAPPDATA 'Zuno' }
$installedExe = [System.IO.Path]::GetFullPath((Join-Path $installDir 'zuno.exe'))

$isIsolated = -not [string]::IsNullOrWhiteSpace($Isolated)
$script:launchedPid = $null

function Get-ProcessesAtPath([string]$ExePath) {
  $norm = [System.IO.Path]::GetFullPath($ExePath)
  @(Get-Process -Name 'zuno' -ErrorAction SilentlyContinue | Where-Object {
    try {
      $_.Path -and ([System.IO.Path]::GetFullPath($_.Path) -ieq $norm)
    } catch {
      $false
    }
  })
}

function Invoke-WithEnv([hashtable]$Overrides, [scriptblock]$Action) {
  $saved = @{}
  foreach ($key in $Overrides.Keys) {
    $saved[$key] = [System.Environment]::GetEnvironmentVariable($key, 'Process')
    $val = $Overrides[$key]
    if ($null -eq $val) {
      [System.Environment]::SetEnvironmentVariable($key, $null, 'Process')
    } else {
      [System.Environment]::SetEnvironmentVariable($key, [string]$val, 'Process')
    }
  }
  try {
    & $Action
  } finally {
    foreach ($key in $saved.Keys) {
      [System.Environment]::SetEnvironmentVariable($key, $saved[$key], 'Process')
    }
  }
}

function Wait-ProcessesExit([int[]]$Pids, [int]$TimeoutMs) {
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
    $alive = @($Pids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
    if ($alive.Count -eq 0) { return $true }
    Start-Sleep -Milliseconds 100
  }
  return $false
}

function Send-QuitSignal([string]$ExePath, [string]$IsolatedTag) {
  if (-not (Test-Path $ExePath)) { return }
  $envOverrides = @{ ZUNO_ISOLATED = $(if ([string]::IsNullOrWhiteSpace($IsolatedTag)) { $null } else { $IsolatedTag }) }
  Invoke-WithEnv $envOverrides {
    try {
      $p = Start-Process -FilePath $ExePath -ArgumentList '--quit' -PassThru -WindowStyle Hidden
      $null = $p.WaitForExit(3000)
    } catch {
      # Best effort; caller falls back to Stop-Process if needed.
    }
  }
}

function Stop-RunningInstances([switch]$DebugOnly) {
  if ($isIsolated) {
    $targetPids = @()
    if ($script:launchedPid) {
      $p = Get-Process -Id $script:launchedPid -ErrorAction SilentlyContinue
      if ($p) { $targetPids += $p.Id }
    }
    # Always send --quit for this isolated tag so an earlier manual isolated run exits cleanly.
    if (Test-Path $debugExe) {
      $debugProcs = Get-ProcessesAtPath $debugExe
      if ($debugProcs.Count -gt 0) {
        Write-Host "Stopping isolated dev instance ($Isolated)..."
        Send-QuitSignal $debugExe $Isolated
        if ($targetPids.Count -gt 0) {
          if (-not (Wait-ProcessesExit $targetPids 5000)) {
            foreach ($procId in $targetPids) {
              Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue
            }
          }
        } else {
          # Wait briefly for a previously launched isolated process to release the binary.
          $waitIds = @($debugProcs | ForEach-Object { $_.Id })
          $null = Wait-ProcessesExit $waitIds 2000
        }
      }
    }
    $script:launchedPid = $null
    return
  }

  $paths = @($debugExe)
  if (-not $DebugOnly) { $paths += $installedExe }

  $procs = @()
  foreach ($path in $paths) {
    $procs += Get-ProcessesAtPath $path
  }
  if ($procs.Count -eq 0) {
    $script:launchedPid = $null
    return
  }

  $pids = @($procs | Select-Object -ExpandProperty Id -Unique)
  $quitExe = if (Test-Path $debugExe) { $debugExe } elseif (Test-Path $installedExe) { $installedExe } else { $procs[0].Path }
  Write-Host "Quitting running Zuno ($($pids.Count) process(es))..."
  Send-QuitSignal $quitExe $null

  if (-not (Wait-ProcessesExit $pids 5000)) {
    Write-Host 'Graceful quit timed out; stopping process(es)...'
    foreach ($procId in $pids) {
      Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue
    }
    $null = Wait-ProcessesExit $pids 2000
  }
  $script:launchedPid = $null
}

function Invoke-DebugBuild {
  Write-Host 'Building zuno-app (debug)...'
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  Push-Location $repoRoot
  try {
    & cargo build -p zuno-app
    $exitCode = $LASTEXITCODE
  } finally {
    Pop-Location
  }
  $sw.Stop()
  $secs = $sw.Elapsed.TotalSeconds.ToString('F1', [System.Globalization.CultureInfo]::InvariantCulture)
  if ($exitCode -ne 0) {
    Write-Host "Build failed in ${secs}s (exit code $exitCode)" -ForegroundColor Red
    return $false
  }
  Write-Host "Built in ${secs}s" -ForegroundColor Green
  return $true
}

function Start-DebugApp {
  if (-not (Test-Path $debugExe)) {
    throw "Debug binary not found: $debugExe"
  }
  $envOverrides = @{
    ZUNO_DEV_RESOURCES = $resourcesDir
    ZUNO_ISOLATED      = $(if ($isIsolated) { $Isolated } else { $null })
  }
  $tagNote = if ($isIsolated) { " [isolated: $Isolated]" } else { '' }
  Write-Host "Launching $debugExe$tagNote"
  Invoke-WithEnv $envOverrides {
    $proc = Start-Process -FilePath $debugExe -WorkingDirectory $repoRoot -PassThru
    $script:launchedPid = $proc.Id
  }
}

function Build-And-Launch([switch]$FirstRun) {
  if (-not $SkipBuild) {
    # Stop any running debug binary before linking so Windows does not reject overwriting zuno.exe.
    if (-not $NoLaunch) {
      Stop-RunningInstances -DebugOnly
    }
    $ok = Invoke-DebugBuild
    if (-not $ok) { return $false }
  }
  if ($NoLaunch) { return $true }

  if (-not $isIsolated) {
    Stop-RunningInstances
  } elseif ($SkipBuild -and $FirstRun) {
    Stop-RunningInstances -DebugOnly
  }
  Start-DebugApp
  return $true
}

function Test-WatchedPath([string]$FullPath) {
  if ([string]::IsNullOrWhiteSpace($FullPath)) { return $false }
  if ($FullPath -match '(?i)(^|\\)target(\\|$)') { return $false }
  $name = [System.IO.Path]::GetFileName($FullPath)
  if (-not $name) { return $false }
  if ($name.EndsWith('~') -or $name -match '(?i)\.(tmp|swp|bak)$') { return $false }
  return ($name -match '(?i)\.rs$') -or ($name -ieq 'Cargo.toml')
}

$initialOk = Build-And-Launch -FirstRun
if (-not $Watch) {
  if (-not $initialOk) { exit 1 }
  exit 0
}

$cratesDir = Join-Path $repoRoot 'crates'
$prefix = "ZunoDevWatch.$([guid]::NewGuid().ToString('N'))"
$watcher = New-Object System.IO.FileSystemWatcher
$watcher.Path = $cratesDir
$watcher.IncludeSubdirectories = $true
$watcher.NotifyFilter = [System.IO.NotifyFilters]'FileName, LastWrite, CreationTime'

$subs = @(
  Register-ObjectEvent -InputObject $watcher -EventName Changed -SourceIdentifier "$prefix.Changed"
  Register-ObjectEvent -InputObject $watcher -EventName Created -SourceIdentifier "$prefix.Created"
  Register-ObjectEvent -InputObject $watcher -EventName Deleted -SourceIdentifier "$prefix.Deleted"
  Register-ObjectEvent -InputObject $watcher -EventName Renamed -SourceIdentifier "$prefix.Renamed"
)

try {
  $watcher.EnableRaisingEvents = $true
  Write-Host "Watching $cratesDir for .rs / Cargo.toml changes (Ctrl+C to stop)..." -ForegroundColor Cyan

  while ($true) {
    $ev = Wait-Event -Timeout 1
    if ($null -eq $ev) { continue }

    $changed = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $lastMatch = $null

    $pending = @($ev) + @(Get-Event)
    foreach ($item in $pending) {
      Remove-Event -EventIdentifier $item.EventIdentifier -ErrorAction SilentlyContinue
      if ($item.SourceIdentifier -like "$prefix.*") {
        $path = $item.SourceEventArgs.FullPath
        if (Test-WatchedPath $path) {
          $null = $changed.Add($path)
          $lastMatch = [System.Diagnostics.Stopwatch]::StartNew()
        }
      }
    }

    if ($null -eq $lastMatch) { continue }

    # Coalesce bursts (editor write + rename) over a 400 ms quiet window.
    while ($lastMatch.ElapsedMilliseconds -lt 400) {
      Start-Sleep -Milliseconds 80
      $more = @(Get-Event)
      foreach ($item in $more) {
        Remove-Event -EventIdentifier $item.EventIdentifier -ErrorAction SilentlyContinue
        if ($item.SourceIdentifier -like "$prefix.*") {
          $path = $item.SourceEventArgs.FullPath
          if (Test-WatchedPath $path) {
            $null = $changed.Add($path)
            $lastMatch.Restart()
          }
        }
      }
    }

    $relPaths = @($changed | ForEach-Object {
      if ($_.StartsWith($repoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        $_.Substring($repoRoot.Length).TrimStart('\')
      } else {
        $_
      }
    } | Sort-Object)
    Write-Host "`nChanged: $($relPaths -join ', ')" -ForegroundColor Yellow

    # In watch mode always rebuild even if -SkipBuild was passed on initial launch.
    $SkipBuild = $false
    $null = Build-And-Launch
  }
} finally {
  $watcher.EnableRaisingEvents = $false
  foreach ($sub in $subs) {
    Unregister-Event -SubscriptionId $sub.Id -ErrorAction SilentlyContinue
  }
  Get-Event | Where-Object { $_.SourceIdentifier -like "$prefix.*" } | Remove-Event -ErrorAction SilentlyContinue
  $watcher.Dispose()
  if (-not $NoLaunch -and $script:launchedPid) {
    Write-Host "`nStopping watch session..."
    Stop-RunningInstances -DebugOnly
  }
}
