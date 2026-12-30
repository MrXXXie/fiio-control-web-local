@echo off
powershell.exe -NoProfile -ExecutionPolicy AllSigned -File "%~dp0Setup.ps1" Uninstall
exit /b %errorlevel%
