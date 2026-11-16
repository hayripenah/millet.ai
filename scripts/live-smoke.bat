@echo off
setlocal EnableExtensions
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0.." || exit /b 1

set "OUT=%TEMP%\millet-live1"
if exist "%OUT%" rmdir /s /q "%OUT%"
mkdir "%OUT%" || exit /b 1

echo === init-slm ===
cargo run -q -p millet-cli --release --message-format=short -- init-slm --out "%OUT%" || exit /b 1

set "SCRIPT=%OUT%\cmds.txt"
set "LOG=%OUT%\session.log"
> "%SCRIPT%" echo status
>> "%SCRIPT%" echo observe whoami
>> "%SCRIPT%" echo allow docs.rs
>> "%SCRIPT%" echo status
>> "%SCRIPT%" echo add whoami
>> "%SCRIPT%" echo add whoami
>> "%SCRIPT%" echo propose identity check
>> "%SCRIPT%" echo approve
>> "%SCRIPT%" echo run
>> "%SCRIPT%" echo done+
>> "%SCRIPT%" echo status
>> "%SCRIPT%" echo plan identity check
>> "%SCRIPT%" echo approve
>> "%SCRIPT%" echo run
>> "%SCRIPT%" echo done+
>> "%SCRIPT%" echo status
>> "%SCRIPT%" echo quit

echo === live session ===
cargo run -q -p millet-cli --release --message-format=short -- --db "%OUT%\millet.db" --repl < "%SCRIPT%" > "%LOG%" 2>&1
set "RC=%ERRORLEVEL%"
type "%LOG%"
if not "%RC%"=="0" exit /b %RC%

findstr /c:"learned=crystallized" "%LOG%" >nul || (
  echo FAIL: expected learned=crystallized
  exit /b 1
)
findstr /c:"origin=crystal:" "%LOG%" >nul || (
  echo FAIL: expected crystal recall on second plan
  exit /b 1
)
findstr /c:"learned=reinforced" "%LOG%" >nul || (
  echo FAIL: expected learned=reinforced
  exit /b 1
)
findstr /c:"slm=on" "%LOG%" >nul || (
  echo FAIL: expected slm=on
  exit /b 1
)
echo [OK] live agent smoke passed
exit /b 0
