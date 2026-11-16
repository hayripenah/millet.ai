@echo off
setlocal EnableExtensions
set "DIR=%USERPROFILE%\tools"
if not exist "%DIR%" mkdir "%DIR%"
cd /d "%DIR%" || exit /b 1
if exist zig-windows-x86_64-0.13.0\zig.exe (
  echo zig already extracted
  exit /b 0
)
if not exist zig-windows-x86_64-0.13.0.zip (
  echo downloading zig...
  curl.exe -L --retry 5 --retry-all-errors --retry-delay 3 --connect-timeout 30 -o zig-windows-x86_64-0.13.0.zip https://ziglang.org/download/0.13.0/zig-windows-x86_64-0.13.0.zip
  if errorlevel 1 exit /b 1
)
echo extracting...
tar -xf zig-windows-x86_64-0.13.0.zip
if errorlevel 1 exit /b 1
if exist zig-windows-x86_64-0.13.0\zig.exe (
  echo zig ready
  exit /b 0
)
echo extract layout unexpected
dir /b
exit /b 1
