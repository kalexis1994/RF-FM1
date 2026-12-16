@echo off
pwsh.exe -NoProfile -File "%~dp0tools\start.ps1"
if errorlevel 1 pause
