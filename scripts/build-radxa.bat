@echo off
setlocal EnableExtensions EnableDelayedExpansion
rem Do not call vcvars here: MSVC env breaks zig-as-linker for aarch64-linux-gnu.
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "%USERPROFILE%\tools\zig-windows-x86_64-0.13.0\zig.exe" (
  set "PATH=%USERPROFILE%\tools\zig-windows-x86_64-0.13.0;%PATH%"
)
for /d %%D in ("%LOCALAPPDATA%\Microsoft\WinGet\Packages\zig.zig_*\zig-*\") do (
  if exist "%%~Dzig.exe" set "PATH=%%~D;%PATH%"
)
cd /d "%~dp0.." || exit /b 1

set "TARGET=aarch64-unknown-linux-gnu"
rustup target list --installed 2>nul | findstr /i "%TARGET%" >nul
if errorlevel 1 (
  echo adding rustup target %TARGET%
  rustup target add %TARGET% || exit /b 1
)

set "ZIGCC=%~dp0zig-aarch64-cc.bat"
set "ZIGAR=%~dp0zig-aarch64-ar.bat"

if not defined CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER (
  where aarch64-linux-gnu-gcc >nul 2>&1
  if not errorlevel 1 (
    set "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc"
    set "CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc"
    set "CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++"
  )
)
if not defined CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER (
  where zig >nul 2>&1
  if not errorlevel 1 if exist "!ZIGCC!" (
    set "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=!ZIGCC!"
    set "CC_aarch64_unknown_linux_gnu=!ZIGCC!"
    set "CXX_aarch64_unknown_linux_gnu=!ZIGCC!"
    set "AR_aarch64_unknown_linux_gnu=!ZIGAR!"
    set "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_AR=!ZIGAR!"
  )
)
if not defined CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER (
  echo No aarch64 Linux linker. Install zig under %%USERPROFILE%%\tools or set CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER.
  exit /b 1
)

echo building millet-cli for Radxa Zero ^(%TARGET%^)
echo linker=!CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER!
cargo build -p millet-cli --release --target %TARGET%
if errorlevel 1 exit /b 1

set "OUTDIR=%CD%\dist\radxa"
if not exist "%OUTDIR%" mkdir "%OUTDIR%"
if defined CARGO_TARGET_DIR (
  set "BIN=%CARGO_TARGET_DIR%\%TARGET%\release\millet"
) else (
  set "BIN=%CD%\target\%TARGET%\release\millet"
)
rem sandbox cargo target may differ; search common locations
if not exist "!BIN!" if defined CARGO_TARGET_DIR set "BIN=%CARGO_TARGET_DIR%\%TARGET%\release\millet"
for /f "delims=" %%F in ('dir /s /b "%TEMP%\cursor-sandbox-cache\*\cargo-target\%TARGET%\release\millet" 2^>nul') do (
  if not exist "!BIN!" set "BIN=%%F"
)
if exist "!BIN!" (
  copy /y "!BIN!" "%OUTDIR%\millet" >nul
  echo wrote %OUTDIR%\millet
) else (
  echo build ok but binary path not found for copy
)
exit /b 0
