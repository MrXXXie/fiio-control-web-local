@echo off
setlocal
set "PSModulePath=%SystemRoot%\System32\WindowsPowerShell\v1.0\Modules"
set "FIIO_BASE=%~1"
powershell.exe -NoProfile -ExecutionPolicy AllSigned -File "%~dp0Setup.ps1" Install
exit /b %errorlevel%
