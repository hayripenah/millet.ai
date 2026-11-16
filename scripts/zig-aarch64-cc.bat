@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0zig-aarch64-cc.ps1" %*
exit /b %ERRORLEVEL%
