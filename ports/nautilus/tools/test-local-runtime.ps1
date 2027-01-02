# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Preview)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'CI only.' }
$root = (Resolve-Path -LiteralPath $Preview).Path
$env:PATH = (Join-Path $env:SystemRoot 'System32') + ';' + $env:SystemRoot
$env:RUSTEXPLORER_UCRT64 = $null
if (Test-Path -LiteralPath (Join-Path $root 'runtime')) { throw 'The preview must not contain a runtime before setup.' }
& (Join-Path $root 'Prepare-RustExplorerRuntime.cmd') '--yes'
if ($LASTEXITCODE -ne 0) { throw "Local setup exited with $LASTEXITCODE" }
$runtime = Join-Path $root 'runtime\ucrt64'
if (-not (Test-Path -LiteralPath (Join-Path $runtime '.rustexplorer-runtime-ready'))) { throw 'Local runtime completion marker absent.' }
# On a normal Windows account, tar cannot always create archive links.
# Require the compatibility translations to be ordinary files with the same bytes.
$aliases = Get-Content -LiteralPath (Join-Path $root 'runtime-copy-aliases.txt')
if (@($aliases).Count -lt 1) { throw 'Expected an iso-codes alias regression fixture.' }
foreach ($line in $aliases) {
    $pair = $line.Split('|')
    $source = Join-Path (Join-Path $root 'runtime') $pair[0]
    $alias = Join-Path (Join-Path $root 'runtime') $pair[1]
    $file = Get-Item -LiteralPath $alias
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $alias).Hash) {
        throw "Locale alias was not materialized correctly: $alias"
    }
}
Write-Host "Verified $(@($aliases).Count) ordinary translation alias files."
# Capture both streams as text instead of treating harmless native stderr as
# a terminating Windows PowerShell error record. Preserve the actual exit code.
function Test-LauncherVersion([string]$Label) {
    $launcher = Join-Path $root 'Start-RustExplorer.cmd'
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $env:ComSpec
    $start.Arguments = '/d /s /c ""' + $launcher + '" --version"'
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit(30000)) { $process.Kill(); throw "$Label launcher timed out" }
        $out = $stdout.GetAwaiter().GetResult()
        $err = $stderr.GetAwaiter().GetResult()
        Write-Host "$Label exit code: $($process.ExitCode)"
        Write-Host "stdout: $out"
        Write-Host "stderr: $err"
        if ($process.ExitCode -ne 0 -or ($out + $err) -notmatch '51\.2') { throw "$Label launcher version verification failed" }
    } finally { $process.Dispose() }
}
Test-LauncherVersion 'Default local runtime'
$env:RUSTEXPLORER_UCRT64 = $runtime
Test-LauncherVersion 'Explicit local runtime'
Write-Host 'Local runtime setup and default launcher verified from a directory containing spaces and non-ASCII characters.'
