# RWin Stage 0 baseline collector. Read-only; no installation or elevation.
# Emits one JSON document to stdout. Does not report usernames, command lines,
# raw registry values, individual process IDs, machine IDs, or paths.
# Run in the signed-in test user's 64-bit Windows PowerShell 5.1 or later.
[CmdletBinding()]
param()

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

if ($env:OS -ne 'Windows_NT') {
    throw 'This collector requires Windows.'
}

function Get-RegistryValueSummary {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Name,
        [switch]$ClassifyShell
    )

    $key = $null
    try {
        $key = Get-Item -LiteralPath $Path -ErrorAction Stop
        if ($key.GetValueNames() -notcontains $Name) {
            return [ordered]@{ status = 'missing-value' }
        }

        $kind = $key.GetValueKind($Name).ToString()
        $value = $key.GetValue($Name)
        if ($null -eq $value) {
            return [ordered]@{ status = 'present-empty'; kind = $kind }
        }
        if ($value -is [string] -and [string]::IsNullOrWhiteSpace($value)) {
            return [ordered]@{ status = 'present-empty'; kind = $kind }
        }

        $result = [ordered]@{ status = 'present'; kind = $kind }
        if ($ClassifyShell) {
            # Never include the raw command: it may contain a private path.
            if ($value -is [string]) {
                $candidate = $value.Trim().Trim('"')
                $windowsExplorer = Join-Path $env:windir 'explorer.exe'
                if ($candidate -ieq 'explorer.exe' -or
                    $candidate -ieq $windowsExplorer) {
                    $result['shell'] = 'explorer'
                } else {
                    $result['shell'] = 'custom-or-unrecognized'
                }
            } else {
                $result['shell'] = 'non-string'
            }
        }
        return $result
    } catch {
        if ($_.CategoryInfo.Category -eq 'ObjectNotFound') {
            return [ordered]@{ status = 'missing-key' }
        }
        return [ordered]@{
            status = 'unavailable'
            error_category = $_.CategoryInfo.Category.ToString()
        }
    } finally {
        if ($null -ne $key) {
            $key.Dispose()
        }
    }
}

function Get-SafeSystemValue {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    return $property.Value
}

$os = $null
try {
    $os = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
} catch {
    # The report can still show which other read-only checks were available.
}

$currentSession = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
$isElevated = $null
try {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    try {
        $principal = [Security.Principal.WindowsPrincipal]::new($identity)
        $isElevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    } finally {
        $identity.Dispose()
    }
} catch {}

$processNames = @(
    'explorer', 'StartMenuExperienceHost', 'ShellExperienceHost',
    'SearchHost', 'SearchApp', 'SearchUI', 'SearchIndexer', 'Taskmgr',
    'SystemSettings', 'ShellAppRuntime', 'dwm'
)
$observedProcesses = [ordered]@{}
$processScan = 'available'
try {
    $allProcesses = @(Get-Process -ErrorAction Stop)
    foreach ($name in $processNames) {
        $matches = @($allProcesses | Where-Object { $_.ProcessName -ieq $name })
        $sessionCount = 0
        $unknownSessionCount = 0
        foreach ($process in $matches) {
            try {
                if ($process.SessionId -eq $currentSession) { $sessionCount++ }
            } catch {
                $unknownSessionCount++
            }
        }
        $observedProcesses[$name] = [ordered]@{
            observed_total = $matches.Count
            observed_in_current_session = $sessionCount
            session_unknown = $unknownSessionCount
        }
    }
} catch {
    $processScan = 'unavailable'
}

$serviceStates = [ordered]@{}
foreach ($name in @('WSearch', 'Winmgmt', 'EventLog', 'wuauserv')) {
    try {
        $service = Get-Service -Name $name -ErrorAction Stop
        $serviceStates[$name] = [ordered]@{
            status = 'observed'
            state = $service.Status.ToString()
        }
        $startType = $service.PSObject.Properties['StartType']
        if ($null -ne $startType) {
            $serviceStates[$name]['start_type'] = $startType.Value.ToString()
        }
    } catch {
        $serviceStates[$name] = [ordered]@{ status = 'not-observed-or-unavailable' }
    }
}

$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
$userPolicy = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Policies\System'
$devicePolicy = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Policies\System'
$ifeo = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options'
$redirects = [ordered]@{}
foreach ($exe in @('taskmgr.exe', 'notepad.exe', 'calc.exe', 'regedit.exe', 'mmc.exe', 'wmplayer.exe')) {
    $path = Join-Path $ifeo $exe
    $redirects[$exe] = [ordered]@{
        debugger = (Get-RegistryValueSummary -Path $path -Name 'Debugger')
        use_filter = (Get-RegistryValueSummary -Path $path -Name 'UseFilter')
    }
}

$arch = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }

$report = [ordered]@{
    schema_version = 1
    purpose = 'rwin-stage-0-read-only-baseline'
    os = [ordered]@{
        registry_available = ($null -ne $os)
        edition_id = (Get-SafeSystemValue $os 'EditionID')
        display_version = (Get-SafeSystemValue $os 'DisplayVersion')
        build = (Get-SafeSystemValue $os 'CurrentBuildNumber')
        update_build_revision = (Get-SafeSystemValue $os 'UBR')
        os_architecture = $arch
    }
    environment = [ordered]@{
        powershell_version = $PSVersionTable.PSVersion.ToString()
        is_64_bit_process = [Environment]::Is64BitProcess
        elevated_admin = $isElevated
        logical_processors = [Environment]::ProcessorCount
    }
    shell_config = [ordered]@{
        machine_winlogon_shell = (Get-RegistryValueSummary -Path $winlogon -Name 'Shell' -ClassifyShell)
        user_custom_shell_policy = (Get-RegistryValueSummary -Path $userPolicy -Name 'Shell' -ClassifyShell)
        device_shell_policy = (Get-RegistryValueSummary -Path $devicePolicy -Name 'Shell' -ClassifyShell)
        machine_auto_restart_shell = (Get-RegistryValueSummary -Path $winlogon -Name 'AutoRestartShell')
    }
    process_scan = $processScan
    process_observations = $observedProcesses
    service_observations = $serviceStates
    potential_ifeo_conflicts = $redirects
    limitations = @(
        'Point-in-time observations only; no process launch trace.',
        'Registry checks only report presence/type, not raw values or applicability of policy.',
        'Use 64-bit PowerShell to avoid WOW64 registry-view ambiguity.',
        'Not-observed does not prove a component never starts or is absent.'
    )
}

$report | ConvertTo-Json -Depth 10
