@echo off
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '%~f0'"
  exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0so-voi-taskmgr.ps1" -LanDau -Runs 2 -Out "%~dp0ket-qua-phan-1.txt"
if errorlevel 1 goto end
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0so-voi-taskmgr.ps1" -Runs 2 -CpuSeconds 5 -SettleSeconds 3 -Out "%~dp0ket-qua-phan-2.txt"
if errorlevel 1 goto end
copy /b "%~dp0ket-qua-phan-1.txt"+"%~dp0ket-qua-phan-2.txt" "%~dp0ket-qua-do-cuoi.txt" >nul
del "%~dp0ket-qua-phan-1.txt" "%~dp0ket-qua-phan-2.txt"
echo.
echo XONG. File ket qua: ket-qua-do-cuoi.txt
:end
echo.
pause
