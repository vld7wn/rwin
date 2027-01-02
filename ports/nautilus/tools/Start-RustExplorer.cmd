@echo off
rem SPDX-License-Identifier: GPL-3.0-or-later
rem A process-local launcher. No installation, registry changes, or shell replacement.
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0"
set "RUNTIME=%RUSTEXPLORER_UCRT64%"
if not defined RUNTIME if exist "%ROOT%runtime\ucrt64\.rustexplorer-runtime-ready" set "RUNTIME=%ROOT%runtime\ucrt64"
if not defined RUNTIME if not exist "%ROOT%runtime-offline.txt" if not exist "%ROOT%runtime-bundled\" if exist "%SystemDrive%\msys64\ucrt64\bin\libgtk-4-1.dll" set "RUNTIME=%SystemDrive%\msys64\ucrt64"
if not exist "%ROOT%bin\RustExplorer.exe" goto missing_app
if not exist "%ROOT%runtime-dlls.txt" goto missing_inventory
if not exist "%ROOT%share\glib-2.0\schemas\gschemas.compiled" goto missing_app
if not defined RUNTIME goto prepare_runtime
:check_runtime
if not exist "%RUNTIME%\bin\libgtk-4-1.dll" goto missing_runtime
for /f "usebackq delims=" %%D in ("%ROOT%runtime-dlls.txt") do if not exist "%RUNTIME%\bin\%%D" (
  echo Missing UCRT64 library: %%D
  goto missing_runtime
)
rem Do not use any other MinGW, MSYS or third-party PATH entries.
set "PATH=%ROOT%bin;%RUNTIME%\bin;%SystemRoot%\System32;%SystemRoot%"
set "GDK_BACKEND=win32"
set "GIO_EXTRA_MODULES="
set "GDK_PIXBUF_MODULEDIR="
set "GDK_PIXBUF_MODULE_FILE="
if exist "%RUNTIME%\lib\gdk-pixbuf-2.0\2.10.0\loaders.cache" set "GDK_PIXBUF_MODULE_FILE=%RUNTIME%\lib\gdk-pixbuf-2.0\2.10.0\loaders.cache"
set "GSETTINGS_SCHEMA_DIR=%ROOT%share\glib-2.0\schemas"
set "XDG_DATA_DIRS=%ROOT%share;%RUNTIME%\share"
rem The launcher does not request elevation or alter Defender/SmartScreen.
"%ROOT%bin\RustExplorer.exe" %*
set "RC=%ERRORLEVEL%"
if not "%RC%"=="0" (
  echo RustExplorer exited with code %RC%.
  if "%~1"=="" pause
)
exit /b %RC%
:prepare_runtime
if not exist "%ROOT%Prepare-RustExplorerRuntime.cmd" goto no_runtime_plan
if not exist "%ROOT%runtime-downloads.txt" goto no_runtime_plan
call "%ROOT%Prepare-RustExplorerRuntime.cmd"
if errorlevel 1 goto preparation_failed
set "RUNTIME=%ROOT%runtime\ucrt64"
goto check_runtime
:no_runtime_plan
set "RUNTIME=%SystemDrive%\msys64\ucrt64"
goto missing_runtime
:preparation_failed
echo RustExplorer was not started. See the preparation message above.
if "%~1"=="" pause
exit /b 5
:missing_app
echo Extract the complete RustExplorer archive before starting the application.
exit /b 2
:missing_inventory
echo Missing runtime-dlls.txt. This preview has no verified runtime inventory.
exit /b 3
:missing_runtime
echo Compatible UCRT64 runtime missing from "%RUNTIME%".
echo See README.txt and runtime-packages.txt. No changes were made.
if "%~1"=="" pause
exit /b 4
