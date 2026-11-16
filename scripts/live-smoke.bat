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
> "%SCRIPT%" echo status
>> "%SCRIPT%" echo observe whoami
>> "%SCRIPT%" echo allow docs.rs
>> "%SCRIPT%" echo status
>> "%SCRIPT%" echo add whoami
>> "%SCRIPT%" echo add whoami
>> "%SCRIPT%" echo propose
>> "%SCRIPT%" echo approve
>> "%SCRIPT%" echo run
>> "%SCRIPT%" echo done+
>> "%SCRIPT%" echo status
>> "%SCRIPT%" echo quit

echo === live session ===
cargo run -q -p millet-cli --release --message-format=short -- --db "%OUT%\millet.db" --repl < "%SCRIPT%"
exit /b %ERRORLEVEL%
