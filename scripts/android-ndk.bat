@echo off
setlocal EnableExtensions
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
if not defined ANDROID_NDK_HOME if defined ANDROID_HOME if exist "%ANDROID_HOME%\ndk" (
  for /f "delims=" %%D in ('dir /b /ad /o-n "%ANDROID_HOME%\ndk" 2^>nul') do (
    if not defined ANDROID_NDK_HOME set "ANDROID_NDK_HOME=%ANDROID_HOME%\ndk\%%D"
  )
)
if not defined ANDROID_NDK_HOME if exist "%LOCALAPPDATA%\Android\Sdk\ndk" (
  for /f "delims=" %%D in ('dir /b /ad /o-n "%LOCALAPPDATA%\Android\Sdk\ndk" 2^>nul') do (
    if not defined ANDROID_NDK_HOME set "ANDROID_NDK_HOME=%LOCALAPPDATA%\Android\Sdk\ndk\%%D"
  )
)
if not defined ANDROID_NDK_HOME if exist "%USERPROFILE%\Android\Sdk\ndk" (
  for /f "delims=" %%D in ('dir /b /ad /o-n "%USERPROFILE%\Android\Sdk\ndk" 2^>nul') do (
    if not defined ANDROID_NDK_HOME set "ANDROID_NDK_HOME=%USERPROFILE%\Android\Sdk\ndk\%%D"
  )
)
if not defined ANDROID_NDK_HOME if exist "%USERPROFILE%\tools\android-ndk-r27c\ndk-build.cmd" (
  set "ANDROID_NDK_HOME=%USERPROFILE%\tools\android-ndk-r27c"
)
if not defined ANDROID_NDK_HOME (
  echo NDK not found. Install Android NDK and set ANDROID_NDK_HOME, or use Android Studio SDK Manager.
  exit /b 1
)
if not exist "%ANDROID_NDK_HOME%" (
  echo ANDROID_NDK_HOME missing on disk: %ANDROID_NDK_HOME%
  exit /b 1
)
echo using NDK %ANDROID_NDK_HOME%

set "OUT=%CD%\android\app\src\main\jniLibs"
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "%OUT%" build -p millet-mobile-ffi --release
exit /b %ERRORLEVEL%
