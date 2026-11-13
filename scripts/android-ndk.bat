@echo off
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0.." || exit /b 1

where cargo-ndk >nul 2>&1
if errorlevel 1 (
  echo install cargo-ndk: cargo install cargo-ndk
  exit /b 1
)
if not defined ANDROID_NDK_HOME (
  if defined ANDROID_NDK_ROOT set "ANDROID_NDK_HOME=%ANDROID_NDK_ROOT%"
)
if not defined ANDROID_NDK_HOME (
  echo set ANDROID_NDK_HOME to your NDK path
  exit /b 1
)

set "OUT=%CD%\android\app\src\main\jniLibs"
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "%OUT%" build -p millet-mobile-ffi --release --message-format=short
exit /b %ERRORLEVEL%
