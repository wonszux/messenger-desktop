param(
    [Parameter(Mandatory)][string]$Executable,
    [ValidateRange(3, 20)][int]$Repetitions = 3,
    [ValidateRange(10, 3600)][int]$SampleSeconds = 30,
    [switch]$InteractivePhases,
    [switch]$AutomaticPhases,
    [string]$WindowProbeExecutable = 'target/debug/examples/runtime-window.exe',
    [string]$OutputDirectory = 'benchmark-results/runtime'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$exe = (Resolve-Path -LiteralPath $Executable).Path
$windowProbe = (Resolve-Path -LiteralPath $WindowProbeExecutable).Path
if ($InteractivePhases -and $AutomaticPhases) { throw 'Choose interactive or automatic phases' }
$outputPath = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $outputPath | Out-Null
$binaryHash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
[ordered]@{
    executable=$exe; sha256=$binaryHash; exeBytes=(Get-Item -LiteralPath $exe).Length
    measuredAt=[DateTime]::UtcNow.ToString('o'); repetitions=$Repetitions; sampleSeconds=$SampleSeconds
    interactivePhases=[bool]$InteractivePhases; automaticPhases=[bool]$AutomaticPhases
    windowProbeSha256=(Get-FileHash -LiteralPath $windowProbe -Algorithm SHA256).Hash
} | ConvertTo-Json | Set-Content (Join-Path $outputPath 'metadata.json')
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
                # WebView2's public UserDataFolder is the root passed by the
                # host; Chromium's --user-data-dir is its EBWebView child.
                $engineProfile = Join-Path $Profile 'EBWebView'
                if (-not $match.Success -or -not [string]::Equals([IO.Path]::GetFullPath($match.Groups['dir'].Value).TrimEnd('\'), $engineProfile.TrimEnd('\'), [StringComparison]::OrdinalIgnoreCase)) { throw 'WebView browser does not use the isolated measurement profile' }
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
function Invoke-WindowProbe($RootProcess, [string]$Action) {
    # Tao's visible thread-event HWND can fool even a fresh MainWindowHandle
    # query. Match the actual static app title/class within this owned PID.
    $current = Get-Process -Id $RootProcess.Id -ErrorAction Stop
    if ($current.StartTime -ne $RootProcess.StartTime -or $current.Path -ne $exe) { throw 'Close target process identity changed' }
    $result = & $windowProbe $RootProcess.Id $Action
    if ($LASTEXITCODE -ne 0) { throw "Owned window probe failed: $Action" }
    $result | ConvertFrom-Json
}
try {
    for ($run=1; $run -le $Repetitions; $run++) {
        $profile = Join-Path $outputPath ('profile-' + [guid]::NewGuid().ToString('N'))
        foreach ($cache in @('fresh-profile', 'warm-profile')) {
            if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $binaryHash) { throw 'Executable changed during the measurement series' }
            # Both versions use this exact override; the legacy application has
            # no MESSENGER_DATA_DIR support. Never point either at a live profile.
            $env:MESSENGER_DATA_DIR = $profile
            $env:WEBVIEW2_USER_DATA_FOLDER = $profile
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $process = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
            try {
                [void](Invoke-WindowProbe $process 'wait')
                $starts += [pscustomobject]@{run=$run; cache=$cache; windowHandleMs=$timer.Elapsed.TotalMilliseconds; messengerReadyMs=$null}
                $phases = if ($InteractivePhases) { @('active','minimized','restored') } elseif ($AutomaticPhases) { @('active','minimized') } else { @('unattended') }
                foreach ($phase in $phases) {
                    if ($InteractivePhases) { [void](Read-Host "Put the test app in state '$phase', then press Enter. Do not log in with a real account for unattended tests") }
                    if ($AutomaticPhases) { [void](Invoke-WindowProbe $process $(if ($phase -eq 'minimized') { 'minimize' } else { 'restore' })) }
                    $previousCpu = @{}
                    $previousAt = $null
                    $previousUtc = $null
                    $previousWrapperCpu = $null
                    for ($second=0; $second -lt $SampleSeconds; $second++) {
                        $members = @(OwnedProcesses $process $profile)
                        # Private resident pages can be summed without counting
                        # shared WebView2 pages more than once. Missing/exited
                        # members invalidate this field, not turn it into zero.
                        $resident = @{}
                        Get-CimInstance -Query 'SELECT IDProcess, WorkingSetPrivate FROM Win32_PerfRawData_PerfProc_Process' | ForEach-Object {
                            $resident[[int]$_.IDProcess] = [long]$_.WorkingSetPrivate
                        }
                        $residentComplete = @($members | Where-Object { $_.HasExited -or -not $resident.ContainsKey($_.Id) }).Count -eq 0
                        $sampleAt = $timer.Elapsed.TotalSeconds
                        $sampleUtc = [DateTime]::UtcNow
                        $cpuDelta = 0.0
                        $cpuBaselineComplete = $null -ne $previousAt
                        foreach ($member in $members) {
                            $key = "$($member.Id):$($member.StartTime.Ticks)"
                            $cpuNow = $member.TotalProcessorTime.TotalSeconds
                            # A 0 integer selects Math.Max(Int32, Int32) in
                            # PowerShell and rounds sub-second CPU deltas away.
                            if ($previousCpu.ContainsKey($key)) { $cpuDelta += [Math]::Max(0.0, $cpuNow-$previousCpu[$key]) }
                            elseif ($null -ne $previousUtc -and $member.StartTime.ToUniversalTime() -ge $previousUtc) { $cpuDelta += $cpuNow }
                            else { $cpuBaselineComplete = $false }
                            $previousCpu[$key]=$cpuNow
                        }
                        $process.Refresh()
                        $wrapperCpu = $process.TotalProcessorTime.TotalSeconds
                        $samples += [pscustomobject]@{
                            run=$run; cache=$cache; phase=$phase; elapsedSeconds=$timer.Elapsed.TotalSeconds
                            wrapperPrivateBytes=$process.PrivateMemorySize64
                            treePrivateBytes=($members | Measure-Object PrivateMemorySize64 -Sum).Sum
                            wrapperPrivateWorkingSetBytes=$(if ($residentComplete) { $resident[$process.Id] } else { $null })
                            treePrivateWorkingSetBytes=$(if ($residentComplete) { ($members | ForEach-Object { $resident[$_.Id] } | Measure-Object -Sum).Sum } else { $null })
                            processCount=$members.Count; wrapperThreads=$process.Threads.Count
                            aliveProcessCpuSecondsTotal=($members | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
                            sampleIntervalSeconds=$(if ($null -ne $previousAt) { $sampleAt-$previousAt } else { $null })
                            cpuBaselineComplete=$cpuBaselineComplete
                            treeCpuSecondsDelta=$(if ($cpuBaselineComplete) { $cpuDelta } else { $null })
                            wrapperCpuSecondsDelta=$(if ($null -ne $previousWrapperCpu) { [Math]::Max(0.0, $wrapperCpu-$previousWrapperCpu) } else { $null })
                        }
                        $previousAt = $sampleAt
                        $previousUtc = $sampleUtc
                        $previousWrapperCpu = $wrapperCpu
                        Start-Sleep -Seconds 1
                    }
                }
                $ownedBeforeClose = @(OwnedProcesses $process $profile | Select-Object Id,StartTime)
                [void](Invoke-WindowProbe $process 'close')
                if (-not $process.WaitForExit(15000)) { throw 'Graceful shutdown failed' }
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
                    [void](Invoke-WindowProbe $process 'close')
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
Write-Output 'Raw samples saved. Matched native main-window timing includes the probe overhead; it is not Messenger readiness or an OS-cold start. Calculate CPU from delta / actual elapsed interval, omitting the first sample in each phase.'
