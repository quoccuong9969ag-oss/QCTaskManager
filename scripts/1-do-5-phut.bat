@echo off
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '%~f0'"
  exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0so-voi-taskmgr.ps1" -Runs 3 -CpuSeconds 10 -SettleSeconds 4
echo.
pause
