# Thử thay Task Manager bằng cách chuyển hướng: cài, mọi cách mở, tắt, cập nhật, gỡ và các tình huống lỗi.
# Chỉ dùng trên máy ảo GitHub: script này đổi registry của máy.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe")
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Way {
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, int flags, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string name, string title);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int how);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
    public static void Keys(byte[] keys) {
        foreach (byte key in keys) keybd_event(key, 0, 0, IntPtr.Zero);
        Array.Reverse(keys);
        foreach (byte key in keys) keybd_event(key, 0, 2, IntPtr.Zero);
    }
}
"@
$failures = New-Object Collections.ArrayList
function Assert($Name, $Pass, $Detail) {
    Write-Host "$(if ($Pass) { 'ĐẠT' } else { 'LỖI' })  $Name`: $Detail"
    if (-not $Pass) { $null = $failures.Add($Name) }
}
function Wait-For($Seconds, $Test) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Test) { return $true }
        Start-Sleep -Milliseconds 50
    }
    $false
}
$none = [IntPtr]::Zero
$own = (Resolve-Path $Exe).Path
$folder = "$env:ProgramFiles\QCTaskManager"
$installed = "$folder\QCTaskManager.exe"
$options = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options"
$redirect = "$options\taskmgr.exe"
$uninstall = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\QCTaskManager"
$shortcut = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\QCTaskManager.lnk"
$shell = New-Object -ComObject WScript.Shell

function Run-Own($Path, $Arguments) {
    $process = Start-Process $Path -ArgumentList $Arguments -PassThru
    $null = $process.Handle
    if (-not $process.WaitForExit(60000)) { throw "Không xong: $Arguments" }
    $process.ExitCode
}
function Debugger { if (Test-Path $redirect) { (Get-Item $redirect).GetValue("Debugger") } }
function Apps { @(Get-Process QCTaskManager -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $installed }) }
function Originals { @(Get-Process Taskmgr -ErrorAction SilentlyContinue) }
function Window { [Way]::FindWindow("QCTaskManagerMain", $null) }
function Close-App {
    foreach ($app in Apps) { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(8000)) { throw "App không thoát" } }
}
function Try-Way($Name, $Do) {
    & $Do | Out-Null
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $opened = Wait-For 10 { (Window) -ne $none }
    $time = [int]$watch.Elapsed.TotalMilliseconds
    Assert $Name ($opened -and (Apps).Count -eq 1 -and (Originals).Count -eq 0) "app $((Apps).Count), Task Manager gốc $((Originals).Count), $time ms"
    Start-Sleep -Milliseconds 500
    Close-App
}

$had = Test-Path $redirect
$ways = [ordered]@{
    "Ctrl+Shift+Esc"             = { [Way]::Keys([byte[]](0x11, 0x10, 0x1B)) }
    "Chuột phải thanh tác vụ"    = { [Way]::PostMessage([Way]::FindWindow("Shell_TrayWnd", $null), 0x111, [IntPtr]420, $none) }
    "Win+X"                      = { [Way]::Keys([byte[]](0x5B, 0x58)); Start-Sleep 2; [Way]::Keys([byte[]](, 0x54)) }
    "Win+R gõ taskmgr"           = { [Way]::Keys([byte[]](0x5B, 0x52)); Start-Sleep 2; $shell.SendKeys("taskmgr{ENTER}") }
    "Tìm trong Start"            = { [Way]::Keys([byte[]](, 0x5B)); Start-Sleep 3; $shell.SendKeys("task manager"); Start-Sleep 4; $shell.SendKeys("{ENTER}") }
    "Từ cửa sổ quyền quản trị"   = { cmd /c start taskmgr }
    "Bản 32-bit trong SysWOW64"  = { Start-Process "$env:windir\SysWOW64\taskmgr.exe" }
    "Lối tắt trong Start"        = { Start-Process $shortcut }
}

Write-Host "--- Không ghi đè app khác"
if (-not $had) { New-Item $redirect | Out-Null }
New-ItemProperty $redirect -Name Debugger -Value '"C:\Tools\app-khac.exe"' | Out-Null
$code = Run-Own $own "--thay bat"
Assert "Từ chối khi app khác đang thay" ($code -eq 10 -and -not (Test-Path $folder)) "mã $code"
$code = Run-Own $own "--thay tat"
Assert "Tắt không đụng giá trị của app khác" ((Debugger) -eq '"C:\Tools\app-khac.exe"') "$(Debugger)"
Remove-ItemProperty $redirect -Name Debugger
if (-not $had) { Remove-Item $redirect }

