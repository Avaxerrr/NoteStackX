[CmdletBinding()]
param([switch]$Gpu, [switch]$CompactGpu)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Push-Location -LiteralPath $root
try {
    $features = @()
    $name = 'NoteStackX'
    $options = @()
    if ($CompactGpu -and $Gpu) { throw 'Choose either -Gpu or -CompactGpu' }
    if ($CompactGpu -or $Gpu) {
        $features = @('--features', 'gpu')
        $name = 'NoteStackX-GPU'
    }
    if ($CompactGpu) {
        $features = @('--features', 'compact-gpu')
        $options = @('--config', (& "$PSScriptRoot/compact-gpu.ps1"))
        $name = 'NoteStackX-Compact'
    }
    cargo @options test --release --locked --workspace @features
    if ($LASTEXITCODE -ne 0) { throw 'Release tests failed' }
    cargo @options build --locked --release @features
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $output = Join-Path $root 'dist'
    New-Item -Path $output -ItemType Directory -Force | Out-Null
    $exe = Join-Path $output "$name.exe"
    # An identical executable may already be running while we update the guides or launcher.
    $binary = Join-Path $root 'target/release/notestackx.exe'
    if (!(Test-Path -LiteralPath $exe) -or (Get-FileHash -LiteralPath $binary).Hash -ne (Get-FileHash -LiteralPath $exe).Hash) {
        Copy-Item -LiteralPath $binary -Destination $exe -Force
    }
    # Do not zip the output folder. It can contain portable user profiles.
    $archive = Join-Path $output "$name-Windows-x64.zip"
    # Stage only the published guides and notices in a fresh directory.
    $published = @(
        'GUIDE.md', 'EDITOR-TOOLS.md', 'FILE-OPTIONS.md', 'IMAGES.md',
        'NSXD.md', 'PRINTING.md', 'RICH.md', 'WHATS-NEW.md', 'COSMIC-TEXT-LICENSE.txt',
        'ICED-LICENSE.txt', 'SCOWL-LICENSE.txt', 'SPELLBOOK-LICENSE.txt'
    )
    $staging = Join-Path $root ('target/package-' + [guid]::NewGuid().ToString('N'))
    $guides = New-Item -ItemType Directory -Path (Join-Path $staging 'docs') -Force
    foreach ($filename in $published) {
        Copy-Item -LiteralPath (Join-Path $root "docs/$filename") -Destination $guides.FullName
    }
    $files = @($exe, (Join-Path $root 'README.md'), (Join-Path $root 'LICENSE'), $guides.FullName)
    if ($Gpu) {
        $launcher = Join-Path $output 'NoteStackX-OpenGL.cmd'
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'NoteStackX-OpenGL.cmd') -Destination $launcher -Force
        $files += $launcher
    }
    Compress-Archive -LiteralPath $files -DestinationPath $archive -Force
    Get-Item -LiteralPath $exe,$archive | Select-Object Name, Length
} finally {
    Pop-Location
}

