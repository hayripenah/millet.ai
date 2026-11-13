@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "C:\Users\FURKAN\Desktop\YEK\Cursor\millet.ai" || exit /b 1
where link
cargo --version
cargo check --workspace --message-format=short --quiet || exit /b 1
cargo test -q --workspace
exit /b %ERRORLEVEL%
