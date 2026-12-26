@echo off
chcp 65001 >nul
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '%~f0'"
  exit /b
)
echo Đang trả lại Task Manager của Windows...
reg delete "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe" /v Debugger /f
sfc /scanfile=%windir%\System32\taskmgr.exe
echo.
echo Xong. Bấm Ctrl+Shift+Esc để thử. Dòng báo không tìm thấy khóa registry thì bỏ qua.
pause
