# Runs under Windows PowerShell 5.1 inside Windows Sandbox only.
param([Parameter(Mandatory)][string]$Step, [Parameter(Mandatory)][string]$Digest)
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or $PSScriptRoot -notmatch '^C:\\NsxCheck[0-9a-f]{32}$') { exit 90 }
$run = Split-Path -Leaf $PSScriptRoot
$work = Join-Path $env:TEMP $run
$env:NSX_DATA_DIR = Join-Path $work 'profile'
$setup = Join-Path $work 'NoteStackX-Setup.exe'
$upgrade = Join-Path $work 'Upgrade.exe'
$folder = Join-Path $env:LOCALAPPDATA 'Programs\NoteStackX'
$editor = Join-Path $folder 'NoteStackX.exe'
$maintenance = Join-Path $folder '.setup\maintenance.exe'
$guide = Join-Path $folder 'docs\GUIDE.md'
$note = Join-Path $folder "$run.txt"
$links = foreach ($location in 'Programs','DesktopDirectory') {
    Join-Path ([Environment]::GetFolderPath($location)) 'NoteStackX.lnk'
}
$app = 'com.avaxerrr.notestackx'
$uninstall = "Software\Microsoft\Windows\CurrentVersion\Uninstall\$app"
$cap = "Software\$app\Capabilities"
$command = 'Software\Classes\NoteStackX.Document\shell\open\command'
$primary = '.txt','.md','.nsx','.nsxd'
$custom = $primary + @('.rs','.py','.json','.env','.log')
$extensions = $custom + @('.cpp')
$classes = @{
    '.md' = 'NoteStackX.Document.3'
    '.nsx' = 'NoteStackX.Document.4'; '.nsxd' = 'NoteStackX.Document.4'
    '.rs' = 'NoteStackX.Document.5'; '.py' = 'NoteStackX.Document.5'; '.cpp' = 'NoteStackX.Document.5'
    '.json' = 'NoteStackX.Document.6'; '.env' = 'NoteStackX.Document.6'
}
function Get-DocumentClass([string]$Ext) {
    if ($classes.ContainsKey($Ext)) { return $classes[$Ext] }
    return 'NoteStackX.Document'
}

