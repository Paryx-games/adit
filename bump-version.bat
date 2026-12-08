@echo off
setlocal

rem run from the script's own folder so relative paths work from anywhere
pushd "%~dp0"
if errorlevel 1 (
    echo Could not switch to the script folder.
    set "result=1"
    goto :finish
)

node scripts/version.cjs bump
set "result=%errorlevel%"
popd

if not "%result%"=="0" (
    echo.
    echo Version bump failed. See the error above.
    echo Node.js and Cargo must be installed.
)

:finish
rem pausing is opt-in so automated launches never wait for another key
if /i "%~1"=="--pause" pause
exit /b %result%
