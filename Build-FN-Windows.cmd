@echo off
setlocal
cd /d "%~dp0"
where npm.cmd >nul 2>nul || (echo Node.js is required. & exit /b 1)
where cargo.exe >nul 2>nul || (echo Rust MSVC and Visual Studio C++ Build Tools are required. & exit /b 1)
call npm ci
if errorlevel 1 exit /b 1
call npm run check
if errorlevel 1 exit /b 1
call npm run tauri build
if errorlevel 1 exit /b 1
echo Installer: src-tauri\target\release\bundle\nsis
