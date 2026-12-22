# Interactive Windows smoke check. Only launch and close our own disposable profiles.
[CmdletBinding()]
param([string]$Executable = "$PSScriptRoot/../target/release/notestackx.exe")
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$root = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("nsx-launch-" + [guid]::NewGuid()))
$previous = $env:NSX_DATA_DIR
$children = [System.Collections.Generic.List[System.Diagnostics.Process]]::new()
if (-not ('NsxLaunchWindow' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NsxLaunchWindow {
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd, int command);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
}
'@
}

function Start-TestEditor([string]$Arguments) {
    $options = @{ FilePath = $exe; WorkingDirectory = $root.FullName; PassThru = $true }
    if ($Arguments) { $options.ArgumentList = $Arguments }
    $child = Start-Process @options
    $children.Add($child)
    return $child
}

function Wait-TestWindow($Child, [string]$Name) {
    for ($i = 0; $i -lt 120; $i++) {
        $Child.Refresh()
        if ($Child.HasExited) { throw "Window exited while waiting for $Name" }
        if ($Child.MainWindowHandle -and $Child.MainWindowTitle.Contains($Name)) { return }
        Start-Sleep -Milliseconds 50
    }
    throw "Expected $Name in test window title, got $($Child.MainWindowTitle)"
}

function Assert-Forwarded($Child) {
    if (!$Child.WaitForExit(8000) -or $Child.ExitCode -ne 0) { throw "Secondary launch did not exit cleanly" }
}

function Close-TestEditor($Child) {
    if (!$Child.CloseMainWindow() -or !$Child.WaitForExit(8000) -or $Child.ExitCode -ne 0) {
        throw "Test window did not close cleanly"
    }
}

try {
    $profileDir = Join-Path $root 'profile'
    $env:NSX_DATA_DIR = $profileDir
    $first = 'first.txt'
    $second = 'two words λ.md'
    $third = 'third.txt'
    foreach ($name in @($first,$second,$third)) {
        [IO.File]::WriteAllText((Join-Path $root $name), "Disposable test")
    }
    $owner = Start-TestEditor $first
    Wait-TestWindow $owner $first
    Assert-Forwarded (Start-TestEditor "-- ""$second""")
    Wait-TestWindow $owner $second
    [void][NsxLaunchWindow]::ShowWindowAsync($owner.MainWindowHandle, 6)
    Start-Sleep -Milliseconds 350
    if (![NsxLaunchWindow]::IsIconic($owner.MainWindowHandle)) { throw "Minimize failed" }
    Assert-Forwarded (Start-TestEditor '')
    for ($i = 0; $i -lt 60 -and [NsxLaunchWindow]::IsIconic($owner.MainWindowHandle); $i++) {
        Start-Sleep -Milliseconds 50
    }
    if ([NsxLaunchWindow]::IsIconic($owner.MainWindowHandle)) { throw "Window stayed minimized" }
    Wait-TestWindow $owner $second
    Assert-Forwarded (Start-TestEditor $first)
    Wait-TestWindow $owner $first
    $private = Start-TestEditor "--private $third"
    Wait-TestWindow $private $third
    Wait-TestWindow $owner $first
    Close-TestEditor $private
    $env:NSX_DATA_DIR = Join-Path $root 'other'
    $other = Start-TestEditor $third
    Wait-TestWindow $other $third
    Close-TestEditor $other
    $env:NSX_DATA_DIR = $profileDir
    Assert-Forwarded (Start-TestEditor "$third ""$second""")
    Wait-TestWindow $owner $third
    Close-TestEditor $owner
    if (Test-Path -LiteralPath (Join-Path $profileDir 'window-v1.bin')) { throw "Stale window endpoint" }
    $reopened = Start-TestEditor ''
    Wait-TestWindow $reopened $third
    Close-TestEditor $reopened

    # A burst of launches can arrive before the first window has been created.
    $env:NSX_DATA_DIR = Join-Path $root 'race'
    $burst = @(Start-TestEditor $first; Start-TestEditor """$second"""; Start-TestEditor $third)
    for ($i = 0; $i -lt 160; $i++) {
        $running = @($burst | Where-Object { !$_.HasExited })
        if ($running.Count -le 1) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($running.Count -ne 1) { throw "Expected one owner after concurrent startup" }
    foreach ($child in $burst) {
        if ($child.HasExited) { Assert-Forwarded $child }
    }
    Wait-TestWindow $running[0] 'NoteStackX'
    Assert-Forwarded (Start-TestEditor $first)
    Wait-TestWindow $running[0] $first
    Close-TestEditor $running[0]
    Write-Output "Passed launch, restore, existing tab, private mode, profile isolation, batch, restart, concurrent startup and cleanup"
} finally {
    foreach ($child in $children) {
        if (!$child.HasExited) { $child.Kill(); [void]$child.WaitForExit(4000) }
        $child.Dispose()
    }
    $env:NSX_DATA_DIR = $previous
    $resolved = (Resolve-Path -LiteralPath $root.FullName).Path
    if ($resolved -eq $root.FullName -and $root.Name -match '^nsx-launch-[0-9a-f-]{36}$' -and
        (Split-Path -Parent $resolved) -eq (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).Path.TrimEnd('\')) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
