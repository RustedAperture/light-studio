@echo off
powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File "%~dp0profile-still.ps1" %*
set "result=%errorlevel%"
pause
exit /b %result%
