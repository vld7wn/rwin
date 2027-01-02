@echo off
rem SPDX-License-Identifier: GPL-3.0-or-later
rem First-run download only: official packages, pinned SHA-256, local folder.
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0"
set "DEST=%ROOT%runtime"
set "UCRT=%DEST%\ucrt64"
set "SYSTEMBIN=%SystemRoot%\System32"
set "PATH=%SYSTEMBIN%;%SystemRoot%"
set "PS=%SYSTEMBIN%\WindowsPowerShell\v1.0\powershell.exe"
if exist "%UCRT%\.rustexplorer-runtime-ready" exit /b 0
if exist "%DEST%" goto occupied
if not exist "%ROOT%runtime-downloads.txt" goto invalid
if not exist "%ROOT%runtime-dll-sha256.txt" goto invalid
if not exist "%ROOT%runtime-copy-aliases.txt" goto invalid
if not exist "%ROOT%runtime-download-size.txt" goto invalid
if not exist "%SYSTEMBIN%\curl.exe" goto missing_tools
if not exist "%SYSTEMBIN%\tar.exe" goto missing_tools
if not exist "%PS%" goto missing_tools
set /p "SIZE_MB=" < "%ROOT%runtime-download-size.txt"
echo RustExplorer needs its local GTK/UCRT64 runtime.
echo Official MSYS2 packages: approximately %SIZE_MB% MiB via HTTPS.
echo Files are verified by SHA-256. No administrator or system installation.
echo Destination: "%DEST%"
if /i "%~1"=="--yes" goto begin
"%SYSTEMBIN%\choice.exe" /c YN /n /m "Download and prepare now? [Y/N] "
if errorlevel 2 exit /b 10
if not errorlevel 1 exit /b 10
:begin
mkdir "%DEST%" 2>nul || goto occupied
mkdir "%DEST%\downloads" || goto fail
for /f "usebackq tokens=1-4 delims=|" %%A in ("%ROOT%runtime-downloads.txt") do (
    call :fetch "%%A" "%%B" "%%C" "%%D"
    if errorlevel 1 goto fail
)
rem Copy legacy translation aliases as ordinary files (no symlink capability).
set "RE_ALIAS_MANIFEST=%ROOT%runtime-copy-aliases.txt"
set "RE_ALIAS_ROOT=%DEST%"
"%PS%" -NoLogo -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $map=@{'iso_3166.mo'='iso_3166-1.mo';'iso_3166_2.mo'='iso_3166-2.mo';'iso_639.mo'='iso_639-2.mo';'iso_639_3.mo'='iso_639-3.mo';'iso_639_5.mo'='iso_639-5.mo'}; $seen=@{}; $n=0; foreach($line in [IO.File]::ReadAllLines($env:RE_ALIAS_MANIFEST)) { $p=$line.Split('|'); if($p.Length -ne 2 -or $p[1] -cnotmatch '^(ucrt64/share/locale/([A-Za-z0-9_@.-]+)/LC_MESSAGES/)(iso_[A-Za-z0-9_]+\.mo)$') { throw 'Invalid locale alias entry' }; $dir=$Matches[1]; $loc=$Matches[2]; $alias=$Matches[3]; if($loc -eq '.' -or $loc -eq '..' -or -not $map.ContainsKey($alias) -or $p[0] -cne ($dir+$map[$alias]) -or $seen.ContainsKey($p[1])) { throw 'Invalid or duplicate locale alias mapping' }; $seen[$p[1]]=$true; $src=Join-Path $env:RE_ALIAS_ROOT ($p[0].Replace('/','\')); $dst=Join-Path $env:RE_ALIAS_ROOT ($p[1].Replace('/','\')); $item=Get-Item -LiteralPath $src; if($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Expected an ordinary translation file' }; [IO.File]::Copy($src,$dst,$false); $n++ }; Write-Host ('Created '+$n+' ordinary translation alias files.')"
if errorlevel 1 goto fail
rem Verify the actual runtime DLLs against those used to link the CI build.
set "RE_HASH_LIST=%ROOT%runtime-dll-sha256.txt"
set "RE_HASH_DIR=%UCRT%\bin"
"%PS%" -NoLogo -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; foreach($line in [IO.File]::ReadAllLines($env:RE_HASH_LIST)) { $s=$line.Split('|'); if($s.Length -ne 2 -or $s[0] -notmatch '^[0-9a-f]{64}$' -or $s[1] -notmatch '^[A-Za-z0-9._-]+\.dll$') { throw 'Invalid DLL manifest' }; $file=Join-Path $env:RE_HASH_DIR $s[1]; if((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ine $s[0]) { throw ('Runtime DLL mismatch: '+$s[1]) } }"
if errorlevel 1 goto fail
set "PATH=%UCRT%\bin;%SYSTEMBIN%;%SystemRoot%"
set "XDG_DATA_DIRS=%UCRT%\share"
set "GSETTINGS_SCHEMA_DIR="
set "GIO_EXTRA_MODULES="
set "GDK_PIXBUF_MODULEDIR="
set "GDK_PIXBUF_MODULE_FILE="
if not exist "%UCRT%\bin\glib-compile-schemas.exe" goto fail
"%UCRT%\bin\glib-compile-schemas.exe" "%UCRT%\share\glib-2.0\schemas"
if errorlevel 1 goto fail
if not exist "%UCRT%\bin\update-mime-database.exe" goto fail
"%UCRT%\bin\update-mime-database.exe" "%UCRT%\share\mime"
if errorlevel 1 goto fail
if exist "%UCRT%\lib\gio\modules" if exist "%UCRT%\bin\gio-querymodules.exe" (
  "%UCRT%\bin\gio-querymodules.exe" "%UCRT%\lib\gio\modules"
  if errorlevel 1 goto fail
)
if exist "%UCRT%\lib\gdk-pixbuf-2.0\2.10.0\loaders" if exist "%UCRT%\bin\gdk-pixbuf-query-loaders.exe" (
  set "GDK_PIXBUF_MODULEDIR=%UCRT%\lib\gdk-pixbuf-2.0\2.10.0\loaders"
  "%UCRT%\bin\gdk-pixbuf-query-loaders.exe" > "%UCRT%\lib\gdk-pixbuf-2.0\2.10.0\loaders.cache"
  if errorlevel 1 goto fail
)
if not exist "%UCRT%\share\icons\Adwaita\index.theme" goto fail
if not exist "%UCRT%\share\icons\hicolor\index.theme" goto fail
if not exist "%UCRT%\share\mime\mime.cache" goto fail
if not exist "%UCRT%\share\glib-2.0\schemas\gschemas.compiled" goto fail
rmdir "%DEST%\downloads" 2>nul
> "%UCRT%\.rustexplorer-runtime-ready" echo RustExplorer local runtime prepared and verified.
if errorlevel 1 goto fail
echo Local runtime ready. No system settings changed.
exit /b 0
:fetch
set "PACKAGE=%~1"
set "FILENAME=%~2"
set "RE_HASH_EXPECTED=%~3"
set "RE_EXPECT_SIZE=%~4"
set "RE_HASH_PATH=%DEST%\downloads\%FILENAME%"
set "FILELIST=%ROOT%runtime-file-lists\%PACKAGE%.txt"
if not exist "%FILELIST%" exit /b 1
echo Downloading %PACKAGE% ...
"%SYSTEMBIN%\curl.exe" --fail --location --proto "=https" --proto-redir "=https" --retry 2 --connect-timeout 20 --max-time 300 --output "%RE_HASH_PATH%" "https://repo.msys2.org/mingw/ucrt64/%FILENAME%"
if errorlevel 1 exit /b 1
"%PS%" -NoLogo -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; if((Get-Item -LiteralPath $env:RE_HASH_PATH).Length -ne [long]$env:RE_EXPECT_SIZE -or (Get-FileHash -LiteralPath $env:RE_HASH_PATH -Algorithm SHA256).Hash -ine $env:RE_HASH_EXPECTED) { throw 'Official package size or SHA-256 mismatch' }"
if errorlevel 1 exit /b 1
"%SYSTEMBIN%\tar.exe" -xf "%RE_HASH_PATH%" -C "%DEST%" -T "%FILELIST%"
if errorlevel 1 exit /b 1
del /q "%RE_HASH_PATH%"
exit /b 0
:fail
echo Runtime preparation failed. No system changes were made.
rem Remove only the new directory this invocation created; never a pre-existing runtime.
rmdir /s /q "%DEST%"
exit /b 11
:occupied
echo Runtime folder already exists without a completion marker. Will not overwrite it.
echo Close other setup windows; extract the ZIP into a fresh folder if necessary.
exit /b 12
:invalid
echo Missing runtime manifest. Extract the complete archive.
exit /b 13
:missing_tools
echo Windows curl.exe, tar.exe or PowerShell is unavailable.
exit /b 14
