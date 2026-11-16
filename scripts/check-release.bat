@echo off
call "%~dp0check-test.bat" || exit /b 1
call "%~dp0check-budget.bat" || exit /b 1
call "%~dp0check-android.bat" || exit /b 1
call "%~dp0check-radxa.bat" || exit /b 1
call "%~dp0live-smoke.bat" || exit /b 1
echo [OK] release gate passed
exit /b 0