Write-Host "--- Bản chép không tự kiểm tra được"
$broken = "$options\QCTaskManager-moi.exe"
New-Item $broken | Out-Null
New-ItemProperty $broken -Name Debugger -Value "$env:windir\System32\where.exe" | Out-Null
$code = Run-Own $own "--thay bat"
Assert "Không thay khi tự kiểm tra hỏng" ($code -eq 13 -and -not (Debugger) -and -not (Test-Path $installed)) "mã $code, còn $(@(Get-ChildItem $folder).Count) file"
Remove-Item $broken

Write-Host "--- Bật"
$code = Run-Own $own "--thay bat"
Assert "Bật" ($code -eq 0 -and (Debugger) -eq "`"$installed`"") "mã $code, $(Debugger)"
Assert "Chép đúng file" ((Get-FileHash $own).Hash -eq (Get-FileHash $installed).Hash) $installed
Assert "Không còn file tạm" (-not (Test-Path "$folder\QCTaskManager-moi.exe")) (@(Get-ChildItem $folder | ForEach-Object Name) -join ", ")
$writers = (Get-Acl $installed).Access | Where-Object { $_.AccessControlType -eq "Allow" -and ($_.FileSystemRights -band [Security.AccessControl.FileSystemRights]"Write, Delete, ChangePermissions, TakeOwnership") }
$bad = @($writers | Where-Object { $_.IdentityReference -notmatch "Administrators|SYSTEM|TrustedInstaller" })
Assert "Người dùng thường không thay được file" (-not $bad) "ghi được: $(@($writers.IdentityReference | Select-Object -Unique) -join ', ')"
$entry = Get-ItemProperty $uninstall
Assert "Mục gỡ cài đặt" ($entry.DisplayName -eq "QCTaskManager" -and $entry.UninstallString -eq "`"$installed`" --go-cai-dat") "$($entry.DisplayVersion), $($entry.UninstallString)"

Write-Host "--- Các cách mở"
foreach ($way in $ways.GetEnumerator()) { Try-Way $way.Key $way.Value }

Write-Host "--- App đang mở"
Start-Process $installed
$null = Wait-For 10 { (Window) -ne $none }
Start-Sleep 1
$null = [Way]::ShowWindow((Window), 6)
$hidden = [Way]::IsIconic((Window))
[Way]::Keys([byte[]](0x11, 0x10, 0x1B))
$shown = Wait-For 5 { -not [Way]::IsIconic((Window)) }
Start-Sleep 1
Assert "Đưa cửa sổ đang thu nhỏ lên, không mở bản thứ hai" ($hidden -and $shown -and (Apps).Count -eq 1) "$((Apps).Count) app"

Write-Host "--- Cập nhật khi app đang mở"
$newer = "$env:TEMP\ban-moi.exe"
[IO.File]::WriteAllBytes($newer, [IO.File]::ReadAllBytes($own) + [byte[]](0))
$code = Run-Own $newer "--thay cap-nhat"
Assert "Cập nhật" ($code -eq 0 -and (Get-FileHash $newer).Hash -eq (Get-FileHash $installed).Hash -and (Debugger)) "mã $code"
$old = @(Get-Process QCTaskManager*)
Assert "Bản cũ vẫn chạy" ($old.Count -eq 1) "$(@($old.Path) -join ', ')"
$null = $old[0].CloseMainWindow(); $null = $old[0].WaitForExit(8000)
Try-Way "Ctrl+Shift+Esc sau khi cập nhật" $ways["Ctrl+Shift+Esc"]

Write-Host "--- Máy đang kẹt"
$busy = foreach ($n in 1..([Environment]::ProcessorCount * 2)) { Start-Process powershell -ArgumentList "-NoProfile -Command while (1) {}" -WindowStyle Hidden -PassThru }
Start-Sleep 4
Try-Way "Ctrl+Shift+Esc khi CPU đầy" $ways["Ctrl+Shift+Esc"]
$busy | Stop-Process -Force
$auto = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"
Set-ItemProperty $auto -Name AutoRestartShell -Value 0
Get-Process explorer | Stop-Process -Force
Start-Sleep 2
Assert "Explorer đã tắt" (-not (Get-Process explorer -ErrorAction SilentlyContinue)) ""
Try-Way "Ctrl+Shift+Esc khi Explorer đã tắt" $ways["Ctrl+Shift+Esc"]
Try-Way "Mở từ lệnh khi Explorer đã tắt" $ways["Từ cửa sổ quyền quản trị"]
Set-ItemProperty $auto -Name AutoRestartShell -Value 1
Start-Process explorer
$null = Wait-For 20 { [Way]::FindWindow("Shell_TrayWnd", $null) -ne $none }

Write-Host "--- Bật, tắt bằng thực đơn"
$app = Start-Process $own -PassThru
$null = Wait-For 10 { (Window) -ne $none }
Start-Sleep 2
function Press-Menu($Id, $Agree) {
    $null = [Way]::PostMessage((Window), 0x111, [IntPtr]$Id, $none)
    $null = Wait-For 5 { [Way]::FindWindow("#32770", "QCTaskManager") -ne $none }
    Start-Sleep -Milliseconds 300
    $button = if ($Agree) { 100 } else { 2 }
    $null = [Way]::PostMessage([Way]::FindWindow("#32770", "QCTaskManager"), 0x466, [IntPtr]$button, $none) # TDM_CLICK_BUTTON
}
Press-Menu 230 $false
Start-Sleep 1
Assert "Bấm Hủy thì không đổi gì" ([bool](Debugger)) "$(Debugger)"
Press-Menu 230 $true
Assert "Tắt bằng thực đơn" (Wait-For 10 { -not (Debugger) }) "$(Debugger)"
Start-Sleep 1
Press-Menu 230 $true
Assert "Bật bằng thực đơn" (Wait-For 30 { [bool](Debugger) }) "$(Debugger)"
Start-Sleep 1
$null = $app.CloseMainWindow(); $null = $app.WaitForExit(8000)

Write-Host "--- Tắt"
$code = Run-Own $installed "--thay tat"
Assert "Tắt" ($code -eq 0 -and -not (Debugger) -and (Test-Path $redirect) -eq $had -and (Test-Path $installed)) "mã $code, khóa còn: $(Test-Path $redirect)"
[Way]::Keys([byte[]](0x11, 0x10, 0x1B))
Assert "Task Manager của Windows trở lại" (Wait-For 10 { (Originals).Count -eq 1 }) "$((Originals).Count)"
Originals | Stop-Process -Force

Write-Host "--- Lệnh cứu"
$code = Run-Own $installed "--thay bat"
$line = Get-Content "$folder\Khoi-phuc-Task-Manager.bat" -Encoding UTF8 | Where-Object { $_ -like "reg delete*" }
cmd /c $line
Assert "Lệnh cứu bỏ được chuyển hướng" ($code -eq 0 -and @($line).Count -eq 1 -and -not (Debugger)) "$line"

Write-Host "--- Gỡ khi app đang mở"
$code = Run-Own $installed "--thay bat"
Start-Process $installed
$null = Wait-For 10 { (Window) -ne $none }
$code = Run-Own $installed "--thay go"
$left = @(Get-ChildItem $folder -ErrorAction SilentlyContinue | ForEach-Object Name)
Assert "Gỡ" ($code -eq 0 -and -not (Debugger) -and -not (Test-Path $uninstall) -and -not (Test-Path $shortcut) -and -not (Test-Path $installed)) "mã $code"
Assert "Chỉ còn bản đang chạy, chờ xóa khi khởi động lại" (-not ($left | Where-Object { $_ -notlike "QCTaskManager-cu-*" })) ($left -join ", ")
$pending = (Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager").PendingFileRenameOperations -join "`n"
Assert "Windows sẽ xóa nốt" (-not $left -or $pending -like "*QCTaskManager-cu-*") ""
[Way]::Keys([byte[]](0x11, 0x10, 0x1B))
Assert "Task Manager của Windows sau khi gỡ" (Wait-For 10 { (Originals).Count -eq 1 }) "$((Originals).Count)"
Originals | Stop-Process -Force
Get-Process QCTaskManager* | Stop-Process -Force

if ($failures.Count) { throw "$($failures.Count) lỗi: $($failures -join '; ')" }
