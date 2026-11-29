@echo off
rem Emuera (Rust/Tauri) - debug launch
rem Uses the debug build (console window, debug assertions) with --debug mode.
rem Usage: launch-debug.bat [game_dir] [--save-dir DIR]
setlocal
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "RUST_BACKTRACE=1"
if not defined RUST_LOG set "RUST_LOG=debug"

set "EXE=%ROOT%\target\debug\emuera-tauri.exe"
if exist "%EXE%" goto run

echo [Emuera] Debug binary not found. Building...
pushd "%ROOT%"
cargo build -p emuera-tauri
set "BUILD_ERR=%ERRORLEVEL%"
popd
if not "%BUILD_ERR%"=="0" goto build_failed
if not exist "%EXE%" goto build_failed

:run
echo [Emuera] Starting debug build: "%EXE%" --debug %*
"%EXE%" --debug %*
set "APP_ERR=%ERRORLEVEL%"
echo.
echo [Emuera] Exited with code %APP_ERR%.
pause
endlocal
exit /b %APP_ERR%

:build_failed
echo [Emuera] Build failed (exit code %BUILD_ERR%).
pause
endlocal
exit /b 1