function Read-Registration([string]$Path,[string]$Name) {
    return [Microsoft.Win32.Registry]::GetValue("HKEY_CURRENT_USER\$Path",$Name,$null)
}
function Get-Defaults {
    foreach ($ext in $extensions) {
        $path = "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$ext\UserChoice"
        "$ext=$(Read-Registration $path 'ProgId')"
    }
}
function Test-OpenWith([string]$Ext) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Software\Classes\$Ext\OpenWithProgids")
    if (!$key) { return $false }
    try { return $key.GetValueNames() -contains (Get-DocumentClass $Ext) } finally { $key.Dispose() }
}
function Assert-Unregistered {
    if (Test-Path -LiteralPath "HKCU:\$uninstall") { throw 'Uninstall entry present' }
    if (Read-Registration 'Software\RegisteredApplications' $app) { throw 'Registration present' }
    foreach ($name in (@('NoteStackX.Document') + $classes.Values | Sort-Object -Unique)) {
        if (Read-Registration "Software\Classes\$name\shell\open\command" '') { throw 'Open command present' }
        if (Read-Registration "Software\Classes\$name\DefaultIcon" '') { throw 'Icon left behind' }
    }
    if (Read-Registration $cap 'ApplicationName') { throw 'Capabilities present' }
    foreach ($ext in $extensions) {
        if ((Test-OpenWith $ext) -or (Read-Registration "$cap\FileAssociations" $ext)) { throw 'File association present' }
    }
    foreach ($link in $links) {
        if (Test-Path -LiteralPath $link) { throw 'Shortcut present' }
    }
}
function Assert-Registered([string]$Version,[string[]]$Selected = $custom) {
    if ((Read-Registration $uninstall 'DisplayVersion') -ne $Version) { throw 'Wrong version' }
    if ((Read-Registration $uninstall 'DisplayName') -ne 'NoteStackX') { throw 'Wrong name' }
    if ((Read-Registration $uninstall 'InstallLocation') -ne $folder) { throw 'Wrong path' }
    if ((Read-Registration $uninstall 'UninstallString').Replace('/','\') -ne ('"' + $maintenance + '" uninstall --interactive')) { throw 'Wrong uninstaller' }
    if ((Read-Registration $uninstall 'QuietUninstallString').Replace('/','\') -ne ('"' + $maintenance + '" uninstall --silent')) { throw 'Wrong quiet uninstaller' }
    if ((Read-Registration 'Software\RegisteredApplications' $app) -ne $cap) { throw 'App registration missing' }
    if ((Read-Registration $command '') -ne ('"' + $editor + '" -- "%1"')) { throw 'Wrong open command' }
    foreach ($ext in $extensions) {
        $class = Get-DocumentClass $ext
        $mapping = Read-Registration "$cap\FileAssociations" $ext
        if ($Selected -notcontains $ext) {
            if ($mapping -or (Test-OpenWith $ext)) { throw 'Unselected extension registered' }
            continue
        }
        if ($mapping -ne $class) { throw 'Wrong ProgID' }
        $resource = if ($class -eq 'NoteStackX.Document') {2} else {[int]$class.Split('.')[-1]}
        if ((Read-Registration "Software\Classes\$class\DefaultIcon" '') -ne ('"' + $editor + '",-' + $resource)) { throw 'Wrong icon' }
        if ((Read-Registration "Software\Classes\$class\shell\open\command" '') -ne ('"' + $editor + '" -- "%1"')) { throw 'Wrong type command' }
        if (!(Test-OpenWith $ext)) { throw 'Open With missing' }
    }
    $shell = New-Object -ComObject WScript.Shell
    foreach ($link in $links) {
        if (!(Test-Path -LiteralPath $link)) { throw 'Missing shortcut' }
        if ($shell.CreateShortcut($link).TargetPath -ne $editor) { throw 'Shortcut target mismatch' }
    }
}
function Invoke-Setup([string]$Options,[int]$Code = 0,[string]$Binary = $setup) {
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $Binary
    $info.Arguments = "$Options --json"
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $child = [Diagnostics.Process]::Start($info)
    $output = $child.StandardOutput.ReadToEndAsync()
    if (!$child.WaitForExit(45000)) { throw "Timeout on $Options" }
    $json = $output.Result | ConvertFrom-Json
    if ($child.ExitCode -ne $Code -or $json.schema_version -ne 1 -or $json.success -ne ($Code -eq 0)) {
        throw "Unexpected $Options result $($child.ExitCode) $($json.error)"
    }
    return $json
}
function Wait-Window($Process,[string]$Title) {
    for ($i = 0; $i -lt 150; $i++) {
        $Process.Refresh()
        if ($Process.HasExited) { throw "Window exited early $($Process.ExitCode)" }
        if ($Process.MainWindowHandle -and $Process.MainWindowTitle.Contains($Title)) { return }
        Start-Sleep -Milliseconds 100
    }
    throw 'Window never appeared'
}
function Close-Window($Process,[int]$Code) {
    if (!$Process.CloseMainWindow() -or !$Process.WaitForExit(12000) -or $Process.ExitCode -ne $Code) {
        throw 'Window did not close normally'
    }
}

try {
    if ($Step -in 'Manual','Preflight') {
        $null = New-Item -Path $work -ItemType Directory
        Copy-Item -LiteralPath "$PSScriptRoot\NoteStackX-Setup.exe" -Destination $setup
    }
    if ((Get-FileHash -LiteralPath $setup).Hash -ne $Digest) { throw 'Setup digest mismatch' }
    if ($Step -eq 'Manual') {
        $wizard = Start-Process -FilePath $setup -WorkingDirectory $work -PassThru
        Wait-Window $wizard 'NoteStackX Setup'
        exit 73
    }
    $expected = Get-Content -LiteralPath "$PSScriptRoot\expected.json" -Raw | ConvertFrom-Json
    $baseline = Join-Path $work 'defaults.txt'
    if ($Step -ne 'Preflight' -and !(Test-Path -LiteralPath $baseline)) { throw 'Missing preflight' }
    switch ($Step) {
        Preflight {
            if (Test-Path -LiteralPath $folder) { throw 'An installation folder already exists' }
            if (Get-Process -Name NoteStackX -ErrorAction SilentlyContinue) { throw 'App already open' }
            Assert-Unregistered
            Copy-Item -LiteralPath "$PSScriptRoot\Upgrade.exe" -Destination $upgrade
            if ((Get-FileHash -LiteralPath $upgrade).Hash -ne $expected.upgradeHash) { throw 'Fixture digest mismatch' }
            [IO.File]::WriteAllLines($baseline,[string[]](Get-Defaults))
        }
        SetupWindow {
            $window = Start-Process -FilePath $setup -WorkingDirectory $work -PassThru
            Wait-Window $window 'NoteStackX Setup'
            Close-Window $window 3
            Assert-Unregistered
        }
        DryRun {
            $plan = Invoke-Setup 'install --dry-run'
            if (!$plan.dry_run -or $plan.changed -or (Test-Path -LiteralPath $folder)) { throw 'Dry run wrote files' }
            Assert-Unregistered
        }
        Install {
            $install = Invoke-Setup 'install --desktop true'
            if (!$install.changed -or !$install.installed -or $install.directory -ne $folder) { throw 'Unexpected install' }
            foreach ($file in $expected.files.psobject.Properties) {
                if ((Get-FileHash -LiteralPath (Join-Path $folder $file.Name)).Hash -ne $file.Value) { throw 'Package mismatch' }
            }
            if (!(Invoke-Setup 'verify').healthy) { throw 'Verification failed' }
        }
        Registration {
            Assert-Registered $expected.version $primary
            if (!(Invoke-Setup ("repair --extensions " + (($custom -replace '^\.', '') -join ','))).changed) { throw 'Selection unchanged' }
            Assert-Registered $expected.version
        }
        Repeat {
            if ((Invoke-Setup 'install').changed) { throw 'Repeat install changed files' }
        }
        Launch {
            [IO.File]::WriteAllText($note,$run)
            [IO.File]::WriteAllText("$work\second file.md",'# Sandbox')
            $window = Start-Process -FilePath $editor -ArgumentList "-- ""$note""" -WorkingDirectory $work -PassThru
            try {
                Wait-Window $window "$run.txt"
                $second = Start-Process -FilePath $editor -ArgumentList "-- ""$work\second file.md""" -WorkingDirectory $work -PassThru
                if (!$second.WaitForExit(12000) -or $second.ExitCode -ne 0) { throw 'Second launch failed' }
                Wait-Window $window 'second file.md'
                if ((Invoke-Setup 'uninstall' 1).error -notlike '*Close NoteStackX*') { throw 'Missing running-app protection' }
                if ($window.HasExited) { throw 'Uninstall stopped the editor' }
            } finally {
                if (!$window.HasExited) { Close-Window $window 0 }
            }
            if (!(Test-Path -LiteralPath "$env:NSX_DATA_DIR\session.sqlite3")) { throw 'Missing recovery database' }
        }
        Repair {
            if ((Get-FileHash -LiteralPath $guide).Hash -ne $expected.files.'docs\GUIDE.md') { throw 'Unexpected guide' }
            [IO.File]::WriteAllText($guide,'damaged fixture')
            if ((Invoke-Setup 'verify' 3).healthy) { throw 'Corruption undetected' }
            if (!(Invoke-Setup 'repair').changed -or !(Invoke-Setup 'verify').healthy) { throw 'Repair failed' }
            if ((Get-FileHash -LiteralPath $guide).Hash -ne $expected.files.'docs\GUIDE.md') { throw 'Incorrect repair' }
        }
        Upgrade {
            if (!(Invoke-Setup 'upgrade' 0 $upgrade).changed) { throw 'Upgrade failed' }
            if ((Get-FileHash -LiteralPath $guide).Hash -ne $expected.guide) { throw 'Guide not replaced' }
            Assert-Registered $expected.upgraded
        }
        Downgrade {
            if ((Invoke-Setup 'install' 1).error -notlike '*Downgrades are blocked*') { throw 'Unexpected downgrade result' }
            if (!(Invoke-Setup 'verify' 0 $upgrade).healthy) { throw 'Damaged upgrade' }
            Assert-Registered $expected.upgraded
        }
        Uninstall {
            $session = "$env:NSX_DATA_DIR\session.sqlite3"
            $hash = (Get-FileHash -LiteralPath $session).Hash
            if (!(Invoke-Setup 'uninstall' 0 $maintenance).changed) { throw 'Uninstall failed' }
            if ((Invoke-Setup 'status').installed -or (Invoke-Setup 'uninstall').changed) { throw 'Still installed' }
            Assert-Unregistered
            if ((Get-FileHash -LiteralPath $session).Hash -ne $hash) { throw 'Recovery data changed' }
            if ([IO.File]::ReadAllText($note) -cne $run) { throw 'User file changed' }
            if (@(Get-ChildItem -LiteralPath $folder -Force).Count -ne 1) { throw 'Unexpected leftovers' }
        }
        Cleanup {
            if ([IO.File]::ReadAllText($note) -cne $run) { throw 'Unknown file' }
            Remove-Item -LiteralPath $note
            [IO.Directory]::Delete($folder,$false)
            Remove-Item -LiteralPath $setup,$upgrade
        }
        default { throw 'Unknown step' }
    }
    if (Compare-Object ([IO.File]::ReadAllLines($baseline)) (Get-Defaults)) { throw 'Windows defaults changed' }
    # WSB returns only the exit code. Never count an empty response as a pass.
    exit 73
} catch {
    $line = $_.InvocationInfo.ScriptLineNumber
    if (Test-Path -LiteralPath $work) {
        [IO.File]::WriteAllText("$work\failure.txt","$Step $line $($_.Exception.Message)")
    }
    exit (1000 + $line)
}
