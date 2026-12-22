# Run from the repository root. Only the experimental build uses this Cargo path override.
$ErrorActionPreference = 'Stop'
$hostTarget = (rustc -vV | Select-String '^host: ').Line.Substring(6)
$metadata = cargo metadata --locked --features gpu --format-version 1 --filter-platform $hostTarget
if ($LASTEXITCODE) { throw 'Could not locate locked renderer sources' }
$crate = ($metadata | ConvertFrom-Json).packages | Where-Object { $_.name -eq 'iced_wgpu' }
if (@($crate).Count -ne 1 -or $crate.version -ne '0.14.0') {
    throw 'Revalidate compact-gpu.patch against the new Iced renderer before building'
}
$source = Split-Path -LiteralPath $crate.manifest_path
$copy = 'target/compact-gpu/iced_wgpu'
New-Item -ItemType Directory -Force -Path $copy | Out-Null
foreach ($item in 'Cargo.toml', 'README.md', 'src') {
    Copy-Item -LiteralPath (Join-Path $source $item) -Destination $copy -Recurse -Force
}
git apply --directory=$copy --whitespace=error -- scripts/compact-gpu.patch
if ($LASTEXITCODE) { throw 'Compact renderer patch failed' }
"paths=['$copy']"
