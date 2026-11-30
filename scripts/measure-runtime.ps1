param(
    [Parameter(Mandatory)][string]$Executable,
    [ValidateRange(3, 20)][int]$Repetitions = 3,
    [ValidateRange(10, 3600)][int]$SampleSeconds = 30,
    [switch]$InteractivePhases,
    [string]$OutputDirectory = 'benchmark-results/runtime'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outputPath = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $outputPath | Out-Null
$savedNative = $env:MESSENGER_DATA_DIR
$savedWebView = $env:WEBVIEW2_USER_DATA_FOLDER
$samples = @()
$starts = @()
function OwnedProcesses([int]$RootId) {
    $all = @(Get-CimInstance -Query 'SELECT ProcessId, ParentProcessId, Name FROM Win32_Process')
    $ids = [Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add($RootId)
    do {
        $changed = $false
        foreach ($item in $all) {
            if ($item.Name -eq 'msedgewebview2.exe' -and $ids.Contains([int]$item.ParentProcessId) -and $ids.Add([int]$item.ProcessId)) { $changed=$true }
        }
    } while ($changed)
    @(Get-Process -Id @($ids) -ErrorAction SilentlyContinue)
}
try {
    for ($run=1; $run -le $Repetitions; $run++) {
        $profile = Join-Path $outputPath ('profile-' + [guid]::NewGuid().ToString('N'))
        foreach ($cache in @('fresh-profile', 'warm-profile')) {
            # Both versions use this exact override; the legacy application has
            # no MESSENGER_DATA_DIR support. Never point either at a live profile.
            $env:MESSENGER_DATA_DIR = $profile
            $env:WEBVIEW2_USER_DATA_FOLDER = $profile
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $process = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
            try {
                do {
                    Start-Sleep -Milliseconds 50
                    $process.Refresh()
                    if ($process.HasExited) { throw 'Application exited during startup' }
                } while ($process.MainWindowHandle -eq 0 -and $timer.Elapsed.TotalSeconds -lt 30)
                $starts += [pscustomobject]@{run=$run; cache=$cache; windowHandleMs=$timer.Elapsed.TotalMilliseconds; messengerReadyMs=$null}
                $phases = if ($InteractivePhases) { @('active','minimized','restored') } else { @('unattended') }
                foreach ($phase in $phases) {
                    if ($InteractivePhases) { [void](Read-Host "Put the test app in state '$phase', then press Enter. Do not log in with a real account for unattended tests") }
                    $previousCpu = @{}
                    for ($second=0; $second -lt $SampleSeconds; $second++) {
                        $members = @(OwnedProcesses $process.Id)
                        $cpuDelta = 0.0
                        foreach ($member in $members) {
                            $key = "$($member.Id):$($member.StartTime.Ticks)"
                            $cpuNow = $member.TotalProcessorTime.TotalSeconds
                            if ($previousCpu.ContainsKey($key)) { $cpuDelta += [Math]::Max(0, $cpuNow-$previousCpu[$key]) }
                            else { $cpuDelta += $cpuNow }
                            $previousCpu[$key]=$cpuNow
                        }
                        $process.Refresh()
                        $samples += [pscustomobject]@{
                            run=$run; cache=$cache; phase=$phase; elapsedSeconds=$timer.Elapsed.TotalSeconds
                            wrapperPrivateBytes=$process.PrivateMemorySize64
                            treePrivateBytes=($members | Measure-Object PrivateMemorySize64 -Sum).Sum
                            processCount=$members.Count; wrapperThreads=$process.Threads.Count
                            treeCpuSecondsDelta=$cpuDelta
                        }
                        Start-Sleep -Seconds 1
                    }
                }
                $ownedBeforeClose = @(OwnedProcesses $process.Id | Select-Object Id,StartTime)
                if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(15000)) { throw 'Graceful shutdown failed' }
                Start-Sleep -Seconds 5
                $remaining = @($ownedBeforeClose | Where-Object {
                    $candidate = Get-Process -Id $_.Id -ErrorAction SilentlyContinue
                    $candidate -and $candidate.StartTime -eq $_.StartTime
                })
                if ($remaining.Count) { throw 'Owned WebView processes survived shutdown; stop and investigate before the next run' }
            } finally {
                if (-not $process.HasExited) {
                    # Restrict abnormal cleanup to the wrapper/WebView2 subtree;
                    # never terminate an external browser launched through Shell.
                    foreach ($member in @(OwnedProcesses $process.Id | Where-Object Id -ne $process.Id)) {
                        if (-not $member.HasExited) { $member.Kill() }
                    }
                    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
                }
                $samples | ConvertTo-Json | Set-Content (Join-Path $outputPath 'samples.json')
                $starts | ConvertTo-Json | Set-Content (Join-Path $outputPath 'starts.json')
            }
        }
    }
} finally {
    $env:MESSENGER_DATA_DIR=$savedNative
    $env:WEBVIEW2_USER_DATA_FOLDER=$savedWebView
}
Write-Output 'Raw samples saved. Window handle timing is not Messenger readiness or an OS-cold start. Calculate CPU from delta / actual elapsed interval, omitting the first sample in each phase.'
