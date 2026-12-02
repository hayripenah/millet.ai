@echo off
setlocal EnableExtensions
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0.." || exit /b 1

set "OUT=%TEMP%\millet-live1"
if exist "%OUT%" rmdir /s /q "%OUT%"
mkdir "%OUT%" || exit /b 1

set "SCRIPT=%OUT%\cmds.txt"
set "LOG=%OUT%\session.log"
> "%SCRIPT%" echo(/status
>> "%SCRIPT%" echo(/skills
>> "%SCRIPT%" echo(/skill --note-write
>> "%SCRIPT%" echo(/plan
>> "%SCRIPT%" echo(/approve
>> "%SCRIPT%" echo(/step
>> "%SCRIPT%" echo(/status
>> "%SCRIPT%" echo(/quit

echo === live skill session ===
cargo run -q -p millet-cli --release --message-format=short -- --skills tests\fixtures\skills < "%SCRIPT%" > "%LOG%" 2>&1
set "RC=%ERRORLEVEL%"
type "%LOG%"
if not "%RC%"=="0" exit /b %RC%

findstr /c:"skill:note-write" "%LOG%" >nul || (
  echo FAIL: expected skill:note-write origin
  exit /b 1
)
findstr /c:"exit: 0" "%LOG%" >nul || (
  echo FAIL: expected successful step
  exit /b 1
)
findstr /c:"plan complete" "%LOG%" >nul || (
  echo FAIL: expected completed plan
  exit /b 1
)
echo [OK] live skill smoke passed
exit /b 0
