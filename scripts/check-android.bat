@echo off
setlocal EnableExtensions
cd /d "%~dp0.." || exit /b 1
set "ASSETS=%CD%\android\app\src\main\assets"
set "JNI=%CD%\android\app\src\main\jniLibs"

if not exist "%ASSETS%\tokenizer.mltk" (
  call "%~dp0init-android-slm.bat" || exit /b 1
)
if not exist "%ASSETS%\model.mlnn" (
  echo missing %ASSETS%\model.mlnn
  exit /b 1
)
echo [OK] android assets SLM present

dir /s /b "%JNI%\*.so" >nul 2>&1
if errorlevel 1 (
  echo jniLibs .so missing; attempting android-ndk.bat...
  call "%~dp0android-ndk.bat"
  if errorlevel 1 (
    echo [SKIP] android native libs unavailable ^(NDK/cargo-ndk^)
    echo [OK] android soft gate: assets OK, native deferred
    exit /b 0
  )
)

dir /s /b "%JNI%\*.so" >nul 2>&1
if errorlevel 1 (
  echo [SKIP] android native libs still missing
  exit /b 0
)
echo [OK] android jniLibs .so present
exit /b 0
