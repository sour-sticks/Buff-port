param(
    [Parameter(Mandatory=$true)][ValidateRange(1,2147483647)][int]$TargetProcessId,
    [Parameter(Mandatory=$true)][string]$OutputDirectory,
    [ValidateRange(1,86400)][int]$DurationSeconds = 60,
    [ValidateRange(100,60000)][int]$IntervalMilliseconds = 1000
)
$ErrorActionPreference = 'Stop'
$process = Get-Process -Id $TargetProcessId -ErrorAction Stop
$identity = $process.StartTime.ToUniversalTime()
New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
$stamp = [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss-fff')
$ramFile = Join-Path $OutputDirectory "$stamp-process-$TargetProcessId.csv"
$gpuFile = Join-Path $OutputDirectory "$stamp-adapter.csv"
$metadataFile = Join-Path $OutputDirectory "$stamp-session.json"
$gpuCommand = Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue
$timer = [Diagnostics.Stopwatch]::StartNew()
$culture = [Globalization.CultureInfo]::InvariantCulture
$samples = 0
$reason = 'duration reached'
$previousCpu = $process.TotalProcessorTime.TotalSeconds
$previousTime = 0.0
while ($timer.Elapsed.TotalSeconds -lt $DurationSeconds) {
    try {
        $process.Refresh()
        if ($process.HasExited -or $process.StartTime.ToUniversalTime() -ne $identity) { $reason = 'process exited'; break }
        $seconds = $timer.Elapsed.TotalSeconds
        $cpu = $process.TotalProcessorTime.TotalSeconds
        $cpuPercent = $null
        if ($samples -gt 0 -and $seconds -gt $previousTime) {
            $cpuPercent = ([Math]::Round(100 * ($cpu - $previousCpu) / ($seconds - $previousTime) / [Environment]::ProcessorCount, 2)).ToString($culture)
        }
        if ($process.WorkingSet64 -le 0) { throw 'Invalid zero working set; refusing to log it as process memory.' }
        [pscustomobject]@{
            TimeUtc = [DateTime]::UtcNow.ToString('o')
            ProcessId = $TargetProcessId
            ProcessStartUtc = $identity.ToString('o')
            ProcessName = $process.ProcessName
            WorkingSetMB = ([Math]::Round($process.WorkingSet64 / 1MB, 2)).ToString($culture)
            PrivateMB = ([Math]::Round($process.PrivateMemorySize64 / 1MB, 2)).ToString($culture)
            CpuPercentOfMachine = $cpuPercent
        } | Export-Csv -LiteralPath $ramFile -NoTypeInformation -Append
        $samples++
        $previousCpu = $cpu
        $previousTime = $seconds
    } catch {
        $reason = 'sampling stopped: ' + $_.Exception.Message
        break
    }
    if ($gpuCommand) {
        $rows = & $gpuCommand.Source '--query-gpu=index,name,memory.used,memory.total,utilization.gpu,power.draw' '--format=csv,noheader,nounits' 2>$null
        if ($LASTEXITCODE -eq 0) {
            foreach ($row in $rows) {
                $fields = @($row -split ',\s*')
                if ($fields.Count -eq 6) {
                    [pscustomobject]@{
                        TimeUtc = [DateTime]::UtcNow.ToString('o')
                        Scope = 'whole adapter, all processes; not process VRAM or DXGI budget'
                        AdapterIndex = $fields[0]; AdapterName = $fields[1]
                        AdapterUsedMB = $fields[2]; AdapterTotalMB = $fields[3]
                        AdapterGpuPercent = $fields[4]; AdapterPowerW = $fields[5]
                    } | Export-Csv -LiteralPath $gpuFile -NoTypeInformation -Append
                }
            }
        }
    }
    Start-Sleep -Milliseconds $IntervalMilliseconds
}
[pscustomobject]@{
    TargetProcessId = $TargetProcessId; ProcessStartUtc = $identity.ToString('o')
    Samples = $samples; ElapsedSeconds = $timer.Elapsed.TotalSeconds; StopReason = $reason
    ProcessCsv = $ramFile; AdapterCsv = $(if(Test-Path -LiteralPath $gpuFile){$gpuFile}else{$null})
    Limitation = 'Adapter VRAM is not per-process usage. No DXGI budget, frame times, or system commit sampling.'
} | ConvertTo-Json | Set-Content -LiteralPath $metadataFile -Encoding UTF8
if ($samples -eq 0) { throw "No valid process samples: $reason" }
Write-Output "Saved $samples process samples to $ramFile; $reason"
