@echo off
setlocal EnableExtensions
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0.." || exit /b 1

set "TARGET=aarch64-unknown-linux-gnu"
rustup target list --installed 2>nul | findstr /i "%TARGET%" >nul
if errorlevel 1 (
  echo rustup target %TARGET% not installed. Run: rustup target add %TARGET%
  exit /b 1
)

if not defined CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER (
  where aarch64-linux-gnu-gcc >nul 2>&1
  if not errorlevel 1 set "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc"
)
if not defined CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER (
  where zig >nul 2>&1
  if not errorlevel 1 set "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=zigcc.bat"
)
if not defined CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER (
  echo No aarch64 Linux linker. Set CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER or install zig/gcc.
  exit /b 1
)

echo building millet-cli for Radxa Zero ^(%TARGET%^)
cargo build -q -p millet-cli --release --target %TARGET% --message-format=short
exit /b %ERRORLEVEL%
