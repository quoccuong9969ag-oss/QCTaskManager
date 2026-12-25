@echo off
chcp 65001 >nul
echo Dang doc so lieu, khoang 10 giay...
start "" /wait "%~dp0qctaskmanager.exe" --xuat "%~dp0ket-qua-so-lieu.txt"
if exist "%~dp0ket-qua-so-lieu.txt" (echo Xong. Hay gui lai file ket-qua-so-lieu.txt) else (echo Khong ghi duoc file)
pause
