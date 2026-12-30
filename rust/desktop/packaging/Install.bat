@echo off
setlocal
set "FIIO_BASE=%~1"
powershell.exe -NoProfile -ExecutionPolicy AllSigned -File "%~dp0Setup.ps1" Install
exit /b %errorlevel%
