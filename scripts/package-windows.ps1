param([string]$Makensis = 'makensis', [switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    if (-not $SkipBuild) {
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    }
    $exe = Join-Path $root 'target/release/messenger-desktop.exe'
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $dumpbin = & $vswhere -latest -products '*' -find 'VC/Tools/MSVC/**/bin/Hostx64/x64/dumpbin.exe' | Select-Object -First 1
    if (-not $dumpbin) { throw 'MSVC import inspection tool unavailable' }
    $imports = & $dumpbin /DEPENDENTS $exe
    if ($LASTEXITCODE -ne 0 -or $imports -match 'VCRUNTIME|MSVCP140') { throw 'Unexpected dynamic VC++ runtime dependency' }
    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist | Out-Null
    $bootstrap = Join-Path $dist 'MicrosoftEdgeWebview2Setup.exe'
    Invoke-WebRequest 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $bootstrap
    $signature = Get-AuthenticodeSignature -LiteralPath $bootstrap
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation(,|$)') {
        throw 'WebView2 bootstrapper does not have a valid Microsoft Authenticode signature'
    }
    $metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed' }
    $version = ($metadata.packages | Where-Object name -eq 'messenger-desktop').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric application version' }
    $output = Join-Path $dist "Messenger_${version}_x64-setup.exe"
    & $Makensis "/DAPP_VERSION=$version" "/DAPP_EXE=$exe" "/DWEBVIEW_BOOTSTRAPPER=$bootstrap" "/DOUTPUT=$output" 'installer/messenger.nsi'
    if ($LASTEXITCODE -ne 0) { throw 'NSIS failed' }
    $hashes = @(Get-FileHash -LiteralPath $exe,$output -Algorithm SHA256)
    $hashes | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))" } | Set-Content (Join-Path $dist 'SHA256SUMS')
    $hashes
} finally { Pop-Location }
