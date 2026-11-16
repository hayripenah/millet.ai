@echo off
cd /d "%~dp0" || exit /b 1
git rm -f --ignore-unmatch push_all.bat
git add -A
git add -f android/app/src/main/jniLibs/arm64-v8a/libmillet_mobile_ffi.so
git add -f android/app/src/main/jniLibs/armeabi-v7a/libmillet_mobile_ffi.so
git add -f android/app/src/main/jniLibs/x86_64/libmillet_mobile_ffi.so
git add -f dist/radxa/millet
git status
git commit -m "Track Android jniLibs shared objects in the repository."
git push
git log -2 --oneline
git status
del /q "%~f0"
exit /b %ERRORLEVEL%
