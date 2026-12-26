# Thử tab Vì sao chậm với app chiếm CPU và app treo do script này tự mở. Chỉ dùng trên máy ảo GitHub.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe")
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Slow {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr w, uint command);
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
$app = $null
function Open-Own {
    $script:app = Start-Process $path -PassThru
    $null = $app.Handle
    $null = Wait-For 10 { $app.Refresh(); $app.MainWindowHandle -ne $none }
    $script:window = $app.MainWindowHandle
    Start-Sleep -Seconds 2
}
function Close-Own { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(10000)) { throw "App không thoát" } }
function Item($Id) { [Slow]::GetDlgItem($window, $Id) }
function Command($Id) { $null = [Slow]::SendMessage($window, 0x111, [IntPtr]$Id, $none) } # WM_COMMAND
function Show-Tab($Index) { $null = [Slow]::SendMessage((Item 104), 0x1330, [IntPtr]$Index, $none) } # TCM_SETCURFOCUS
function Current-Tab { [int][Slow]::SendMessage((Item 104), 0x130B, $none, $none) } # TCM_GETCURSEL
function Status { [Slow]::Text((Item 103)) }
# Chữ của các ô đang hiện trong tab Vì sao chậm.
function Page {
    $child = [Slow]::GetWindow((Item 112), 5) # GW_CHILD
    $texts = while ($child -ne $none) {
        if ([Slow]::IsWindowVisible($child)) { [Slow]::Text($child) }
        $child = [Slow]::GetWindow($child, 2) # GW_HWNDNEXT
    }
    $texts -join " | " -replace "\n", " / "
}

if (Test-Path $settings) { Remove-Item $settings -Recurse }
$busy = $null; $hung = $null
try {
    Open-Own
    Show-Tab 6
    Assert "Vừa mở thì chưa kết luận" ((Page) -like "Đang đo*") (Page)
    $busy = Start-Process cmd -ArgumentList '/c "for /L %i in (1,0,2) do @rem"' -PassThru -WindowStyle Hidden
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $isFound = Wait-For 30 { (Page) -like "*(!) cmd đang chiếm nhiều CPU*" }
    $seconds = [math]::Round($watch.Elapsed.TotalSeconds, 1)
    Assert "Thấy app chiếm CPU sau khoảng 10 giây" ($isFound -and $seconds -ge 8 -and $seconds -le 20) "$seconds giây, $(Page)"
    Assert "Đọc được đủ số" ((Page) -notlike "*Không đọc được*") (Page)
    foreach ($tab in 5, 1, 0) {
        Show-Tab $tab; Start-Sleep -Seconds 4
        Assert "Dòng cuối ở tab $tab có kết luận" ((Status) -like "(!)*") "'$(Status)'"
    }
    Show-Tab 5; Start-Sleep -Seconds 1; Command 103
    Assert "Bấm dòng cuối thì mở tab Vì sao chậm" ((Current-Tab) -eq 6) "tab $(Current-Tab)"

    # Nút Xem tiến trình của đúng kết luận về cmd.
    $titles = @((Page) -split " \| " | Where-Object { $_ -like "(!)*" })
    $index = 0..3 | Where-Object { $titles[$_] -like "*cmd đang chiếm*" } | Select-Object -First 1
    $null = [Slow]::SendMessage((Item 112), 0x111, [IntPtr](1 + $index), $none)
    $isSelected = Wait-For 5 { [int][Slow]::SendMessage((Item 101), 0x100C, [IntPtr](-1), [IntPtr]2) -ge 0 } # LVM_GETNEXTITEM, LVNI_SELECTED
    Start-Sleep -Seconds 1
    Assert "Xem tiến trình: sang tab Tiến trình và chọn app" ($isSelected -and (Current-Tab) -eq 0 -and [Slow]::IsWindowEnabled((Item 105))) "tab $(Current-Tab), nút '$([Slow]::Text((Item 105)))'"
    Command 105
    $isClosed = Wait-For 10 { $busy.HasExited -or [Slow]::Text((Item 103)) -like "*không có cửa sổ*" }
    Write-Host "Sau khi bấm Đóng app: đã đóng $($busy.HasExited), '$(Status)'"
} finally {
    if ($busy -and -not $busy.HasExited) { $busy.Kill() }
    if ($app -and -not $app.HasExited) { $app.Kill() }
}
try {
    # Mở lại, để hộp thoại hỏi buộc đóng ở trên không còn ảnh hưởng.
    Start-Sleep -Seconds 2
    Open-Own
    Show-Tab 6
    # Sleep của Windows: Start-Sleep vẫn trả lời thông điệp nên cửa sổ không bị coi là treo.
    $code = @'
$native = Add-Type -PassThru -Name Native -MemberDefinition '[DllImport("kernel32.dll")] public static extern void Sleep(int ms);'
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object Windows.Forms.Form
$form.Text = "Treo"
$form.Show()
[Windows.Forms.Application]::DoEvents()
$native::Sleep(90000)
'@
    $hung = Start-Process powershell -ArgumentList "-NoProfile", "-EncodedCommand", ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))) -PassThru
    $isFound = Wait-For 40 { (Page) -like "*(!) powershell*không phản hồi*" }
    Assert "Thấy app bị treo" $isFound (Page)
    $hung.Kill()
    $isGone = Wait-For 20 { (Page) -notlike "*không phản hồi*" }
    Assert "App treo đã đóng thì kết luận tắt" $isGone (Page)
    Command 213
    Assert "Tạm dừng thì không kết luận" (Wait-For 5 { (Page) -like "Đang tạm dừng*" }) (Page)
    Close-Own
    Assert "Bấm X thì thoát hẳn" ($app.ExitCode -eq 0) "mã thoát $($app.ExitCode)"
} finally {
    if ($hung -and -not $hung.HasExited) { $hung.Kill() }
    if ($app -and -not $app.HasExited) { $app.Kill() }
    if (Test-Path $settings) { Remove-Item $settings -Recurse }
}
if ($failures.Count) { throw "Không đạt: $($failures -join '; ')" }
