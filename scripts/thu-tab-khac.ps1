# Thử tab Khởi động, Người dùng, Dịch vụ, cột bật thêm, chế độ Ít chi tiết hơn và phần app nhớ.
# Chỉ dùng trên máy ảo GitHub: script này ghi registry.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe")
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Tabs {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    public static string Text(IntPtr w) { var b = new StringBuilder(500); SendMessage(w, 0xD, (IntPtr)500, b); return b.ToString(); }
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
        Start-Sleep -Milliseconds 100
    }
    $false
}
$none = [IntPtr]::Zero
$path = (Resolve-Path $Exe).Path
$settings = "HKCU:\Software\QCTaskManager"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$approved = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
$app = $null
function Open-Own {
    $script:app = Start-Process $path -PassThru
    $null = $app.Handle
    $null = Wait-For 10 { $app.Refresh(); $app.MainWindowHandle -ne $none }
    $script:window = $app.MainWindowHandle
    Start-Sleep -Seconds 2
}
function Close-Own { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(10000)) { throw "App không thoát" } }
function Item($Id) { [Tabs]::GetDlgItem($window, $Id) }
function Count($Id) { [int][Tabs]::SendMessage((Item $Id), 0x1004, $none, $none) } # LVM_GETITEMCOUNT
function Command($Id) { $null = [Tabs]::SendMessage($window, 0x111, [IntPtr]$Id, $none) } # WM_COMMAND
function Show-Tab($Index) { $null = [Tabs]::SendMessage((Item 104), 0x1330, [IntPtr]$Index, $none) } # TCM_SETCURFOCUS
function Current-Tab { [int][Tabs]::SendMessage((Item 104), 0x130B, $none, $none) } # TCM_GETCURSEL
function Find-Text($Text) { $null = [Tabs]::SendMessage((Item 102), 0xC, $none, $Text) } # WM_SETTEXT
function Select-First($Id) { foreach ($key in 0x24, 0x28, 0x26) { $null = [Tabs]::SendMessage((Item $Id), 0x100, [IntPtr]$key, $none) } } # Home, xuống, lên
function Button { "'$([Tabs]::Text((Item 105)))' $(if ([Tabs]::IsWindowEnabled((Item 105))) { 'bật' } else { 'tắt' })" }
function Columns { [int][Tabs]::SendMessage([Tabs]::SendMessage((Item 101), 0x101F, $none, $none), 0x1200, $none, $none) } # HDM_GETITEMCOUNT
function Has-Session { [bool](logman query -ets | Select-String "QCTaskManager-Mang") }

