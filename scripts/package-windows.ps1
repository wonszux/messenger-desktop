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
    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist | Out-Null
    $bootstrap = Join-Path $dist 'MicrosoftEdgeWebview2Setup.exe'
    Invoke-WebRequest 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $bootstrap
    $signature = Get-AuthenticodeSignature -LiteralPath $bootstrap
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation(,|$)') {
        throw 'WebView2 bootstrapper does not have a valid Microsoft Authenticode signature'
    }
    $exe = Join-Path $root 'target/release/messenger-desktop.exe'
    $output = Join-Path $dist 'Messenger_1.0.0_x64-setup.exe'
    & $Makensis "/DAPP_EXE=$exe" "/DWEBVIEW_BOOTSTRAPPER=$bootstrap" "/DOUTPUT=$output" 'installer/messenger.nsi'
    if ($LASTEXITCODE -ne 0) { throw 'NSIS failed' }
    $hashes = @(Get-FileHash -LiteralPath $exe,$output -Algorithm SHA256)
    $hashes | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))" } | Set-Content (Join-Path $dist 'SHA256SUMS')
    $hashes
} finally { Pop-Location }
