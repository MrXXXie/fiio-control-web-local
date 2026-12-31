@echo off
setlocal
set "PSModulePath=%SystemRoot%\System32\WindowsPowerShell\v1.0\Modules"
powershell.exe -NoProfile -ExecutionPolicy AllSigned -File "%~dp0Setup.ps1" Uninstall
exit /b %errorlevel%
