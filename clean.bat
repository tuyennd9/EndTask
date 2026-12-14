@echo off
setlocal DisableDelayedExpansion
cd /d "%~dp0" || exit /b 1
if not exist "Cargo.toml" (
    echo Khong tim thay Cargo.toml. Hay dat file nay trong thu muc project.
    if /i not "%~1"=="--no-pause" pause
    exit /b 1
)
powershell.exe -NoProfile -NonInteractive -Command ^
  "$ErrorActionPreference = 'Stop';" ^
  "$en = $false;" ^
  "$config = Join-Path $env:APPDATA 'EndTask\settings.json';" ^
  "if (Test-Path -LiteralPath $config) { try { $en = (Get-Content -Raw -Encoding UTF8 -LiteralPath $config | ConvertFrom-Json).language -eq 'en' } catch { $en = $false } };" ^
  "function Get-BuildStats { if (!(Test-Path -LiteralPath 'target' -PathType Container)) { return @{Count=0; Sum=0} }; Get-ChildItem -LiteralPath 'target' -File -Force -Recurse | Measure-Object -Property Length -Sum };" ^
  "try {" ^
  "  if ($en) { Write-Host 'Cleaning target...' } else { Write-Host 'Dang don thu muc target...' };" ^
  "  $root = $PWD.Path; $target = Join-Path $root 'target';" ^
  "  $meta = cargo metadata --format-version 1 --no-deps --offline | ConvertFrom-Json;" ^
  "  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE };" ^
  "  $linked = (Test-Path -LiteralPath $target) -and ((Get-Item -LiteralPath $target -Force).Attributes -band [IO.FileAttributes]::ReparsePoint);" ^
  "  if ($linked -or $meta.workspace_root -ne $root -or $meta.target_directory -ne $target -or ($meta.build_directory -and $meta.build_directory -ne $target)) {" ^
  "    if ($en) { throw 'Only the local project target directory can be cleaned.' } else { throw 'Chi cho phep don thu muc target cua du an nay.' }" ^
  "  };" ^
  "  $before = Get-BuildStats;" ^
  "  $output = & { $ErrorActionPreference = 'Continue'; cargo clean --color never 2>&1 };" ^
  "  $code = $LASTEXITCODE;" ^
  "  if ($code -ne 0) { $output | ForEach-Object { if ($_.ToString() -ne 'System.Management.Automation.RemoteException') { Write-Host $_ } }; if ($en) { Write-Host 'Cleanup failed. Error code:' $code } else { Write-Host 'Don dep that bai. Ma loi:' $code }; exit $code };" ^
  "  $after = Get-BuildStats;" ^
  "  $count = [Math]::Max(0L, ([long]$before.Count - [long]$after.Count));" ^
  "  $bytes = [Math]::Max(0L, ([long]$before.Sum - [long]$after.Sum));" ^
  "  $unit = 'B'; $size = [double]$bytes;" ^
  "  foreach ($next in 'KiB','MiB','GiB','TiB') { if ($size -lt 1024) { break }; $size /= 1024; $unit = $next };" ^
  "  $message = if ($en) { 'Files removed: {0}. Total size: {1:0.##} {2}.' } else { 'Da don {0} tep, tong dung luong {1:0.##} {2}.' };" ^
  "  Write-Host ($message -f $count, $size, $unit); exit 0" ^
  "} catch { if ($en) { Write-Host 'Cleanup failed.' } else { Write-Host 'Don dep that bai.' }; Write-Host $_.Exception.Message; exit 1 }"
set "result=%errorlevel%"
if /i not "%~1"=="--no-pause" (
    if "%result%"=="0" (timeout /t 10 >nul 2>&1) else (pause)
)
exit /b %result%
