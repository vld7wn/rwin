# RWin performance benchmark. Read-only; does not launch or terminate anything.
[CmdletBinding()]
param(
    [ValidateRange(10,300)][int]$Seconds = 60,
    [ValidateRange(1,10)][int]$SampleSeconds = 5,
    [int]$ProcessId = 0,
    [ValidateSet('normal','fast','eco','minimized','unspecified')][string]$Mode = 'unspecified'
)
$ErrorActionPreference = 'Stop'
if ($ProcessId -eq 0) {
    $matches = @(Get-Process -Name 'rwin-taskmgr' -ErrorAction Stop)
    if ($matches.Count -ne 1) { throw 'Leave one RWin Task Manager instance open, or specify -ProcessId.' }
    $ProcessId = $matches[0].Id
}
$first = Get-Process -Id $ProcessId -ErrorAction Stop
if ($first.ProcessName -ne 'rwin-taskmgr') { throw 'Process is not rwin-taskmgr.' }
$started = $first.StartTime
$firstCpu = $first.TotalProcessorTime.TotalSeconds
$working = @([double]$first.WorkingSet64)
$private = @([double]$first.PrivateMemorySize64)
$watch = [Diagnostics.Stopwatch]::StartNew()
do {
    $remaining = $Seconds - $watch.Elapsed.TotalSeconds
    if ($remaining -gt 0) {
        Start-Sleep -Milliseconds ([int][Math]::Max(1, [Math]::Min($SampleSeconds*1000, $remaining*1000)))
    }
    $current = Get-Process -Id $ProcessId -ErrorAction Stop
    if ($current.StartTime -ne $started -or $current.ProcessName -ne 'rwin-taskmgr') {
        throw 'Process identity changed; measurement aborted.'
    }
    $working += [double]$current.WorkingSet64
    $private += [double]$current.PrivateMemorySize64
} while ($watch.Elapsed.TotalSeconds -lt $Seconds)
$watch.Stop()
$elapsed = $watch.Elapsed.TotalSeconds
$cpu = ($current.TotalProcessorTime.TotalSeconds - $firstCpu) / $elapsed / [Environment]::ProcessorCount * 100
$w = $working | Measure-Object -Average -Maximum
$p = $private | Measure-Object -Average -Maximum
[ordered]@{
    mode_user_reported = $Mode
    elapsed_seconds = [Math]::Round($elapsed,2)
    sample_count = $working.Count
    logical_processors = [Environment]::ProcessorCount
    average_cpu_percent_all_logical_processors = [Math]::Round($cpu,3)
    working_set_mean_mib = [Math]::Round($w.Average/1MB,2)
    working_set_sample_max_mib = [Math]::Round($w.Maximum/1MB,2)
    private_bytes_mean_mib = [Math]::Round($p.Average/1MB,2)
    private_bytes_sample_max_mib = [Math]::Round($p.Maximum/1MB,2)
    limits = 'Sampled working set includes shared pages; private bytes are committed private memory. Sampled max is not the lifetime peak.'
} | ConvertTo-Json
