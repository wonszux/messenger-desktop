param(
    [Parameter(Mandatory)][string]$LegacyExecutable,
    [string]$ProbeExecutable = 'target/debug/examples/native-smoke.exe',
    [string]$WindowProbeExecutable = 'target/debug/examples/runtime-window.exe',
    [string]$OutputDirectory = 'benchmark-results/profile-isolation'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$legacy = (Resolve-Path -LiteralPath $LegacyExecutable).Path
$probe = (Resolve-Path -LiteralPath $ProbeExecutable).Path
$windowProbe = (Resolve-Path -LiteralPath $WindowProbeExecutable).Path
$outputPath = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $outputPath | Out-Null
$savedNative = $env:MESSENGER_DATA_DIR
$savedWebView = $env:WEBVIEW2_USER_DATA_FOLDER
if ($env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS) { throw 'Unset browser argument overrides before profile tests' }

function Launch([string]$Kind, [string]$LogBase) {
    $options = @{ FilePath=$(if ($Kind -eq 'legacy') { $legacy } else { $probe }); WindowStyle='Hidden'; PassThru=$true; RedirectStandardOutput="$LogBase.out"; RedirectStandardError="$LogBase.err" }
    if ($Kind -eq 'native') { $options.ArgumentList='--profile-check' }
    Start-Process @options
}
function Wait-Ready($Owner, [string]$Kind, [string]$LogBase, [string]$Profile) {
    $deadline = [DateTime]::UtcNow.AddSeconds(25)
    do {
        $Owner.Refresh()
        if ($Owner.HasExited) { throw "Profile owner ($Kind) exited before readiness" }
        if ($Kind -eq 'native') {
            if ((Get-Content -LiteralPath "$LogBase.out" -Raw -ErrorAction SilentlyContinue) -match 'PROFILE_READY') { return }
        } else {
            # A window handle alone does not establish a WebView environment.
            $browser = @(Get-CimInstance -Query "SELECT ProcessId, Name, CommandLine FROM Win32_Process WHERE ParentProcessId=$($Owner.Id)" | Where-Object { $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine.Contains($Profile) })
            if ($Owner.MainWindowHandle -ne [IntPtr]::Zero -and $browser.Count) { return }
        }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Profile owner ($Kind) timed out"
}
function Close-TestOwner($Owner) {
    if ($Owner -and -not $Owner.HasExited) {
        $current = Get-Process -Id $Owner.Id -ErrorAction Stop
        if ($current.StartTime -ne $Owner.StartTime -or $current.Path -notin @($probe, $legacy)) { throw 'Test owner identity changed' }
        # Tao can expose its internal event HWND through MainWindowHandle.
        # Close only the helper's unique main-window title/class/PID match.
        & $windowProbe $Owner.Id close | Out-Null
        if ($LASTEXITCODE -ne 0 -or -not $Owner.WaitForExit(15000)) { throw 'Test owner did not close; inspect the retained isolated profile before retrying' }
    }
}
function Close-TestContender($Contender, [string]$Kind) {
    if (-not $Contender -or $Contender.HasExited) { return }
    $Contender.Refresh()
    if ($Kind -eq 'legacy' -and $Contender.Path -eq $legacy) {
        # Only the legacy wrapper launched by this script, matched by its live
        # Process handle and full executable path. Never kill browser children.
        [void]$Contender.CloseMainWindow()
        if ($Contender.WaitForExit(1000)) { return }
        $Contender.Kill()
        if (-not $Contender.WaitForExit(5000)) { throw 'Legacy test wrapper cleanup failed' }
    } else { Close-TestOwner $Contender }
}
try {
    foreach ($pair in @(@('legacy','native'), @('native','legacy'), @('native','native'))) {
        $case = Join-Path $outputPath ([guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory $case | Out-Null
        $profile = Join-Path $case 'profile'
        $env:MESSENGER_DATA_DIR = $profile
        $env:WEBVIEW2_USER_DATA_FOLDER = $profile
        $owner = $null
        $contender = $null
        try {
            $owner = Launch $pair[0] (Join-Path $case 'owner')
            Wait-Ready $owner $pair[0] (Join-Path $case 'owner') $profile
            $contender = Launch $pair[1] (Join-Path $case 'contender')
            if (-not $contender.WaitForExit(15000)) {
                if ($pair[1] -eq 'legacy') {
                    $children = @(Get-CimInstance -Query "SELECT ProcessId FROM Win32_Process WHERE ParentProcessId=$($contender.Id)")
                    if ($children.Count) { throw 'Legacy contender created child processes during exclusive ownership' }
                    Write-Warning 'Legacy contender created no browser child but hung during failed startup. Profile exclusion passed; graceful rejection in the historical wrapper did not. No production workaround is added for that legacy UX limitation.'
                    Close-TestContender $contender 'legacy'
                } else { throw 'Conflicting instance did not exit' }
            } elseif ($contender.ExitCode -eq 0) { throw 'Conflicting instance did not report failure' }
            $owner.Refresh()
            if ($owner.HasExited) { throw 'Profile owner exited during the conflict test' }
            Close-TestOwner $owner
            # Engine shutdown is asynchronous; use a bounded, test-only delay.
            Start-Sleep -Seconds 2
            $owner = Launch 'native' (Join-Path $case 'reopen')
            Wait-Ready $owner 'native' (Join-Path $case 'reopen') $profile
            Close-TestOwner $owner
            Write-Output "PASS exclusion $($pair[0]) -> $($pair[1]): no competing WebView, owner retained, profile reopened"
        } finally {
            try { Close-TestContender $contender $pair[1] } finally { Close-TestOwner $owner }
        }
    }
    $case = Join-Path $outputPath ([guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory $case | Out-Null
    $env:MESSENGER_DATA_DIR = Join-Path $case 'locked-profile'
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $case 'overridden-profile'
    New-Item -ItemType Directory $env:WEBVIEW2_USER_DATA_FOLDER | Out-Null
    $mismatch = Launch 'native' (Join-Path $case 'mismatch')
    try {
        if (-not $mismatch.WaitForExit(20000) -or $mismatch.ExitCode -eq 0 -or (Get-Content (Join-Path $case 'mismatch.err') -Raw) -notmatch 'different data directory') { throw 'Actual-directory mismatch was not rejected' }
        Write-Output 'PASS actual WebView2 directory override mismatch rejected before controller creation'
    } finally { Close-TestOwner $mismatch }
} finally {
    $env:MESSENGER_DATA_DIR = $savedNative
    $env:WEBVIEW2_USER_DATA_FOLDER = $savedWebView
}