if (Test-Path $settings) { Remove-Item $settings -Recurse }
New-ItemProperty $run -Name QcMauTab -Value "C:\Windows\System32\where.exe /qcmautab" -Force | Out-Null
if (-not (Test-Path $approved)) { New-Item $approved -Force | Out-Null }
$on = [byte[]](2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
New-ItemProperty $approved -Name QcMauTab -Value $on -PropertyType Binary -Force | Out-Null
function Mark { (Get-ItemProperty $approved).QcMauTab }
try {
    Open-Own
    Show-Tab 2; Find-Text "qcmautab"
    $null = Wait-For 10 { (Count 108) -eq 1 }
    Select-First 108
    Assert "Tab Khởi động thấy app mẫu đang bật" ((Count 108) -eq 1 -and (Button) -eq "'Tắt' bật") "$(Count 108) dòng, nút $(Button)"
    Command 105
    $isOff = Wait-For 5 { (Mark)[0] -eq 3 -and (Button) -eq "'Bật' bật" }
    Assert "Tắt app khởi động" $isOff "$((Mark) -join ' '), nút $(Button), '$([Tabs]::Text((Item 103)))'"
    Command 105
    $isOn = Wait-For 5 { (Button) -eq "'Tắt' bật" }
    Assert "Bật lại thì y như cũ" ($isOn -and ((Mark) -join ' ') -eq ($on -join ' ') -and (Get-ItemProperty $run).QcMauTab -eq "C:\Windows\System32\where.exe /qcmautab") ((Mark) -join ' ')
    Find-Text ""

    Show-Tab 5; Find-Text "RpcSs"
    $null = Wait-For 10 { (Count 110) -ge 1 }
    Select-First 110
    Assert "Tab Dịch vụ khóa dịch vụ không dừng được" ((Button) -eq "'Dừng' tắt") "nút $(Button), '$([Tabs]::Text((Item 103)))'"
    Find-Text ""
    Assert "Tab Dịch vụ có đủ dịch vụ" ([math]::Abs((Count 110) - (Get-Service).Count) -le 5) "$(Count 110) dòng, Windows đếm $((Get-Service).Count)"

    Show-Tab 3
    $null = Wait-For 10 { (Count 109) -ge 1 }
    Assert "Tab Người dùng có người đang đăng nhập" ((Count 109) -ge 1) "$(Count 109) dòng, '$([Tabs]::Text((Item 103)))'"

    Show-Tab 4
    Command 111
    Start-Sleep -Seconds 2
    $few = Count 101
    Assert "Ít chi tiết hơn" (-not [Tabs]::IsWindowVisible((Item 104)) -and -not [Tabs]::IsWindowVisible((Item 102)) -and (Columns) -eq 1 -and $few -ge 1 -and $few -lt 20) "$few app, nút '$([Tabs]::Text((Item 111)))'"
    Close-Own; Open-Own
    Assert "Nhớ chế độ Ít chi tiết hơn" (-not [Tabs]::IsWindowVisible((Item 104)) -and (Count 101) -ge 1) "$(Count 101) app"
    Command 111
    Start-Sleep -Seconds 2
    Assert "Trở lại đủ chi tiết, đúng tab cũ" ([Tabs]::IsWindowVisible((Item 104)) -and (Current-Tab) -eq 4 -and (Count 107) -gt 50) "tab $(Current-Tab), $(Count 107) dòng"
    Close-Own; Open-Own
    Assert "Nhớ tab mở lần cuối" ((Current-Tab) -eq 4 -and (Count 107) -gt 50) "tab $(Current-Tab), $(Count 107) dòng"

    Command 243 # Tùy chọn > Tab khi mở app > Khởi động
    Close-Own; Open-Own
    Assert "Mở đúng tab đã chọn" ((Current-Tab) -eq 2 -and [Tabs]::IsWindowVisible((Item 108))) "tab $(Current-Tab)"
    Show-Tab 7
    Close-Own; Open-Own
    Assert "Vẫn mở tab đã chọn dù tab dùng cuối là Tăng tốc" ((Current-Tab) -eq 2) "tab $(Current-Tab)"
    Show-Tab 7
    Command 240 # Tab dùng lần cuối
    Close-Own; Open-Own
    Assert "Trở lại tab dùng lần cuối" ((Current-Tab) -eq 7 -and [Tabs]::IsWindowVisible((Item 113))) "tab $(Current-Tab)"

    Show-Tab 0
    Assert "Cột bật thêm mặc định tắt" ((Columns) -eq 4 -and -not (Has-Session)) "$(Columns) cột"
    Command 221
    Assert "Bật cột Card đồ họa" ((Columns) -eq 5) "$(Columns) cột"
    Command 220
    $isStarted = Wait-For 10 { Has-Session }
    Assert "Bật cột Mạng" ((Columns) -eq 6 -and $isStarted) "$(Columns) cột, phiên đọc mạng đang chạy: $isStarted"
    Command 220; Command 221
    $isStopped = Wait-For 10 { -not (Has-Session) }
    Assert "Tắt cột Mạng thì dừng phiên" ((Columns) -eq 4 -and $isStopped) "$(Columns) cột"
    Command 220
    $null = Wait-For 10 { Has-Session }
    Close-Own
    Assert "Đóng app thì không sót phiên" (-not (Has-Session)) "còn phiên: $(Has-Session)"
    Open-Own
    $isBack = Wait-For 10 { Has-Session }
    Assert "Nhớ cột Mạng" ((Columns) -eq 5 -and $isBack) "$(Columns) cột"
    $app.Kill(); $app.WaitForExit()
    $isLeft = Has-Session
    Set-ItemProperty $settings -Name CotMang -Value 0
    Open-Own
    $isCleaned = Wait-For 10 { -not (Has-Session) }
    Assert "App bị tắt ngang thì lần mở sau dọn phiên" ($isLeft -and $isCleaned) "sót sau khi tắt ngang: $isLeft, đã dọn: $isCleaned"
    Close-Own
} finally {
    if ($app -and -not $app.HasExited) { $app.Kill() }
    logman stop QCTaskManager-Mang -ets *> $null
    Remove-ItemProperty $run -Name QcMauTab
    Remove-ItemProperty $approved -Name QcMauTab
    if (Test-Path $settings) { Remove-Item $settings -Recurse }
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
exit 0
