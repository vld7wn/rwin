# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Preview,
    [Parameter(Mandatory=$true)][string]$Runtime
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'CI only.' }
$launcher = Join-Path (Resolve-Path -LiteralPath $Preview).Path 'Start-RustExplorer.cmd'
$runtimeRoot = (Resolve-Path -LiteralPath $Runtime).Path
# Simulate a Windows command prompt without inherited MSYS2 environment.
$env:PATH = (Join-Path $env:SystemRoot 'System32') + ';' + $env:SystemRoot
$env:RUSTEXPLORER_UCRT64 = Join-Path ([IO.Path]::GetTempPath()) ('missing-ucrt64-' + [Guid]::NewGuid().ToString('N'))
$missing = & $launcher '--version' 2>&1
if ($LASTEXITCODE -ne 4 -or ($missing -join "`n") -notmatch 'runtime missing') {
    throw ('Missing runtime not detected: ' + ($missing -join "`n"))
}
$env:RUSTEXPLORER_UCRT64 = $runtimeRoot
$version = & $launcher '--version' 2>&1
$code = $LASTEXITCODE
$version | Write-Host
if ($code -ne 0 -or ($version -join "`n") -notmatch '51\.2') { throw "Launcher rejected valid runtime, exit $code" }
Write-Host 'Launcher smoke: missing runtime rejected, version 51.2 under clean caller PATH.'
