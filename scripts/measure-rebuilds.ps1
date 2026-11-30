param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$TitleSource,
    [Parameter(Mandatory)][string]$TargetDirectory,
    [string]$OutputFile = 'benchmark-results/rebuilds.json',
    [ValidateRange(3, 20)][int]$Repetitions = 3
)
# Use isolated benchmark sources. This measures a matching visible title edit,
# with dependencies cached, not a no-op or a debug-profile incremental compiler.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$manifestPath = (Resolve-Path -LiteralPath $Manifest).Path
$sourcePath = (Resolve-Path -LiteralPath $TitleSource).Path
$sourceBytes = [IO.File]::ReadAllBytes($sourcePath)
$original = [Text.Encoding]::UTF8.GetString($sourceBytes)
if (-not $original.Contains('"Messenger"')) { throw 'Expected title literal missing' }
$oldTarget = $env:CARGO_TARGET_DIR
$targetPath = [IO.Path]::GetFullPath($TargetDirectory)
$outputPath = [IO.Path]::GetFullPath($OutputFile)
$samples = @()
Push-Location (Split-Path $manifestPath -Parent)
try {
    $env:CARGO_TARGET_DIR = $targetPath
    # A fresh Tauri build can generate inputs causing one follow-up rebuild.
    # Settle those before attributing a rebuild to the controlled source edit.
    for ($warmup=0; $warmup -lt 2; $warmup++) {
        cargo build --manifest-path $manifestPath --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Warmup failed' }
    }
    for ($run=1; $run -le $Repetitions; $run++) {
        $modified = $original.Replace('"Messenger"', ('"Messenger benchmark ' + $run + '"'))
        [IO.File]::WriteAllText($sourcePath, $modified, [Text.UTF8Encoding]::new($false))
        $timer = [Diagnostics.Stopwatch]::StartNew()
        cargo build --manifest-path $manifestPath --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Controlled rebuild failed' }
        $timer.Stop()
        $samples += $timer.Elapsed.TotalSeconds
    }
} finally {
    [IO.File]::WriteAllBytes($sourcePath, $sourceBytes)
    # Leave restored source newer than the experimental artifact, so a later
    # ordinary build cannot reuse the executable with the benchmark-only title.
    [IO.File]::SetLastWriteTimeUtc($sourcePath, [DateTime]::UtcNow)
    if ($null -eq $oldTarget) { Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue }
    else { $env:CARGO_TARGET_DIR = $oldTarget }
    Pop-Location
}
$sorted = @($samples | Sort-Object)
$middle = [int][Math]::Floor($sorted.Count/2)
$median = if ($sorted.Count % 2) { $sorted[$middle] } else { ($sorted[$middle-1]+$sorted[$middle])/2 }
$result = [ordered]@{kind='release wrapper rebuild after a controlled title edit'; samples=$samples; medianSeconds=$median; minSeconds=$sorted[0]; maxSeconds=$sorted[-1]}
New-Item -ItemType Directory -Force (Split-Path $outputPath -Parent) | Out-Null
$result | ConvertTo-Json | Set-Content -LiteralPath $outputPath
$result | ConvertTo-Json
