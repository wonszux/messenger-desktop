param([string]$Manifest = 'Cargo.toml')
$ErrorActionPreference='Stop'
$metadata = cargo metadata --manifest-path $Manifest --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$nodes=@{}
foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id]=$node }
$seen=[Collections.Generic.HashSet[string]]::new()
$pending=[Collections.Generic.Stack[string]]::new()
$pending.Push($metadata.resolve.root)
while ($pending.Count) {
    $id=$pending.Pop()
    if ($seen.Add($id)) { foreach ($dep in $nodes[$id].deps) { $pending.Push($dep.pkg) } }
}
$lock = Join-Path (Split-Path (Resolve-Path $Manifest).Path -Parent) 'Cargo.lock'
[pscustomobject]@{windowsDirect=$nodes[$metadata.resolve.root].deps.Count; windowsDependencies=$seen.Count-1; allLockPackages=(Select-String '^\[\[package\]\]' -LiteralPath $lock).Count-1}
