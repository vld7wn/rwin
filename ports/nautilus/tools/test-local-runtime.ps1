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
# The default launch path must select the locally downloaded runtime, not the runner's installed one.
$version = & (Join-Path $root 'Start-RustExplorer.cmd') '--version' 2>&1
$code = $LASTEXITCODE
$version | Write-Host
if ($code -ne 0 -or ($version -join "`n") -notmatch '51\.2') { throw "Local launcher exited with $code" }
$env:RUSTEXPLORER_UCRT64 = $runtime
$version = & (Join-Path $root 'Start-RustExplorer.cmd') '--version' 2>&1
if ($LASTEXITCODE -ne 0 -or ($version -join "`n") -notmatch '51\.2') { throw 'Explicit local path did not launch' }
Write-Host 'Local runtime setup and default launcher verified from a directory containing spaces.'
