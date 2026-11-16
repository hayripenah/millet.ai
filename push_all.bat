@echo off
cd /d "%~dp0" || exit /b 1
git add -A
git status
git commit -m "Ship native Android/Radxa artifacts and full live agent smoke." -m "Track jniLibs .so and Radxa binary, harden observe latency gate, assert crystallize/reinforce in live-smoke, include smoke in release gate."
if errorlevel 1 exit /b 1
git push -u origin HEAD
git log -2 --oneline
git status
del /q "%~f0"
exit /b %ERRORLEVEL%
