@echo off
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '%~f0'"
  exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0so-voi-taskmgr.ps1" -Runs 2 -CpuSeconds 5 -SettleSeconds 3
echo.
pause
