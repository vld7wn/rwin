# SPDX-License-Identifier: GPL-3.0-or-later
# Run only in a disposable Windows CI environment; the caller provides runtime.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Preview,
    [Parameter(Mandatory=$true)][string]$Logs,
    [int]$TimeoutSeconds = 45,
    [string]$Runtime,
    [string]$Language,
    [switch]$IsolatedPath,
    [switch]$Trash,
    [string]$RecycleTestHelper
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
# Association fixture files are inert text; never invoke or open them.
if (-not $Trash) {
    [IO.File]::WriteAllText((Join-Path $fixture 'Type-icon-fixture.exe'), 'Not an executable; icon test only')
    [IO.File]::WriteAllText((Join-Path $fixture 'Type-icon-fixture.docx'), 'Not an Office document; icon test only')
    $env:G_MESSAGES_DEBUG = 'rustexplorer-type-icon'
}
$unicodeName = ([string][char]0x0424 + [char]0x0430 + [char]0x0439 + [char]0x043b) + '.txt'
[IO.File]::WriteAllText((Join-Path $fixture $unicodeName), 'Unicode filename fixture')
if ($Language) { $env:LANGUAGE = $Language }
$env:GDK_BACKEND = 'win32'
$env:GTK_A11Y = 'none'
$env:G_DEBUG = 'fatal-criticals'
$env:GSETTINGS_SCHEMA_DIR = Join-Path $root 'share\glib-2.0\schemas'
if ($Runtime) {
    $runtimeRoot = (Resolve-Path -LiteralPath $Runtime).Path
    $env:PATH = (Join-Path $root 'bin') + ';' + (Join-Path $runtimeRoot 'bin') + ';' + (Join-Path $env:SystemRoot 'System32') + ';' + $env:SystemRoot
    $env:XDG_DATA_DIRS = (Join-Path $root 'share') + ';' + (Join-Path $runtimeRoot 'share')
} elseif ($IsolatedPath) {
    $env:PATH = (Join-Path $root 'bin') + ';' + (Join-Path $env:SystemRoot 'System32') + ';' + $env:SystemRoot
}
$logPrefix = if ($Trash) { 'trash-window' } else { 'window' }
$expectedTitle = if ($Trash) {
    if ($Language -eq 'ru') {
        -join ([char[]]@(0x041A,0x043E,0x0440,0x0437,0x0438,0x043D,0x0430))
    } else { 'Trash' }
} else { $fixtureName }
$target = if ($Trash) { 'trash:///' } else { $fixture }
$stdout = Join-Path $logsDir ($logPrefix + '-stdout.txt')
$stderr = Join-Path $logsDir ($logPrefix + '-stderr.txt')
$process = $null
$stdoutTask = $null
$stderrTask = $null
$seeded = $false
$manifest = Join-Path $logsDir 'trash-gui-fixture.ini'
try {
    if ($RecycleTestHelper) {
        if (-not $Trash) { throw 'Recycle fixture helper requires -Trash.' }
        $env:RUSTEXPLORER_TEST_RECYCLE = '1'
        & $RecycleTestHelper '--seed-gui-fixture' $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Could not seed two native Recycle Bin fixtures.' }
        $seeded = $true
    }
    # Never open a user's real directory. No shell substitution or registry edits.
    # Own a real process handle and read redirected streams asynchronously.
    # Start-Process -PassThru can lose the exit-code handle after process exit.
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $exe
    $start.Arguments = '--new-window "' + $target + '"'
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    if (-not $process.Start()) { throw 'Unable to start RustExplorer process.' }
    $nativeHandle = $process.Handle
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $handle = [IntPtr]::Zero
    while ($watch.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if ($process.HasExited) { throw "RustExplorer exited before showing window (code $($process.ExitCode))." }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero -and
            $process.MainWindowTitle.Contains($expectedTitle) -and $process.Responding) {
            $handle = $process.MainWindowHandle
            break
        }
    }
    if ($handle -eq [IntPtr]::Zero) {
        throw "No responsive RustExplorer window for requested directory; last title: $($process.MainWindowTitle)"
    }
    $openMs = $watch.ElapsedMilliseconds
    Write-Host "Responsive native window: $($process.MainWindowTitle); handle $($handle.ToInt64()); ${openMs}ms"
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
        isolatedPath = [bool]($IsolatedPath -or $Runtime)
        screenshot = 'not-captured'
        scope = 'Disposable Windows CI; launch and responsive window only'
        location = if ($Trash) { 'trash:///' } else { 'disposable-fixture' }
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
                        $bmp.Save((Join-Path $logsDir ($logPrefix + '.png')),[Drawing.Imaging.ImageFormat]::Png)
                        $result.screenshot = 'captured'
                    }
                } finally { $bmp.Dispose() }
            }
        }
    } catch { Write-Host "Optional window capture unavailable: $($_.Exception.Message)" }
    if ($RecycleTestHelper -and $result.screenshot -ne 'captured') {
        throw 'A populated Recycle Bin GUI screenshot must be captured.'
    }
    # Close only this exact process, never other running programs.
    if (-not $process.CloseMainWindow()) { throw 'Closing native window failed.' }
    if (-not $process.WaitForExit(15000)) { throw 'RustExplorer did not exit after closing its window.' }
    $exitCode = $process.ExitCode
    if ($null -eq $exitCode -or $exitCode -ne 0) { throw "RustExplorer exit code $exitCode" }
    $result['exitCode'] = $exitCode
    if (-not (Test-Path -LiteralPath (Join-Path $fixture $unicodeName) -PathType Leaf)) { throw 'Fixture unexpectedly changed.' }
    if (-not $Trash) {
        $iconOutput = $stdoutTask.GetAwaiter().GetResult() + "`n" + $stderrTask.GetAwaiter().GetResult()
        foreach ($type in @('exe','docx')) {
            if ($iconOutput -notmatch ('Windows association icon ready: ' + $type + ' \(')) {
                throw "Native association icon not delivered to GTK cache: $type"
            }
        }
        foreach ($type in @('exe','docx')) {
            if (-not (Test-Path -LiteralPath (Join-Path $fixture ("Type-icon-fixture." + $type)) -PathType Leaf)) {
                throw "Native association icon fixture was changed: $type"
            }
        }
        $result['nativeTypeIcons'] = 'exe,docx'
    }
    $result | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $logsDir ($logPrefix + '-smoke.json')) -Encoding UTF8
    $result | ConvertTo-Json | Write-Host
    Write-Host ('GUI smoke: responsive ' + $target + ' window and normal shutdown.')
} finally {
    if ($null -ne $process) {
        try {
            if ($null -ne $stdoutTask -and -not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
            if ($null -ne $stdoutTask) { $stdoutTask.GetAwaiter().GetResult() | Set-Content -LiteralPath $stdout -Encoding UTF8 }
            if ($null -ne $stderrTask) { $stderrTask.GetAwaiter().GetResult() | Set-Content -LiteralPath $stderr -Encoding UTF8 }
        } finally { $process.Dispose() }
    }
    if (Test-Path -LiteralPath $stderr) { Get-Content -LiteralPath $stderr | Write-Host }
    Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue
    if ($seeded) {
        & $RecycleTestHelper '--restore-gui-fixture' $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Could not restore the exact disposable GUI fixtures.' }
        Remove-Item -LiteralPath $manifest -Force
    }
}
