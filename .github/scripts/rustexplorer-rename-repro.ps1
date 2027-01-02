# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Preview,
      [Parameter(Mandatory=$true)][string]$Runtime,
      [Parameter(Mandatory=$true)][string]$Logs)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Disposable CI only.' }
$root = (Resolve-Path -LiteralPath $Preview).Path
$runtimeRoot = (Resolve-Path -LiteralPath $Runtime).Path
$logs = [IO.Path]::GetFullPath($Logs)
[IO.Directory]::CreateDirectory($logs) | Out-Null
$env:PATH = (Join-Path $root 'bin') + ';' + (Join-Path $runtimeRoot 'bin') + ';' + (Join-Path $env:SystemRoot 'System32') + ';' + $env:SystemRoot
$env:XDG_DATA_DIRS = (Join-Path $root 'share') + ';' + (Join-Path $runtimeRoot 'share')
$env:GSETTINGS_SCHEMA_DIR = Join-Path $root 'share\glib-2.0\schemas'
$env:GDK_BACKEND = 'win32'
$env:LANGUAGE = 'ru'
Remove-Item Env:G_DEBUG -ErrorAction SilentlyContinue
$env:G_MESSAGES_DEBUG = 'all'
# Unlike the basic smoke, do not disable accessibility to match manual use.
Remove-Item Env:GTK_A11Y -ErrorAction SilentlyContinue
$loaderCache = Join-Path $runtimeRoot 'lib\gdk-pixbuf-2.0\2.10.0\loaders.cache'
if (Test-Path -LiteralPath $loaderCache) { $env:GDK_PIXBUF_MODULE_FILE = $loaderCache }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class RustExplorerRenameUI {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
function Save-Window([IntPtr]$Handle,[string]$Name) {
    try {
        $rect = New-Object RustExplorerRenameUI+RECT
        if (-not [RustExplorerRenameUI]::GetWindowRect($Handle,[ref]$rect)) { return }
        $w=$rect.Right-$rect.Left; $h=$rect.Bottom-$rect.Top
        if ($w -lt 100 -or $h -lt 100 -or $w -gt 4096 -or $h -gt 4096) { return }
        $bmp=[Drawing.Bitmap]::new($w,$h)
        try {
            $gfx=[Drawing.Graphics]::FromImage($bmp)
            try {
                $dc=$gfx.GetHdc()
                try { $ok=[RustExplorerRenameUI]::PrintWindow($Handle,$dc,2) }
                finally { $gfx.ReleaseHdc($dc) }
            } finally { $gfx.Dispose() }
            if ($ok) { $bmp.Save((Join-Path $logs ($Name+'.png')),[Drawing.Imaging.ImageFormat]::Png) }
        } finally { $bmp.Dispose() }
    } catch { Write-Host ('Optional targeted window capture failed: '+$_.Exception.Message) }
}
function Assert-Alive($Process,[string]$Step) {
    $Process.Refresh()
    if ($Process.HasExited) { throw "RustExplorer exited during $Step with code $($Process.ExitCode)" }
    if (-not $Process.Responding) { throw "RustExplorer stopped responding during $Step" }
}
function Assert-Foreground($Process) {
    $fg=[RustExplorerRenameUI]::GetForegroundWindow()
    [uint32]$owner=0
    [void][RustExplorerRenameUI]::GetWindowThreadProcessId($fg,[ref]$owner)
    if ($owner -ne $Process.Id) { throw "Inconclusive: RustExplorer does not own the foreground window ($owner). No keys sent." }
}
function Send-Checked($Process,[string]$Keys,[string]$Stage) {
    Assert-Alive $Process $Stage
    Assert-Foreground $Process
    Write-Host "Sending $Stage"
    [Windows.Forms.SendKeys]::SendWait($Keys)
    Start-Sleep -Milliseconds 750
    Assert-Alive $Process $Stage
}
function Test-Rename([string]$kind) {
    $Folder=$kind -eq 'folder'
    $created=$kind -eq 'created-document'
    $fixtureName='RustExplorer-rename-'+$kind+'-'+[Guid]::NewGuid().ToString('N').Substring(0,10)
    $fixture=Join-Path ([IO.Path]::GetTempPath()) $fixtureName
    [IO.Directory]::CreateDirectory($fixture) | Out-Null
    $oldName=if($Folder){'original-folder'}else{'original.txt'}
    $newName=if($Folder){'renamed-folder'}else{'renamed.txt'}
    $old=Join-Path $fixture $oldName; $new=Join-Path $fixture $newName
    $payload='RustExplorer controlled rename fixture: '+$fixtureName
    if($Folder){ [IO.Directory]::CreateDirectory($old) | Out-Null; [IO.File]::WriteAllText((Join-Path $old 'child.txt'),$payload) }
    elseif (-not $created) { [IO.File]::WriteAllBytes($old,[byte[]]@()); $payload='' }
    else { $payload='' }
    $process=$null; $stdout=$null; $stderr=$null; $handle=[IntPtr]::Zero
    $from=Get-Date
    try {
        $start=[Diagnostics.ProcessStartInfo]::new()
        $start.FileName=Join-Path $root 'bin\RustExplorer.exe'
        $start.Arguments='--new-window "'+$fixture+'"'
        $start.WorkingDirectory=$root
        $start.UseShellExecute=$false; $start.CreateNoWindow=$true
        $start.RedirectStandardOutput=$true; $start.RedirectStandardError=$true
        $process=[Diagnostics.Process]::Start($start)
        $null=$process.Handle
        $stdout=$process.StandardOutput.ReadToEndAsync(); $stderr=$process.StandardError.ReadToEndAsync()
        $timer=[Diagnostics.Stopwatch]::StartNew()
        while($timer.Elapsed.TotalSeconds -lt 45) {
            Start-Sleep -Milliseconds 250
            Assert-Alive $process 'opening fixture'
            if($process.MainWindowHandle -ne [IntPtr]::Zero -and $process.MainWindowTitle.Contains($fixtureName)) {
                $handle=$process.MainWindowHandle; break
            }
        }
        if($handle -eq [IntPtr]::Zero){throw 'No native fixture window.'}
        Start-Sleep -Seconds 2
        $shell=New-Object -ComObject WScript.Shell
        [void]$shell.AppActivate($process.Id)
        [void][RustExplorerRenameUI]::SetForegroundWindow($handle)
        Start-Sleep -Milliseconds 500
        Assert-Foreground $process
        Save-Window $handle ($kind+'-before')
        if ($created) {
            # Open the actual view background menu, rather than creating a
            # document through PowerShell. Its first two items are New Folder
            # and New Document; the default submenu has Empty Text File.
            $rect=New-Object RustExplorerRenameUI+RECT
            if (-not [RustExplorerRenameUI]::GetWindowRect($handle,[ref]$rect)) {throw 'Cannot determine fixture window bounds.'}
            Assert-Foreground $process
            if (-not [RustExplorerRenameUI]::SetCursorPos([int]($rect.Left+($rect.Right-$rect.Left)*0.72),[int]($rect.Top+($rect.Bottom-$rect.Top)*0.65))) {throw 'Cannot place pointer in empty file view.'}
            [RustExplorerRenameUI]::mouse_event(0x0008,0,0,0,[UIntPtr]::Zero)
            [RustExplorerRenameUI]::mouse_event(0x0010,0,0,0,[UIntPtr]::Zero)
            Start-Sleep -Milliseconds 750
            Assert-Alive $process 'opening background menu'
            Save-Window $handle ($kind+'-background-menu')
            Send-Checked $process '{HOME}' 'focus first menu item'
            Send-Checked $process '{DOWN}' 'focus New Document'
            Send-Checked $process '{RIGHT}' 'open New Document submenu'
            Save-Window $handle ($kind+'-document-submenu')
            Send-Checked $process '{END}' 'focus Empty Text File'
            Send-Checked $process '{ENTER}' 'create empty text document'
            $watch=[Diagnostics.Stopwatch]::StartNew()
            do {
                Start-Sleep -Milliseconds 250
                Assert-Alive $process 'waiting for created document'
                $entries=@(Get-ChildItem -LiteralPath $fixture -Force)
            } while ($entries.Count -eq 0 -and $watch.Elapsed.TotalSeconds -lt 15)
            if ($entries.Count -ne 1 -or $entries[0].PSIsContainer -or $entries[0].Length -ne 0) {throw 'Inconclusive: the New Document menu did not create exactly one empty file.'}
            $old=$entries[0].FullName
            if ($old -eq $new) {throw 'Unexpected original document name.'}
            Write-Host ('Created empty document through actual GUI: '+$entries[0].Name)
            Save-Window $handle ($kind+'-created')
        }
        Send-Checked $process '^a' 'select the single fixture'
        Send-Checked $process '{F2}' 'open rename popover with F2'
        Save-Window $handle ($kind+'-rename-popover')
        Send-Checked $process '^a' 'select the name text'
        Send-Checked $process $newName 'type replacement name'
        Send-Checked $process '{ENTER}' 'accept rename'
        $watch=[Diagnostics.Stopwatch]::StartNew()
        while($watch.Elapsed.TotalSeconds -lt 15) {
            Assert-Alive $process 'waiting for physical rename'
            if((Test-Path -LiteralPath $new) -and -not (Test-Path -LiteralPath $old)){break}
            Start-Sleep -Milliseconds 250
        }
        if(-not (Test-Path -LiteralPath $new) -or (Test-Path -LiteralPath $old)){throw 'Inconclusive/failed: target name was not changed by the GUI.'}
        $contentPath=if($Folder){Join-Path $new 'child.txt'}else{$new}
        if([IO.File]::ReadAllText($contentPath) -cne $payload){throw 'Rename changed fixture bytes.'}
        Start-Sleep -Seconds 2
        Assert-Alive $process 'after GUI rename'
        Save-Window $handle ($kind+'-after')
        if(-not $process.CloseMainWindow() -or -not $process.WaitForExit(15000) -or $process.ExitCode -ne 0){throw 'Normal exit after rename failed.'}
        Write-Host "PASS: actual $kind renamed through F2, exact bytes preserved, exit 0."
    } finally {
        if($null -ne $process){
            if(-not $process.HasExited){ Save-Window $handle ($kind+'-last'); $process.Kill(); $process.WaitForExit() }
            Write-Host ("$kind final exit code: "+$process.ExitCode+"; old="+(Test-Path -LiteralPath $old)+"; new="+(Test-Path -LiteralPath $new))
            if($null -ne $stdout){$stdout.GetAwaiter().GetResult() | Set-Content -LiteralPath (Join-Path $logs ($kind+'-stdout.txt')) -Encoding UTF8}
            if($null -ne $stderr){$stderr.GetAwaiter().GetResult() | Set-Content -LiteralPath (Join-Path $logs ($kind+'-stderr.txt')) -Encoding UTF8}
            $process.Dispose()
        }
        try { Get-WinEvent -FilterHashtable @{LogName='Application';StartTime=$from;Id=1000,1001} -ErrorAction SilentlyContinue | Where-Object {$_.Message -match 'RustExplorer\.exe'} | Format-List TimeCreated,Id,Message | Out-File (Join-Path $logs ($kind+'-wer.txt')) -Encoding UTF8 } catch {}
        Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue
    }
}
$failure=$false
foreach($kind in @('created-document','file','folder')){
    try { Test-Rename $kind }
    catch { $failure=$true; Write-Host ('Rename test result: '+$_.Exception.Message) }
}
if($failure){throw 'At least one actual GUI rename test failed or was inconclusive; inspect retained logs.'}
