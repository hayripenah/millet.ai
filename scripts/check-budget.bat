@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "C:\Users\FURKAN\Desktop\YEK\Cursor\millet.ai" || exit /b 1
cargo test -q -p millet-tests --test latency --test memory_cycle --message-format=short || exit /b 1
cargo build -q --release -p millet-cli -p millet-desktop --message-format=short || exit /b 1
set MILLET_RELEASE_BUDGET=1
cargo test -q -p millet-tests --test binary_budget --test ram_budget --message-format=short -- --nocapture
exit /b %ERRORLEVEL%
