# End-to-end checks never register an app with the real Windows account.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Payload)
$ErrorActionPreference = 'Stop'
$dir = New-Item -ItemType Directory -Path (Join-Path $PSScriptRoot ('target/smoke-' + [guid]::NewGuid()))
$box = $dir.FullName
function Invoke-SetupCheck([string[]]$Options, [int]$Expected = 0, [string]$Binary = $Setup) {
    $lines = & $Binary @Options --sandbox $box --json | Out-String
    if ($LASTEXITCODE -ne $Expected) {throw "Unexpected setup result $LASTEXITCODE $lines"}
    $json = $lines | ConvertFrom-Json
    if ($json.schema_version -ne 1 -or ($Expected -eq 0) -ne $json.success) {throw "Invalid setup report $lines"}
    return $json
}
$plan = Invoke-SetupCheck @('install','--dry-run')
if ($plan.changed -or (Test-Path -LiteralPath $plan.directory)) {throw 'Dry run wrote app files'}
$install = Invoke-SetupCheck @('install','--desktop','true')
if (!$install.changed -or !$install.installed) {throw 'Installation failed'}
if ((Invoke-SetupCheck @('install')).changed) {throw 'Repeated install changed files'}
$folder = $install.directory
if ($folder -ne (Join-Path $box 'LocalAppData/Programs/NoteStackX')) {throw 'Unexpected test folder'}
# Check the complete icon mapping, including types outside the default set.
$receipt = Get-Content -LiteralPath (Join-Path $folder '.setup/receipt.json') -Raw | ConvertFrom-Json
$types = $receipt.index.config.associations
if ($types.default_icon -ne 2) {throw 'Unexpected text icon'}
$icons = @{ 'Programming and scripting' = 5; 'Configuration and data' = 6 }
foreach ($name in $icons.Keys) {
    $group = $types.groups | Where-Object name -eq $name
    if (!$group.extensions) {throw "Missing group $name"}
    foreach ($extension in $group.extensions) {
        if ($types.icons.$extension -ne $icons[$name]) {throw "Wrong icon for .$extension"}
    }
}
foreach ($file in (Get-ChildItem -LiteralPath $Payload -File -Recurse)) {
    $relative = [IO.Path]::GetRelativePath($Payload,$file.FullName)
    if ((Get-FileHash -LiteralPath $file.FullName).Hash -cne (Get-FileHash -LiteralPath (Join-Path $folder $relative)).Hash) {throw "Payload mismatch $relative"}
}
foreach ($link in 'Programs/NoteStackX.lnk','Desktop/NoteStackX.lnk') {
    if (!(Test-Path -LiteralPath (Join-Path $box $link))) {throw "Missing shortcut $link"}
}
if (!(Invoke-SetupCheck @('verify')).healthy) {throw 'Verification failed'}
$userFile = Join-Path $folder 'user-note.txt'
[IO.File]::WriteAllText($userFile,'preserve')
[IO.File]::WriteAllText((Join-Path $folder 'docs/GUIDE.md'),'damaged fixture')
$null = Invoke-SetupCheck @('verify') 3
$null = Invoke-SetupCheck @('repair')
if (!(Invoke-SetupCheck @('verify')).healthy) {throw 'Repair failed'}
$null = Invoke-SetupCheck @('repair','--extensions','md,rs,json')
$selected = Invoke-SetupCheck @('status')
if (($selected.registered_extensions -join ',') -ne 'md,json,rs') {throw 'Wrong extension selection'}
if ((Invoke-SetupCheck @('install')).changed) {throw 'Repeat setup reset custom types'}
$null = Invoke-SetupCheck @('repair','--extensions','md,unknown') 1
if (!(Invoke-SetupCheck @('verify')).healthy) {throw 'Invalid input damaged registration'}
$null = Invoke-SetupCheck @('repair','--associations','false')
if ((Invoke-SetupCheck @('status')).registered_extensions.Count -ne 0) {throw 'Opt-out failed'}
$null = Invoke-SetupCheck @('repair','--associations','true')
if (((Invoke-SetupCheck @('status')).registered_extensions -join ',') -ne 'txt,md,nsx,nsxd') {throw 'Wrong primary types'}
$null = Invoke-SetupCheck @('uninstall') 0 (Join-Path $folder '.setup/maintenance.exe')
if ((Invoke-SetupCheck @('status')).installed) {throw 'Still installed'}
if ([IO.File]::ReadAllText($userFile) -cne 'preserve') {throw 'User file lost'}
if (@(Get-ChildItem -LiteralPath $folder -Force).Count -ne 1) {throw 'Unexpected leftovers in application directory'}
foreach ($link in 'Programs/NoteStackX.lnk','Desktop/NoteStackX.lnk') {
    if (Test-Path -LiteralPath (Join-Path $box $link)) {throw 'Shortcut left behind'}
}
$null = Invoke-SetupCheck @('uninstall')
Write-Output 'Isolated install, repeat install, verification, repair, uninstaller and data preservation passed.'
