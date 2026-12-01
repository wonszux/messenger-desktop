param(
    [Parameter(Mandatory)][string]$Makensis,
    [string]$Executable = 'target/release/messenger-desktop.exe',
    [string]$Bootstrapper = 'dist/MicrosoftEdgeWebview2Setup.exe',
    [string]$OutputDirectory = 'benchmark-results/installer',
    [string[]]$Faults = @('stage', 'registry-write', 'registry-stage', 'exe', 'uninstaller', 'registry-backup', 'registry', 'shortcut', 'none', 'locked-exe', 'locked-uninstaller', 'locked-shortcut')
)
# Execute the real NSIS code with dedicated registry/shortcut names. No normal
# installation or browser profile is read or changed. Retain all test files.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$exe = (Resolve-Path -LiteralPath $Executable).Path
$bootstrap = (Resolve-Path -LiteralPath $Bootstrapper).Path
$root = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $root | Out-Null
$version = (Get-Content Cargo.toml | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value
$results = @()
function Require([bool]$Condition, [string]$Message) { if (-not $Condition) { throw $Message } }
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash }

foreach ($kind in @('fresh', 'native', 'tauri')) {
    foreach ($fault in $Faults) {
        if ($fault -like 'locked-*' -and ($kind -eq 'fresh' -or ($kind -eq 'tauri' -and $fault -eq 'locked-exe'))) { continue }
        $namespace = [guid]::NewGuid().ToString('N')
        $caseRoot = Join-Path $root "$kind-$fault-$namespace"
        $install = Join-Path $caseRoot 'install with spaces'
        New-Item -ItemType Directory -Force $install | Out-Null
        $keyParent = "Software\MessengerInstallerTests\$namespace"
        $key = "$keyParent\Messenger"
        $regPath = "HKCU:\$key"
        $startLink = Join-Path ([Environment]::GetFolderPath('Programs')) "MessengerTest-$namespace.lnk"
        $desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) "MessengerTest-$namespace.lnk"
        $links = @($startLink, $desktopLink)
        $oldName = if ($kind -eq 'tauri') { 'messenger-desktop-tauri.exe' } else { 'messenger-desktop.exe' }
        $sentinel = Join-Path $install 'user-file-preserve.txt'
        Set-Content -LiteralPath $sentinel 'user file stays'
        if ($kind -ne 'fresh') {
            Set-Content -LiteralPath (Join-Path $install $oldName) 'previous executable sentinel'
            Set-Content -LiteralPath (Join-Path $install 'uninstall.exe') 'previous uninstaller sentinel'
            foreach ($link in $links) { Set-Content -LiteralPath $link 'previous shortcut sentinel' }
            $reg = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($key)
            try {
                $reg.SetValue('InstallLocation', $install)
                $reg.SetValue('DisplayName', 'Previous Messenger')
                $reg.SetValue('MainBinaryName', $oldName)
                $reg.SetValue('UnknownPreviousValue', 'preserve on rollback')
                $child = $reg.CreateSubKey('PreviousChild')
                $child.SetValue('Sentinel', 42)
                $child.Dispose()
            } finally { $reg.Dispose() }
        }
        $setup = Join-Path $caseRoot 'Messenger-test-installer.exe'
        $arguments = @('/V2', "/DAPP_EXE=$exe", "/DWEBVIEW_BOOTSTRAPPER=$bootstrap", "/DAPP_VERSION=$version", "/DOUTPUT=$setup", "/DTEST_NAMESPACE=$namespace")
        if ($fault -ne 'none') { $arguments += "/DTEST_FAIL_AT=$fault" }
        & $Makensis @arguments installer/messenger.nsi
        Require ($LASTEXITCODE -eq 0) 'NSIS test compilation failed'
        $lockedPath = switch ($fault) {
            'locked-exe' { Join-Path $install $oldName }
            'locked-uninstaller' { Join-Path $install 'uninstall.exe' }
            'locked-shortcut' { $desktopLink }
        }
        $fileLock = if ($lockedPath) { [IO.File]::Open($lockedPath, 'Open', 'Read', 'Read') } else { $null }
        try {
            $process = Start-Process -FilePath $setup -ArgumentList '/S', "/D=$install" -WindowStyle Hidden -PassThru
            Require ($process.WaitForExit(30000)) "Installer hung in $kind/$fault"
        } finally { if ($fileLock) { $fileLock.Dispose() } }
        if ($fault -eq 'none') {
            Require ($process.ExitCode -eq 0) "Installation failed in $kind"
            Require ((Hash (Join-Path $install 'messenger-desktop.exe')) -eq (Hash $exe)) 'Installed EXE differs'
            Require ((Get-ItemPropertyValue -LiteralPath $regPath -Name MainBinaryName) -eq 'messenger-desktop.exe') 'Wrong uninstall binary'
            if ($kind -eq 'tauri') { Require (-not (Test-Path -LiteralPath (Join-Path $install $oldName))) 'Legacy EXE survived commit' }
            $shell = New-Object -ComObject WScript.Shell
            foreach ($link in $links) { Require ($shell.CreateShortcut($link).TargetPath -eq (Join-Path $install 'messenger-desktop.exe')) 'Wrong shortcut target' }
            $uninstall = Start-Process -FilePath (Join-Path $install 'uninstall.exe') -ArgumentList '/S', "_?=$install" -WindowStyle Hidden -PassThru
            Require ($uninstall.WaitForExit(30000)) 'Uninstall hung'
            Require ($uninstall.ExitCode -eq 0) 'Uninstall failed'
            Require (-not (Test-Path -LiteralPath (Join-Path $install 'messenger-desktop.exe'))) 'Uninstall left the EXE'
            Require (-not (Test-Path -LiteralPath $regPath)) 'Uninstall left metadata'
            foreach ($link in $links) { Require (-not (Test-Path -LiteralPath $link)) 'Uninstall left shortcut' }
        } else {
            Require ($process.ExitCode -ne 0) "Fault did not fail $kind/$fault"
            if ($kind -eq 'fresh') {
                Require (-not (Test-Path -LiteralPath $regPath)) 'Failed fresh install left metadata'
                Require (-not (Test-Path -LiteralPath (Join-Path $install 'messenger-desktop.exe'))) 'Failed fresh install left EXE'
                Require (-not (Test-Path -LiteralPath (Join-Path $install 'uninstall.exe'))) 'Failed fresh install left uninstaller'
                foreach ($link in $links) { Require (-not (Test-Path -LiteralPath $link)) 'Failed fresh install left shortcut' }
            } else {
                Require ((Get-Content -LiteralPath (Join-Path $install $oldName) -Raw).Trim() -eq 'previous executable sentinel') 'Previous EXE not restored'
                Require ((Get-Content -LiteralPath (Join-Path $install 'uninstall.exe') -Raw).Trim() -eq 'previous uninstaller sentinel') 'Previous uninstaller not restored'
                foreach ($link in $links) { Require ((Get-Content -LiteralPath $link -Raw).Trim() -eq 'previous shortcut sentinel') 'Previous shortcut not restored' }
                Require ((Get-ItemPropertyValue -LiteralPath $regPath -Name MainBinaryName) -eq $oldName) 'Previous registry not restored'
                Require ((Get-ItemPropertyValue -LiteralPath $regPath -Name UnknownPreviousValue) -eq 'preserve on rollback') 'Unknown registry value lost'
                Require ((Get-ItemPropertyValue -LiteralPath "$regPath\PreviousChild" -Name Sentinel) -eq 42) 'Registry subtree lost'
                if ($kind -eq 'tauri') { Require (-not (Test-Path -LiteralPath (Join-Path $install 'messenger-desktop.exe'))) 'Failed migration left native EXE' }
            }
        }
        Require ((Get-Content -LiteralPath $sentinel -Raw).Trim() -eq 'user file stays') 'Unknown user file changed'
        $results += [pscustomobject]@{kind=$kind; fault=$fault; result='passed'; exitCode=$process.ExitCode; directory=$caseRoot}
        $results | ConvertTo-Json | Set-Content (Join-Path $root 'results.json')
        # Delete only the generated test namespace/links; retain all file evidence.
        Remove-Item -LiteralPath "HKCU:\$keyParent" -Recurse -Force -ErrorAction SilentlyContinue
        foreach ($link in $links) { Remove-Item -LiteralPath $link -Force -ErrorAction SilentlyContinue }
        Write-Output "PASS installer $kind/$fault"
    }
}
