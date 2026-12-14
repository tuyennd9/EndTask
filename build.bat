@echo off
setlocal
cd /d "%~dp0" || exit /b 1
cargo build --release --locked || exit /b 1
if not exist "dist" mkdir "dist"
if errorlevel 1 exit /b 1
copy /b /y "target\release\endtask.exe" "dist\EndTask.exe.tmp" >nul || exit /b 1
move /y "dist\EndTask.exe.tmp" "dist\EndTask.exe" >nul || exit /b 1
echo Ready: dist\EndTask.exe
