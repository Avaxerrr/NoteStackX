#requires -Version 7.2
[CmdletBinding()]
param([switch]$Automated, [switch]$UseRunning, [switch]$KeepOpen, [switch]$Json)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$wsb = (Get-Command wsb.exe -CommandType Application).Source
function Invoke-SandboxCli([string[]]$Options) {
    $result = & $wsb @Options --raw 2>&1 | Out-String
    if ($LASTEXITCODE) { throw "Windows Sandbox $($Options[0]) failed. $result" }
    if ($result.Trim()) { return ($result | ConvertFrom-Json) }
}

# Compare only installer-owned state and default choices. Keep values out of reports.
function Get-HostState {
    $app = 'com.avaxerrr.notestackx'
    $classes = 'NoteStackX.Document','NoteStackX.Document.3','NoteStackX.Document.4','NoteStackX.Document.5','NoteStackX.Document.6'
    $keys = @(
        "Software\Microsoft\Windows\CurrentVersion\Uninstall\$app"
        "Software\$app\Capabilities"
        "Software\$app\Capabilities\FileAssociations"
        foreach ($name in $classes) {
            "Software\Classes\$name\shell\open\command"
            "Software\Classes\$name\DefaultIcon"
        }
        'Software\RegisteredApplications'
        foreach ($ext in '.txt','.md','.nsx','.nsxd','.rs','.json','.env','.log','.py','.cpp') {
            "Software\Classes\$ext\OpenWithProgids"
            "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$ext\UserChoice"
        }
    )
    $state = [ordered]@{}
    foreach ($path in $keys) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($path)
        if (!$key) { continue }
        try {
            foreach ($name in ($key.GetValueNames() | Sort-Object)) {
                if ($path.EndsWith('RegisteredApplications') -and $name -ne $app) { continue }
                if ($path.EndsWith('OpenWithProgids') -and $name -notin $classes) { continue }
                $state["$path\$name"] = $key.GetValue($name)
            }
        } finally { $key.Dispose() }
    }
    foreach ($location in 'Programs','DesktopDirectory') {
        $link = Join-Path ([Environment]::GetFolderPath($location)) 'NoteStackX.lnk'
        if (Test-Path -LiteralPath $link) { $state[$location] = (Get-FileHash -LiteralPath $link).Hash }
    }
    $state['directory'] = Test-Path -LiteralPath "$env:LOCALAPPDATA\Programs\NoteStackX"
    return ($state | ConvertTo-Json -Compress)
}

function New-UpgradeFixture {
    $payload = Join-Path $work 'payload'
    Expand-Archive -LiteralPath "$root\..\dist\NoteStackX-Windows-x64.zip" -DestinationPath $payload
    $version = (Get-Item -LiteralPath "$payload\NoteStackX.exe").VersionInfo.ProductVersion
    if ($version -ne $report.version -or $version -notmatch '^\d+\.\d+\.\d+$') {
        throw 'Package the standard ZIP and setup from the same release first.'
    }
    $v = [version]$version
    $next = "$($v.Major).$($v.Minor).$($v.Build + 1)"
    $spec = Get-Content -LiteralPath "$root\examples\notestackx\installer.toml" -Raw
    $spec = $spec -replace '(?m)^version = "[^"]+"', ('version = "' + $next + '"')
    [IO.File]::WriteAllText("$work\installer.toml", $spec)
    $files = [ordered]@{}
    foreach ($file in Get-ChildItem -LiteralPath $payload -File -Recurse) {
        $files[[IO.Path]::GetRelativePath($payload,$file.FullName)] = (Get-FileHash -LiteralPath $file.FullName).Hash
    }
    [IO.File]::AppendAllText("$payload\docs\GUIDE.md", [Environment]::NewLine + 'Sandbox upgrade fixture')
    $result = & "$root\target\release\installer-builder.exe" build --source $payload --config "$work\installer.toml" --output "$share\Upgrade.exe" --json
    if ($LASTEXITCODE) { throw "Could not build upgrade fixture. $result" }
    $report.fixtureVersion = $next
    $expected = @{
        version = $version
        files = $files
        upgraded = $next
        guide = (Get-FileHash -LiteralPath "$payload\docs\GUIDE.md").Hash
        upgradeHash = (Get-FileHash -LiteralPath "$share\Upgrade.exe").Hash
    }
    [IO.File]::WriteAllText("$share\expected.json", ($expected | ConvertTo-Json))
}

