param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$BinaryName,
    [string[]]$Configurations = @('s-full', 's-thin', 'z-full', 'z-thin', '2-full', '2-thin', '3-full', '3-thin'),
    [ValidateRange(3, 20)][int]$Repetitions = 3,
    [string]$OutputDirectory = 'benchmark-results/builds',
    [switch]$KeepTargets
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$manifestPath = (Resolve-Path -LiteralPath $Manifest).Path
$outputPath = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $outputPath | Out-Null
$saved = @{}
foreach ($key in @('CARGO_TARGET_DIR', 'CARGO_PROFILE_RELEASE_OPT_LEVEL', 'CARGO_PROFILE_RELEASE_LTO')) {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
$rows = @()
Push-Location (Split-Path $manifestPath -Parent)
try {
    foreach ($configuration in $Configurations) {
        $parts = $configuration.Split('-')
        if ($parts.Length -ne 2 -or $parts[0] -notin @('s', 'z', '2', '3') -or $parts[1] -notin @('full', 'thin')) { throw 'Invalid configuration' }
        $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = $parts[0]
        $env:CARGO_PROFILE_RELEASE_LTO = if ($parts[1] -eq 'full') { 'true' } else { 'thin' }
        for ($run = 1; $run -le $Repetitions; $run++) {
            # Unique empty target directories: no deletion or accidental warm build.
            $env:CARGO_TARGET_DIR = Join-Path $outputPath ($configuration + '-' + [guid]::NewGuid().ToString('N'))
            foreach ($kind in @('clean', 'no-change')) {
                $timer = [Diagnostics.Stopwatch]::StartNew()
                cargo build --manifest-path $manifestPath --release --locked
                if ($LASTEXITCODE -ne 0) { throw 'Build failed; exclude this sample' }
                $timer.Stop()
                $binary = Join-Path $env:CARGO_TARGET_DIR "release/$BinaryName.exe"
                $rows += [pscustomobject]@{ configuration=$configuration; run=$run; kind=$kind; seconds=$timer.Elapsed.TotalSeconds; exeBytes=(Get-Item -LiteralPath $binary).Length }
                $rows | ConvertTo-Json | Set-Content (Join-Path $outputPath 'samples.json')
            }
            if (-not $KeepTargets) {
                $resolvedTarget = (Resolve-Path -LiteralPath $env:CARGO_TARGET_DIR).Path
                if (-not $resolvedTarget.StartsWith($outputPath + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Target directory escaped the measurement workspace' }
                Remove-Item -LiteralPath $resolvedTarget -Recurse -Force
            }
        }
    }
} finally {
    foreach ($key in $saved.Keys) {
        if ($null -eq $saved[$key]) { Remove-Item -LiteralPath "Env:$key" -ErrorAction SilentlyContinue }
        else { [Environment]::SetEnvironmentVariable($key, $saved[$key], 'Process') }
    }
    Pop-Location
}
$rows | Group-Object configuration,kind | ForEach-Object {
    $values = @($_.Group.seconds | Sort-Object)
    $middle = [int][Math]::Floor($values.Count / 2)
    $median = if ($values.Count % 2) { $values[$middle] } else { ($values[$middle-1]+$values[$middle])/2 }
    [pscustomobject]@{ group=$_.Name; medianSeconds=$median; minSeconds=$values[0]; maxSeconds=$values[-1]; exeBytes=$_.Group[0].exeBytes }
} | Tee-Object -Variable summary | Format-Table
$summary | ConvertTo-Json | Set-Content (Join-Path $outputPath 'summary.json')
