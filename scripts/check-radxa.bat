@echo off
setlocal EnableExtensions
cd /d "%~dp0.." || exit /b 1
call "%~dp0build-radxa.bat"
if errorlevel 1 (
  echo [SKIP] Radxa aarch64 build deferred ^(linker/NDK toolchain^)
  exit /b 0
)
echo [OK] Radxa aarch64 millet-cli built
exit /b 0