function Remove-StagedInputs {
    # Only this invocation's generated files. WSB can keep the share itself mounted.
    $base = (Resolve-Path -LiteralPath "$root\target\sandbox").Path
    $path = (Resolve-Path -LiteralPath $work).Path
    if ($run -notmatch '^[0-9a-f]{32}$' -or $path -ne (Join-Path $base $run)) {
        throw 'Unexpected sandbox staging directory.'
    }
    foreach ($name in 'payload','inputs\NoteStackX-Setup.exe','inputs\Upgrade.exe') {
        $item = Join-Path $path $name
        if (Test-Path -LiteralPath $item) {
            if ((Resolve-Path -LiteralPath $item).Path -ne $item) { throw 'Unexpected staging path.' }
            Remove-Item -LiteralPath $item -Recurse -Force
        }
    }
}

$running = @((Invoke-SandboxCli @('list')).WindowsSandboxEnvironments | Where-Object Id)
if ($UseRunning -and $running.Count -ne 1) { throw 'Expected exactly one open Windows Sandbox.' }
if (!$UseRunning -and $running.Count) { throw 'An existing Sandbox is open. Use -UseRunning to opt in to testing in that session.' }
$id = if ($UseRunning) { [guid]$running[0].Id } else { [guid]::NewGuid() }
$run = [guid]::NewGuid().ToString('N')
$work = Join-Path $root "target\sandbox\$run"
$share = (New-Item -ItemType Directory -Path "$work\inputs").FullName
$guest = "C:\NsxCheck$run"
Copy-Item -LiteralPath "$root\dist\NoteStackX-Setup.exe","$PSScriptRoot\guest.ps1" -Destination $share
$setup = Get-Item -LiteralPath "$share\NoteStackX-Setup.exe"
$report = [ordered]@{
    startedUtc = [DateTime]::UtcNow.ToString('o')
    version = $setup.VersionInfo.ProductVersion
    sha256 = (Get-FileHash -LiteralPath $setup.FullName).Hash
    automated = [bool]$Automated
    reusedSandbox = [bool]$UseRunning
    checks = @()
    success = $false
}
$before = Get-HostState
$owned = $false
try {
    if ($Automated) { New-UpgradeFixture }
    if (!$UseRunning) {
        $config = Get-Content -LiteralPath "$PSScriptRoot\test.wsb" -Raw
        $null = Invoke-SandboxCli @('start','--id',$id,'--config',$config)
        $owned = $true
        # A new guest needs its first console connection to create ExistingLogin.
        Start-Process -FilePath $wsb -ArgumentList "connect --id $id" -WindowStyle Hidden
    }
    # Cold boots can finish before the disposable user's desktop is ready.
    for ($attempt = 0; ; $attempt++) {
        try {
            $ready = Invoke-SandboxCli @('exec','--id',$id,'-r','ExistingLogin','-c','cmd.exe /d /c exit 73')
            if ($ready.ExitCode -eq 73) { break }
        } catch { if ($attempt -ge 44) { throw } }
        if ($attempt -ge 44) { throw 'Sandbox desktop did not become ready.' }
        Start-Sleep -Seconds 2
    }
    # WSB shares are read-only unless --allow-write is supplied.
    $null = Invoke-SandboxCli @('share','--id',$id,'--host-path',$share,'--sandbox-path',$guest)
    $steps = if ($Automated) {
        'Preflight','SetupWindow','DryRun','Install','Registration','Repeat','Launch','Repair','Upgrade','Downgrade','Uninstall','Cleanup'
    } else { 'Manual' }
    foreach ($step in $steps) {
        if (!$Json) { Write-Host "Windows Sandbox - $step" }
        $cmd = "powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File $guest\guest.ps1 -Step $step -Digest $($report.sha256)"
        $result = Invoke-SandboxCli @('exec','--id',$id,'-r','ExistingLogin','-c',$cmd)
        $passed = $result.ExitCode -eq 73
        $report.checks += [ordered]@{ step = $step; passed = $passed; guestCode = $result.ExitCode }
        if (!$passed) {
            throw "Sandbox $step failed (guest code $($result.ExitCode)). See guest.ps1 (1000 + line number) and $guest in the VM."
        }
    }
    Remove-StagedInputs
    $report.success = $true
} catch {
    $report.error = $_.Exception.Message
    throw
} finally {
    try {
        if ($owned -and $Automated -and !$KeepOpen) {
            $null = Invoke-SandboxCli @('stop','--id',$id)
        }
    } catch {
        $report.success = $false
        $report.error = $_.Exception.Message
        throw
    } finally {
        $report.hostUnchanged = (Get-HostState) -ceq $before
        $report.success = $report.success -and $report.hostUnchanged
        $report.finishedUtc = [DateTime]::UtcNow.ToString('o')
        $output = $report | ConvertTo-Json -Depth 5
        [IO.File]::WriteAllText("$work\report.json", $output)
        [IO.File]::WriteAllText("$root\target\sandbox\latest.json", $output)
        if ($Json) { $output } else { Write-Host "Report saved to $work\report.json" }
        if (!$report.hostUnchanged) { throw 'Host registrations, shortcuts or installation directory changed during the test.' }
    }
}
