@echo off
cd /d "%~dp0.." || exit /b 1
git add -A
git status
git commit -m "Complete Android NDK and Radxa aarch64 builds." -m "Fix cargo-ndk flags, zig linker wrapper, done+/done- CLI aliases, fetch/build scripts; soft gates now pass with local NDK/zig."
if errorlevel 1 exit /b 1
git push -u origin HEAD
git status
exit /b %ERRORLEVEL%
