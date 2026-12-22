# Consumes only the standard edition's publishable ZIP.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
$oldIcon = $env:SETUP_ICON
$oldProduct = $env:SETUP_PRODUCT
$oldVersion = $env:SETUP_VERSION
try {
    $null = New-Item -ItemType Directory -Force -Path target,dist
    $stage = New-Item -ItemType Directory -Path (Join-Path 'target' ("package-" + [guid]::NewGuid()))
    $source = Join-Path $stage.FullName 'payload'
    Expand-Archive -LiteralPath '../dist/NoteStackX-Windows-x64.zip' -DestinationPath $source
    $app = Get-Item -LiteralPath (Join-Path $source 'NoteStackX.exe')
    $env:SETUP_VERSION = $app.VersionInfo.ProductVersion
    $env:SETUP_PRODUCT = $app.VersionInfo.ProductName
    if ($env:SETUP_PRODUCT -cne 'NoteStackX' -or $env:SETUP_VERSION -notmatch '^\d+\.\d+\.\d+$') {throw 'Unexpected application metadata'}
    $env:SETUP_ICON = Get-ChildItem -LiteralPath '../target/release/build' -Recurse -Filter 'NoteStackX.ico' -File |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (!$env:SETUP_ICON) {throw 'Build the editor using scripts/package.ps1 first.'}
    $config = Join-Path $stage.FullName 'installer.toml'
    $spec = Get-Content -LiteralPath 'examples/notestackx/installer.toml' -Raw
    $spec = $spec -replace '(?m)^version = "[^"]+"', ('version = "' + $env:SETUP_VERSION + '"')
    [IO.File]::WriteAllText($config, $spec)
    cargo build --locked --workspace --release
    if ($LASTEXITCODE) {throw 'Installer build failed'}
    $package = Join-Path $stage.FullName 'NoteStackX-Setup.exe'
    & ./target/release/installer-builder.exe build --source $source --config $config --output $package --json
    if ($LASTEXITCODE) {throw 'Package validation failed'}
    & ./test-package.ps1 -Setup $package -Payload $source
    Copy-Item -LiteralPath $package -Destination 'dist/NoteStackX-Setup.exe' -Force
    Get-Item -LiteralPath 'dist/NoteStackX-Setup.exe' | Select-Object Name,Length
} finally {
    $env:SETUP_PRODUCT = $oldProduct
    $env:SETUP_ICON = $oldIcon
    $env:SETUP_VERSION = $oldVersion
    Pop-Location
}
