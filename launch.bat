@echo off
rem Emuera (Rust/Tauri) - normal launch
rem Usage: launch.bat [game_dir] [--save-dir DIR]
setlocal
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"

set "EXE=%ROOT%\target\release\emuera-tauri.exe"
if exist "%EXE%" goto run

echo [Emuera] Release binary not found. Building...
pushd "%ROOT%"
cargo build --release -p emuera-tauri
set "BUILD_ERR=%ERRORLEVEL%"
popd
if not "%BUILD_ERR%"=="0" goto build_failed
if not exist "%EXE%" goto build_failed

:run
start "" "%EXE%" %*
endlocal
exit /b 0

:build_failed
echo [Emuera] Build failed (exit code %BUILD_ERR%).
pause
endlocal
exit /b 1
