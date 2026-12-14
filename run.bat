@echo off
cd /d "%~dp0" || exit /b 1
if not exist "dist\EndTask.exe" (
    echo Run build.bat first.
    exit /b 1
)
start "" "%~dp0dist\EndTask.exe"
