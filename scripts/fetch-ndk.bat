@echo off
setlocal EnableExtensions
set "DIR=%USERPROFILE%\tools"
if not exist "%DIR%" mkdir "%DIR%"
cd /d "%DIR%" || exit /b 1
if exist android-ndk-r27c\ndk-build.cmd (
  echo NDK already extracted
  exit /b 0
)
if not exist android-ndk-r27c-windows.zip (
  echo downloading NDK...
  curl.exe -L --retry 5 --retry-all-errors --retry-delay 3 --connect-timeout 30 -o android-ndk-r27c-windows.zip https://dl.google.com/android/repository/android-ndk-r27c-windows.zip
  if errorlevel 1 exit /b 1
)
echo extracting...
tar -xf android-ndk-r27c-windows.zip
if errorlevel 1 exit /b 1
if exist android-ndk-r27c (
  echo NDK ready at %DIR%\android-ndk-r27c
  exit /b 0
)
echo extract layout unexpected
dir /b
exit /b 1
