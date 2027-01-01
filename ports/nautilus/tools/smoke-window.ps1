# SPDX-License-Identifier: GPL-3.0-or-later
# Run only in a disposable Windows CI environment; the caller provides runtime.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Preview,
    [Parameter(Mandatory=$true)][string]$Logs,
    [int]$TimeoutSeconds = 45,
    [switch]$IsolatedPath
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') {
    throw 'This smoke test is restricted to the disposable GitHub Actions runner.'
}
$root = (Resolve-Path -LiteralPath $Preview).Path
$exe = Join-Path $root 'bin\RustExplorer.exe'
$logsDir = [IO.Path]::GetFullPath($Logs)
[IO.Directory]::CreateDirectory($logsDir) | Out-Null
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing $exe" }
$fixtureName = 'RustExplorer-smoke-' + [Guid]::NewGuid().ToString('N').Substring(0,12)
$fixture = Join-Path ([IO.Path]::GetTempPath()) $fixtureName
[IO.Directory]::CreateDirectory($fixture) | Out-Null
[IO.Directory]::CreateDirectory((Join-Path $fixture 'Subfolder')) | Out-Null
[IO.File]::WriteAllText((Join-Path $fixture 'example.txt'), 'RustExplorer GUI fixture')
$unicodeName = ([string][char]0x0424 + [char]0x0430 + [char]0x0439 + [char]0x043b) + '.txt'
[IO.File]::WriteAllText((Join-Path $fixture $unicodeName), 'Unicode filename fixture')
$env:GDK_BACKEND = 'win32'
$env:GTK_A11Y = 'none'
$env:G_DEBUG = 'fatal-criticals'
$env:GSETTINGS_SCHEMA_DIR = Join-Path $root 'share\glib-2.0\schemas'
if ($IsolatedPath) {
    $env:PATH = (Join-Path $root 'bin') + ';' + (Join-Path $env:SystemRoot 'System32') + ';' + $env:SystemRoot
}
$stdout = Join-Path $logsDir 'window-stdout.txt'
$stderr = Join-Path $logsDir 'window-stderr.txt'
$process = $null
try {
    # Never open a user's real directory. No shell substitution or registry edits.
    $process = Start-Process -FilePath $exe -ArgumentList @('--new-window', ('"' + $fixture + '"')) `
        -WorkingDirectory $root -NoNewWindow -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $handle = [IntPtr]::Zero
    while ($watch.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if ($process.HasExited) { throw "RustExplorer exited before showing window (code $($process.ExitCode))." }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero -and
            $process.MainWindowTitle.Contains($fixtureName) -and $process.Responding) {
            $handle = $process.MainWindowHandle
            break
        }
    }
    if ($handle -eq [IntPtr]::Zero) {
        throw "No responsive RustExplorer window for requested directory; last title: $($process.MainWindowTitle)"
    }
    $openMs = $watch.ElapsedMilliseconds
    Start-Sleep -Seconds 3
    $process.Refresh()
    if ($process.HasExited -or -not $process.Responding -or $process.MainWindowHandle -ne $handle) {
        throw 'RustExplorer window did not remain responsive.'
    }
    $result = [ordered]@{
        result = 'PASS'
        processId = $process.Id
        title = $process.MainWindowTitle
        windowHandle = $handle.ToInt64()
        timeToWindowMs = $openMs
        workingSetBytes = $process.WorkingSet64
        privateBytes = $process.PrivateMemorySize64
        isolatedPath = [bool]$IsolatedPath
        screenshot = 'not-captured'
        scope = 'Disposable Windows CI; launch and responsive window only'
    }
    # PrintWindow captures this specific window, not the runner's desktop.
    # An unavailable/black capture is not substituted or treated as GUI evidence.
    try {
        Add-Type -AssemblyName System.Drawing
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class RustExplorerWindowCapture {
    [StructLayout(LayoutKind.Sequential)] public struct RECT {
        public int Left, Top, Right, Bottom;
    }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
        $rect = New-Object RustExplorerWindowCapture+RECT
        if ([RustExplorerWindowCapture]::GetWindowRect($handle, [ref]$rect)) {
            $w = $rect.Right - $rect.Left; $h = $rect.Bottom - $rect.Top
            if ($w -ge 200 -and $h -ge 150 -and $w -le 4096 -and $h -le 4096) {
                $bmp = [Drawing.Bitmap]::new($w,$h)
                try {
                    $gfx = [Drawing.Graphics]::FromImage($bmp)
                    try {
                        $dc = $gfx.GetHdc()
                        try { $captured = [RustExplorerWindowCapture]::PrintWindow($handle,$dc,2) }
                        finally { $gfx.ReleaseHdc($dc) }
                    } finally { $gfx.Dispose() }
                    $colors = [Collections.Generic.HashSet[int]]::new()
                    for ($y=0; $y -lt $h; $y += [Math]::Max(1,[int]($h/32))) {
                        for ($x=0; $x -lt $w; $x += [Math]::Max(1,[int]($w/32))) {
                            [void]$colors.Add($bmp.GetPixel($x,$y).ToArgb())
                        }
                    }
                    if ($captured -and $colors.Count -ge 8) {
                        $bmp.Save((Join-Path $logsDir 'window.png'),[Drawing.Imaging.ImageFormat]::Png)
                        $result.screenshot = 'captured'
                    }
                } finally { $bmp.Dispose() }
            }
        }
    } catch { Write-Host "Optional window capture unavailable: $($_.Exception.Message)" }
    # Close only this exact process, never other running programs.
    [void]$process.CloseMainWindow()
    if (-not $process.WaitForExit(15000)) { throw 'RustExplorer did not exit after closing its window.' }
    if ($process.ExitCode -ne 0) { throw "RustExplorer exit code $($process.ExitCode)" }
    if (-not (Test-Path -LiteralPath (Join-Path $fixture $unicodeName) -PathType Leaf)) { throw 'Fixture unexpectedly changed.' }
    $result | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $logsDir 'window-smoke.json') -Encoding UTF8
    $result | ConvertTo-Json | Write-Host
    Write-Host 'GUI smoke: responsive directory window and normal shutdown.'
} finally {
    if ($null -ne $process) {
        $process.Refresh()
        if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
        $process.Dispose()
    }
    if (Test-Path -LiteralPath $stderr) { Get-Content -LiteralPath $stderr | Write-Host }
    Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue
}
