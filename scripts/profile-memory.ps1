# Run from the repository root on Windows. Only generated notes in the test process.
param([ValidateRange(1, 10)][int]$Runs = 3, [switch]$Soak, [switch]$Operations)
$ErrorActionPreference = 'Stop'
$messages = cargo test --release --locked -p nsx-ui --lib --no-run --message-format=json
if ($LASTEXITCODE) { throw 'Failed to build widget tests' }
$bin = ($messages | ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.executable -and $_.target.name -eq 'nsx_ui' }).executable
if (!$bin) { throw 'Missing widget test executable' }

function Measure-EditorMemory([string]$Phase, [int]$Iteration) {
    $start = [System.Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $bin
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $test = if ($Phase -eq 'Operations') { 'routine::operation_memory' } elseif ($Phase -eq 'Soak') { 'workloads::editor_soak' } else { 'memory::audit_memory' }
    $start.Arguments = "$test --ignored --nocapture --test-threads=1"
    $start.EnvironmentVariables['NSX_PROBE'] = '1'
    $start.EnvironmentVariables.Remove('NSX_SCROLL')
    if ($Phase -eq 'Scroll') { $start.EnvironmentVariables['NSX_SCROLL'] = '1' }
    $process = [System.Diagnostics.Process]::Start($start)
    $samples = 0
    try {
        while ($null -ne ($line = $process.StandardOutput.ReadLine())) {
            if ($line -notmatch 'MEASURE (.+)$') { continue }
            $point = $Matches[1]
            # Let Windows refresh its formatted process counters while the fixture waits.
            Start-Sleep -Milliseconds 1120
            $counter = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($process.Id)"
            if (!$counter) { throw 'Windows private working set counters unavailable' }
            $process.Refresh()
            '{0} {1} committed={2:N2} privateWS={3:N2} totalWS={4:N2} handles={5} peakTotalWS={6:N2} peakPaged={7:N2}' -f $Iteration, $point,
                ($process.PrivateMemorySize64 / 1MB), ($counter.WorkingSetPrivate / 1MB), ($process.WorkingSet64 / 1MB), $process.HandleCount,
                ($process.PeakWorkingSet64 / 1MB), ($process.PeakPagedMemorySize64 / 1MB)
            $samples++
            $process.StandardInput.WriteLine('next')
        }
        $process.WaitForExit()
        if ($process.ExitCode -ne 0 -or !$samples) { throw "Failed to measure $Phase" }
    } finally {
        $process.StandardInput.Close()
        $process.Dispose()
    }
}

if ($Operations) {
    foreach ($iteration in 1..$Runs) { Measure-EditorMemory 'Operations' $iteration }
    return
}
if ($Soak) {
    Measure-EditorMemory 'Soak' 1
    return
}
foreach ($phase in 'Scroll', 'Undo') {
    foreach ($iteration in 1..$Runs) {
        Measure-EditorMemory $phase $iteration
    }
}
