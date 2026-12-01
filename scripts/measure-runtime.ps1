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
function OwnedProcesses($RootProcess, [string]$Profile) {
    $currentRoot = Get-Process -Id $RootProcess.Id -ErrorAction Stop
    if ($currentRoot.StartTime -ne $RootProcess.StartTime -or $currentRoot.Path -ne $exe) { throw 'Wrapper process identity changed' }
    $all = @(Get-CimInstance -Query 'SELECT ProcessId, ParentProcessId, CreationDate, Name, ExecutablePath, CommandLine FROM Win32_Process')
    $verified = @{}
    $verified[[int]$RootProcess.Id] = @{ created=$RootProcess.StartTime; path=$exe }
    do {
        $changed = $false
        foreach ($item in $all) {
            $parentId = [int]$item.ParentProcessId
            $itemId = [int]$item.ProcessId
            if ($item.Name -ne 'msedgewebview2.exe' -or -not $verified.ContainsKey($parentId) -or $verified.ContainsKey($itemId)) { continue }
            if (-not $item.ExecutablePath -or -not $item.CreationDate -or $item.CreationDate -lt $verified[$parentId].created) { throw 'Cannot verify WebView process identity' }
            if ($parentId -eq $RootProcess.Id) {
                $match = [regex]::Match($item.CommandLine, '(?:^|\s)--user-data-dir=(?:"(?<dir>[^"]+)"|(?<dir>[^\s"]+))(?=\s|$)')
                if (-not $match.Success -or -not [string]::Equals([IO.Path]::GetFullPath($match.Groups['dir'].Value).TrimEnd('\'), $Profile.TrimEnd('\'), [StringComparison]::OrdinalIgnoreCase)) { throw 'WebView browser does not use the isolated measurement profile' }
            } elseif ($item.ExecutablePath -ne $verified[$parentId].path) { throw 'WebView child executable differs from its verified parent' }
            $verified[$itemId] = @{ created=$item.CreationDate; path=$item.ExecutablePath }
            $changed=$true
        }
    } while ($changed)
    foreach ($itemId in @($verified.Keys)) {
        $member = Get-Process -Id $itemId -ErrorAction SilentlyContinue
        if ($member) {
            if ($member.Path -ne $verified[$itemId].path -or [Math]::Abs(($member.StartTime - $verified[$itemId].created).TotalMilliseconds) -ge 1) { throw 'Sampled WebView process identity changed' }
            $member
        }
    }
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
                } while ($process.MainWindowHandle -eq [IntPtr]::Zero -and $timer.Elapsed.TotalSeconds -lt 30)
                if ($process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'Startup timed out without a native window; measurement failed' }
                $starts += [pscustomobject]@{run=$run; cache=$cache; windowHandleMs=$timer.Elapsed.TotalMilliseconds; messengerReadyMs=$null}
                $phases = if ($InteractivePhases) { @('active','minimized','restored') } else { @('unattended') }
                foreach ($phase in $phases) {
                    if ($InteractivePhases) { [void](Read-Host "Put the test app in state '$phase', then press Enter. Do not log in with a real account for unattended tests") }
                    $previousCpu = @{}
                    $previousAt = $null
                    $previousUtc = $null
                    for ($second=0; $second -lt $SampleSeconds; $second++) {
                        $members = @(OwnedProcesses $process $profile)
                        $sampleAt = $timer.Elapsed.TotalSeconds
                        $sampleUtc = [DateTime]::UtcNow
                        $cpuDelta = 0.0
                        $cpuBaselineComplete = $null -ne $previousAt
                        foreach ($member in $members) {
                            $key = "$($member.Id):$($member.StartTime.Ticks)"
                            $cpuNow = $member.TotalProcessorTime.TotalSeconds
                            if ($previousCpu.ContainsKey($key)) { $cpuDelta += [Math]::Max(0, $cpuNow-$previousCpu[$key]) }
                            elseif ($null -ne $previousUtc -and $member.StartTime.ToUniversalTime() -ge $previousUtc) { $cpuDelta += $cpuNow }
                            else { $cpuBaselineComplete = $false }
                            $previousCpu[$key]=$cpuNow
                        }
                        $process.Refresh()
                        $samples += [pscustomobject]@{
                            run=$run; cache=$cache; phase=$phase; elapsedSeconds=$timer.Elapsed.TotalSeconds
                            wrapperPrivateBytes=$process.PrivateMemorySize64
                            treePrivateBytes=($members | Measure-Object PrivateMemorySize64 -Sum).Sum
                            processCount=$members.Count; wrapperThreads=$process.Threads.Count
                            aliveProcessCpuSecondsTotal=($members | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
                            sampleIntervalSeconds=$(if ($null -ne $previousAt) { $sampleAt-$previousAt } else { $null })
                            cpuBaselineComplete=$cpuBaselineComplete
                            treeCpuSecondsDelta=$(if ($cpuBaselineComplete) { $cpuDelta } else { $null })
                        }
                        $previousAt = $sampleAt
                        $previousUtc = $sampleUtc
                        Start-Sleep -Seconds 1
                    }
                }
                $ownedBeforeClose = @(OwnedProcesses $process $profile | Select-Object Id,StartTime)
                if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(15000)) { throw 'Graceful shutdown failed' }
                Start-Sleep -Seconds 5
                $remaining = @($ownedBeforeClose | Where-Object {
                    $candidate = Get-Process -Id $_.Id -ErrorAction SilentlyContinue
                    $candidate -and $candidate.StartTime -eq $_.StartTime
                })
                if ($remaining.Count) { throw 'Owned WebView processes survived shutdown; stop and investigate before the next run' }
            } finally {
                if (-not $process.HasExited) {
                    # Preserve evidence on abnormal shutdown. Never force-kill
                    # a browser/renderer or guess ownership from a reused PID.
                    [void]$process.CloseMainWindow()
                    if (-not $process.WaitForExit(15000)) { Write-Warning 'Test wrapper remains open. Close it before another measurement.' }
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
