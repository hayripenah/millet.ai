@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0.." || exit /b 1
set "OUT=%CD%\android\app\src\main\assets"
if not exist "%OUT%" mkdir "%OUT%"
cargo run -q -p millet-cli --release --message-format=short -- init-slm --out "%OUT%"
exit /b %ERRORLEVEL%
