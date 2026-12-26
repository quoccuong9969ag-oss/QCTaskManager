# Thử đóng app, buộc đóng và chạy lệnh qua nút bấm thật. Chỉ dùng trên máy ảo GitHub.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe")
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Act {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string name, string title);
    public static string Text(IntPtr w) { var b = new StringBuilder(500); SendMessage(w, 0xD, (IntPtr)500, b); return b.ToString(); }
    public static IntPtr Dialog(uint owner) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, "#32770", null)) != IntPtr.Zero;) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            if (pid == owner && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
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
        Start-Sleep -Milliseconds 100
    }
    $false
}
$none = [IntPtr]::Zero
$notepad = Start-Process notepad -PassThru
$ping = Start-Process ping -ArgumentList "-n 600 127.0.0.1" -WindowStyle Hidden -PassThru
$file = Join-Path $env:TEMP "qctm-lenh.txt"
Remove-Item $file -ErrorAction SilentlyContinue
$app = Start-Process (Resolve-Path $Exe).Path -PassThru
try {
    $null = $app.Handle
    Start-Sleep -Seconds 3
    $app.Refresh(); $notepad.Refresh()
    $window = $app.MainWindowHandle
    $list = [Act]::GetDlgItem($window, 101)
    $search = [Act]::GetDlgItem($window, 102)
    $status = [Act]::GetDlgItem($window, 103)
    $button = [Act]::GetDlgItem($window, 105)
    # Lọc theo tên rồi bấm phím mũi tên tới khi nút đổi trạng thái hoặc có câu giải thích.
    function Select-App($Name) {
        $null = [Act]::SendMessage($search, 0xC, $none, "")
        $null = [Act]::SendMessage($search, 0xC, $none, $Name)
        $null = [Act]::SendMessage($list, 0x100, [IntPtr]0x24, $none) # Home
        $null = [Act]::SendMessage($list, 0x100, [IntPtr]0x28, $none) # Mũi tên xuống
        Start-Sleep -Milliseconds 300
        "nút '$([Act]::Text($button))' $(if ([Act]::IsWindowEnabled($button)) { 'bật' } else { 'tắt' }), '$([Act]::Text($status))'"
    }
    function Click-Close { $null = [Act]::PostMessage($window, 0x111, [IntPtr]105, $none) }
    function Wait-Dialog($Seconds) {
        $null = Wait-For $Seconds { [Act]::Dialog($app.Id) -ne $none }
        [Act]::Dialog($app.Id)
    }
    function Answer($Dialog, $Id) {
        $null = [Act]::PostMessage($Dialog, 0x466, [IntPtr]$Id, $none) # TDM_CLICK_BUTTON
        Wait-For 5 { [Act]::Dialog($app.Id) -eq $none }
    }
    $enabled = { [Act]::IsWindowEnabled($button) }

    Assert "Chưa chọn gì thì nút tắt" (-not (& $enabled)) "nút '$([Act]::Text($button))'"
    foreach ($name in "csrss", "svchost", "qctaskmanager") {
        $state = Select-App $name
        Click-Close; Start-Sleep -Milliseconds 300
        Assert "Khóa $name" (-not (& $enabled) -and [Act]::Dialog($app.Id) -eq $none -and -not $app.HasExited) $state
    }

    # Notepad có chữ chưa lưu: phải được hỏi lưu, không bị coi là treo.
    $edit = [Act]::FindWindowEx($notepad.MainWindowHandle, $none, "Edit", $null)
    $null = [Act]::SendMessage($edit, 0xC2, [IntPtr]1, "chưa lưu") # EM_REPLACESEL
    $state = Select-App "notepad"
    Assert "Chọn Notepad thì nút bật" (& $enabled) $state
    Click-Close
    $dialog = Wait-Dialog 10
    Assert "Notepad chưa lưu: báo đang chờ" ($dialog -ne $none -and -not $notepad.HasExited) "$([Act]::Text($dialog))"
    Assert "Notepad đang hỏi lưu" ([Act]::Dialog($notepad.Id) -ne $none) "$([Act]::Text([Act]::Dialog($notepad.Id)))"
    $null = Answer $dialog 2
    $null = [Act]::PostMessage([Act]::Dialog($notepad.Id), 0x466, [IntPtr]7, $none) # Không lưu
    Assert "Trả lời xong thì Notepad đóng" ($notepad.WaitForExit(5000)) "Notepad đã đóng: $($notepad.HasExited)"

    $notepad = Start-Process notepad -PassThru
    Start-Sleep -Seconds 2
    $state = Select-App "notepad"
    Click-Close
    Assert "Notepad trống thì đóng ngay" ($notepad.WaitForExit(4000)) $state
    $null = Wait-For 3 { [Act]::Text($status) -like "Đã đóng*" }
    Assert "Có câu báo đã đóng" ([Act]::Text($status) -like "Đã đóng*") "'$([Act]::Text($status))'"

    # App không có cửa sổ: mời buộc đóng, nút mặc định là Hủy.
    $state = Select-App "ping"
    Click-Close
    $dialog = Wait-Dialog 10
    Assert "App chạy nền: hỏi trước khi buộc đóng" ($dialog -ne $none -and -not $ping.HasExited) $state
    $null = [Act]::PostMessage($dialog, 0x100, [IntPtr]0xD, $none) # Enter
    $isClosed = Wait-For 3 { [Act]::Dialog($app.Id) -eq $none }
    if (-not $isClosed) { $null = Answer $dialog 2 }
    Start-Sleep -Milliseconds 500
    Assert "Enter hoặc Hủy thì không đóng" (-not $ping.HasExited) "Enter đóng hộp thoại: $isClosed"
    Click-Close
    $null = Answer (Wait-Dialog 10) 100
    Assert "Buộc đóng" ($ping.WaitForExit(5000)) "ping đã đóng: $($ping.HasExited)"

    $null = [Act]::PostMessage($window, 0x111, [IntPtr]206, $none)
    $dialog = Wait-Dialog 5
    $null = [Act]::SendMessage([Act]::GetDlgItem($dialog, 301), 0xC, $none, "cmd /c echo a>%TEMP%\qctm-lenh.txt")
    $null = [Act]::PostMessage($dialog, 0x111, [IntPtr]1, $none)
    Assert "Chạy tác vụ mới" (Wait-For 10 { Test-Path $file }) "'$([Act]::Text($dialog))'"
    $null = Wait-For 3 { [Act]::Dialog($app.Id) -eq $none }

    $null = $app.CloseMainWindow()
    Assert "Bấm X thì thoát hẳn" ($app.WaitForExit(5000) -and $app.ExitCode -eq 0) "mã thoát $($app.ExitCode)"
} finally {
    $app, $notepad, $ping | Where-Object { -not $_.HasExited } | ForEach-Object { $_.Kill() }
    Remove-Item $file -ErrorAction SilentlyContinue
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
