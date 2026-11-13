@echo off
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0.." || exit /b 1

cargo build -q -p millet-mobile-ffi --message-format=short || exit /b 1

if defined CARGO_TARGET_DIR (
  set "DLL=%CARGO_TARGET_DIR%\debug\millet_mobile_ffi.dll"
) else (
  set "DLL=%CD%\target\debug\millet_mobile_ffi.dll"
)
if not exist "%DLL%" (
  echo missing %DLL%
  exit /b 1
)

set "JAVA_ROOT=%CD%\android\app\src\main\java"
set "OUT=%JAVA_ROOT%\ai\millet\ffi"
if exist "%JAVA_ROOT%\ai\millet\uniffi" rmdir /s /q "%JAVA_ROOT%\ai\millet\uniffi"
if exist "%OUT%" rmdir /s /q "%OUT%"
mkdir "%OUT%" || exit /b 1

cargo run -q -p millet-mobile-ffi --features bindgen --bin uniffi-bindgen -- generate --library "%DLL%" --language kotlin --config "%CD%\crates\millet-mobile-ffi\uniffi.toml" --out-dir "%JAVA_ROOT%" --no-format || exit /b 1
echo wrote Kotlin bindings under android\app\src\main\java
exit /b 0
