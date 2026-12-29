# Assemble the files consumed by the Windows release workflow.
[CmdletBinding()]
param([string]$Tag, [switch]$VerifyOnly, [string]$SetupWeaveRoot = $env:SETUPWEAVE_ROOT)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (!$SetupWeaveRoot) { $SetupWeaveRoot = Join-Path $root '../SetupWeave' }
if (!(Test-Path -LiteralPath (Join-Path $SetupWeaveRoot 'build-notestackx.ps1') -PathType Leaf)) {
    throw 'Place SetupWeave beside the editor checkout or pass -SetupWeaveRoot with its path.'
}
$SetupWeaveRoot = (Resolve-Path -LiteralPath $SetupWeaveRoot).Path
$previousEditorRoot = $env:NOTESTACKX_ROOT
Push-Location -LiteralPath $root
try {
    $metadata = cargo metadata --no-deps --locked --format-version 1
    if ($LASTEXITCODE) { throw 'Unable to read Cargo metadata' }
    $version = (($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'notestackx').version
    if ($version -notmatch '^\d+\.\d+\.\d+$' -or ($Tag -and $Tag -cne "v$version")) {
        throw "Expected stable release tag v$version"
    }
    if ((rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Release packages require a Windows x64 MSVC host.'
    }
    if (!(Get-Content docs/WHATS-NEW.md -Raw).Trim()) { throw 'Missing release notes' }
    $assets = Join-Path $root 'target/release-assets'
    if (!$VerifyOnly -and (Test-Path -LiteralPath $assets)) {
        throw 'Use a clean release-assets directory to avoid including stale files.'
    }
    if (!$VerifyOnly) {
        & ./scripts/package.ps1 -Portable
        & ./scripts/package.ps1
        $env:NOTESTACKX_ROOT = $root
        & (Join-Path $SetupWeaveRoot 'build-notestackx.ps1')
    }
    # The standard ZIP is an internal input to SetupWeave only.
    $installer = 'NoteStackX-Installer.exe'
    $name = 'NoteStackX-Portable'
    $exe = Get-Item -LiteralPath "dist/$name.exe"
    $zip = Get-Item -LiteralPath "dist/$name.zip"
    if ($exe.VersionInfo.FileDescription -cne 'NoteStackX Portable') { throw 'Expected the portable build.' }
    if ($exe.VersionInfo.ProductName -cne 'NoteStackX' -or $exe.VersionInfo.ProductVersion -cne $version -or $exe.Length -gt 64MB) {
        throw "Unexpected executable metadata for $name"
    }
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe.FullName).Hash.ToLowerInvariant()
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zip.FullName)
    try {
        $license = $archive.GetEntry('LICENSE')
        if (!$license) { throw "Missing MIT license for $name" }
        $stream = $license.Open()
        try {
            if ((Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash -ne (Get-FileHash -Algorithm SHA256 -LiteralPath 'LICENSE').Hash) {
                throw "License mismatch for $name"
            }
        } finally { $stream.Dispose() }
        $entry = $archive.GetEntry($exe.Name)
        if (!$entry) { throw "Missing $name in package" }
        $stream = $entry.Open()
        try {
            if ((Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash -ne $hash) { throw "Package mismatch for $name" }
        } finally { $stream.Dispose() }
    } finally { $archive.Dispose() }
    $checksums = @(
        "$hash  $($exe.Name)"
        "$((Get-FileHash -Algorithm SHA256 -LiteralPath $zip.FullName).Hash.ToLowerInvariant())  $($zip.Name)"
    )
    $setup = Get-Item -LiteralPath (Join-Path $SetupWeaveRoot 'dist/NoteStackX-Setup.exe')
    if ($setup.VersionInfo.ProductName -cne 'NoteStackX' -or $setup.VersionInfo.ProductVersion -cne $version -or $setup.Length -gt 64MB) {
        throw 'Unexpected setup metadata'
    }
    # Older bundled installer revisions cannot offer a shared installation.
    $sandbox = New-Item -ItemType Directory -Path (Join-Path $root ("target/scope-check-" + [guid]::NewGuid()))
    $result = & $setup.FullName install --sandbox $sandbox.FullName --all-users --dry-run --json | Out-String
    if ($LASTEXITCODE -ne 0 -or ($result | ConvertFrom-Json).scope -ne 'machine') {
        throw 'Use a SetupWeave revision with shared installation enabled for NoteStackX.'
    }
    $checksums += "$((Get-FileHash -Algorithm SHA256 -LiteralPath $setup.FullName).Hash.ToLowerInvariant())  $installer"
    if (!$VerifyOnly) {
        New-Item -ItemType Directory -Path $assets | Out-Null
        Copy-Item -LiteralPath $setup.FullName -Destination (Join-Path $assets $installer)
        Copy-Item -LiteralPath $exe.FullName,$zip.FullName -Destination $assets
        Copy-Item -LiteralPath 'docs/WHATS-NEW.md' -Destination $assets
        $checksums | Set-Content -LiteralPath (Join-Path $assets 'SHA256SUMS.txt') -Encoding ascii
    }
    Write-Output "Verified $($checksums.Count) release files for v$version"
} finally {
    $env:NOTESTACKX_ROOT = $previousEditorRoot
    Pop-Location
}
