# Starts a built muelle.exe, lets it settle, then measures it at rest: the
# memory Task Manager shows (private working set), private bytes, the CPU
# it used over a quiet minute, and whether handles or threads grew. Writes a
# Markdown row to the job summary and the numbers to a JSON file.
#
# A GitHub runner has no GPU (Direct2D draws with WARP there) and no user at
# the keyboard, so the numbers are a check against regressions, not the
# figures of a real laptop. Fails only if the dock exits on its own.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Label,
    [string] $Json = "idle-$Label.json",
    [int] $SettleSeconds = 45,
    [int] $IdleSeconds = 60,
    # A config.json to start from (JSON text); none starts from the defaults.
    [string] $Config = ''
)

$ErrorActionPreference = 'Stop'
$configDir = Join-Path $env:APPDATA 'Muelle'
$configFile = Join-Path $configDir 'config.json'
# Run on a real computer, the measurement must not cost the user their settings.
$backup = "$configFile.before-test"
if (Test-Path $configFile) { Move-Item -Force $configFile $backup }
if ($Config) {
    New-Item -ItemType Directory -Force $configDir | Out-Null
    Set-Content -Encoding utf8NoBOM $configFile $Config
}
$process = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds $SettleSeconds
$process.Refresh()
if ($process.HasExited) { throw "$Label exited while starting (code $($process.ExitCode))" }

$cpuStart = $process.TotalProcessorTime
$handlesStart = $process.HandleCount
$threadsStart = $process.Threads.Count
$clock = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds $IdleSeconds
$process.Refresh()
if ($process.HasExited) { throw "$Label exited while idle (code $($process.ExitCode))" }
$elapsed = $clock.Elapsed.TotalSeconds
$cpu = ($process.TotalProcessorTime - $cpuStart).TotalSeconds
$cores = [Environment]::ProcessorCount

$privateWs = $null
try {
    $instance = (Get-Counter '\Process(*)\ID Process').CounterSamples |
        Where-Object CookedValue -eq $process.Id | Select-Object -First 1
    if ($instance) {
        $name = $instance.InstanceName
        $privateWs = (Get-Counter "\Process($name)\Working Set - Private").CounterSamples[0].CookedValue
    }
} catch {
    Write-Host "No private working set counter: $_"
}

$result = [ordered]@{
    label             = $Label
    privateWorkingMB  = if ($null -ne $privateWs) { [math]::Round($privateWs / 1MB, 1) } else { $null }
    privateBytesMB    = [math]::Round($process.PrivateMemorySize64 / 1MB, 1)
    workingSetMB      = [math]::Round($process.WorkingSet64 / 1MB, 1)
    idleCpuPercent    = [math]::Round(100 * $cpu / $elapsed / $cores, 3)
    idleCpuOneCore    = [math]::Round(100 * $cpu / $elapsed, 3)
    idleCpuSeconds    = [math]::Round($cpu, 3)
    handles           = "$handlesStart -> $($process.HandleCount)"
    threads           = "$threadsStart -> $($process.Threads.Count)"
}
Stop-Process -Id $process.Id -Force
Start-Sleep -Seconds 2
Remove-Item -Force -ErrorAction SilentlyContinue $configFile
if (Test-Path $backup) { Move-Item -Force $backup $configFile }
$result | ConvertTo-Json | Set-Content -Encoding utf8NoBOM $Json
$result | Format-List | Out-String | Write-Host

if ($env:GITHUB_STEP_SUMMARY) {
    @(
        "### Idle: $Label",
        '',
        '| Private working set | Private bytes | Working set | CPU (all cores) | CPU (one core) | Handles | Threads |',
        '| --- | --- | --- | --- | --- | --- | --- |',
        "| $($result.privateWorkingMB) MB | $($result.privateBytesMB) MB | $($result.workingSetMB) MB | $($result.idleCpuPercent)% | $($result.idleCpuOneCore)% | $($result.handles) | $($result.threads) |",
        ''
    ) | Out-File -Append -Encoding utf8 $env:GITHUB_STEP_SUMMARY
}
if ($result.privateBytesMB -gt 40) { Write-Host "::warning::$Label private bytes $($result.privateBytesMB) MB, over 40 MB" }
if ($result.idleCpuPercent -gt 1) { Write-Host "::warning::$Label idle CPU $($result.idleCpuPercent)%, over 1%" }
