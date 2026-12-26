# Thử tab Tăng tốc: bật, hoàn tác, bị nơi khác đổi, chính sách khác, gỡ app. Đổi cài đặt thật của máy ảo.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe")
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Boost {
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Animation { public uint Size; public int On; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr w, uint command);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr w, IntPtr area, IntPtr region, uint flags);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int width, int height, bool draw);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint action, uint size, ref int value, uint save);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint action, uint size, ref Animation value, uint save);
    public static int Client() { int on = -1; SystemParametersInfoW(0x1042, 0, ref on, 0); return on; }
    public static int Window() { var a = new Animation { Size = 8 }; SystemParametersInfoW(0x48, 8, ref a, 0); return a.On == 0 ? 0 : 1; }
    public static string Text(IntPtr w) { var b = new StringBuilder(2000); SendMessage(w, 0xD, (IntPtr)2000, b); return b.ToString(); }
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
$pause = "HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate"
$theme = "HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
function Paused { [Microsoft.Win32.Registry]::GetValue($pause, "PauseQualityUpdatesStartTime", $null) }
function Transparent { [Microsoft.Win32.Registry]::GetValue($theme, "EnableTransparency", $null) }
function Scheme { [regex]::Match((powercfg /getactivescheme), "[0-9a-f-]{36}").Value }
function Has($Key) { Test-Path "Registry::$Key" }
function Snapshot { "nguồn $(Scheme), hiệu ứng $([Boost]::Client())/$([Boost]::Window())/$(Transparent), cập nhật '$(Paused)' khóa $(Has $pause)" }
function Memories { "$(Has 'HKEY_LOCAL_MACHINE\SOFTWARE\QCTaskManager\HoanTac')/$(Has 'HKEY_CURRENT_USER\Software\QCTaskManager\HoanTac')" }
function Run-Own($Arguments) { $process = Start-Process $path -ArgumentList $Arguments -PassThru -Wait; $process.ExitCode }
function Item($Id) { [Boost]::GetDlgItem($window, $Id) }
function Show-Tab($Index) { $null = [Boost]::SendMessage((Item 104), 0x1330, [IntPtr]$Index, $none) } # TCM_SETCURFOCUS
function Page($Id = 113) {
    $child = [Boost]::GetWindow((Item $Id), 5) # GW_CHILD
    $texts = while ($child -ne $none) {
        if ([Boost]::IsWindowVisible($child)) { [Boost]::Text($child) }
        $child = [Boost]::GetWindow($child, 2) # GW_HWNDNEXT
    }
    $texts -join " | " -replace "\n", " / "
}
# Nút của tab: 1, 4, 7, 10, 13 là bật; 11 là 35 ngày; 3, 6, 9, 12, 15 là hoàn tác; 100 là hoàn tác tất cả.
function Press($Id, $Tab = 113) { $null = [Boost]::PostMessage((Item $Tab), 0x111, [IntPtr]$Id, $none) }
function Enabled($Id) { [Boost]::IsWindowEnabled([Boost]::GetDlgItem((Item 113), $Id)) }
function Answer($Agree) {
    $found = Wait-For 5 { [Boost]::FindWindow("#32770", "QCTaskManager") -ne $none }
    Start-Sleep -Milliseconds 300
    $null = [Boost]::PostMessage([Boost]::FindWindow("#32770", "QCTaskManager"), 0x466, [IntPtr]$(if ($Agree) { 100 } else { 2 }), $none) # TDM_CLICK_BUTTON
    $null = Wait-For 5 { [Boost]::FindWindow("#32770", "QCTaskManager") -eq $none }
    $found
}
# Chụp đúng phần tab đang hiện trên màn hình. PrintWindow vẽ lại từ đầu nên không thấy được hình vẽ sót.
function Screen {
    $r = New-Object Boost+Rect
    $null = [Boost]::GetWindowRect((Item 113), [ref]$r)
    $image = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $canvas.CopyFromScreen($r.Left, $r.Top, 0, 0, $image.Size)
    $stream = New-Object IO.MemoryStream
    $image.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    [Convert]::ToBase64String($stream.ToArray())
}
# Hình ngay sau khi cuộn phải giống hệt hình sau khi vẽ lại hết.
function Assert-Clean($Name) {
    Start-Sleep -Milliseconds 600
    $now = Screen
    $null = [Boost]::RedrawWindow((Item 113), $none, $none, 0x185) # INVALIDATE, ERASE, ALLCHILDREN, UPDATENOW
    Start-Sleep -Milliseconds 600
    $clean = Screen
    Assert "Không sót hình cũ: $Name" ($now -eq $clean) "khác lần trước: $($clean -ne $script:shown)"
    if ($now -ne $clean) { Write-Host "ANH sot $now" }
    $script:shown = $clean
}
# Ảnh thu nhỏ bằng chữ trong nhật ký, để xem được mà không phải tải file.
function Picture($Name) {
    $r = New-Object Boost+Rect
    $null = [Boost]::GetWindowRect($window, [ref]$r)
    $image = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $dc = $canvas.GetHdc(); $null = [Boost]::PrintWindow($window, $dc, 2); $canvas.ReleaseHdc($dc)
    $stream = New-Object IO.MemoryStream
    $image.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    Write-Host "ANH $Name $([Convert]::ToBase64String($stream.ToArray()))"
}

# Máy ảo có thể đã tắt sẵn hiệu ứng, nên đưa về mức của máy thường trước.
$null = powercfg /setactive 381b4222-f694-41f0-9685-ff5bb260df2e
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Prepare {
    [StructLayout(LayoutKind.Sequential)] public struct Animation { public uint Size; public int On; }
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint action, uint size, IntPtr value, uint save);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint action, uint size, ref Animation value, uint save);
    public static void Run() { SystemParametersInfoW(0x1043, 0, (IntPtr)1, 3); var a = new Animation { Size = 8, On = 1 }; SystemParametersInfoW(0x49, 8, ref a, 3); }
}
"@
[Prepare]::Run()
[Microsoft.Win32.Registry]::SetValue($theme, "EnableTransparency", 1)
$before = Snapshot
Write-Host "Trước: $before"
$null = [Windows.UI.ViewManagement.UISettings, Windows.UI.ViewManagement, ContentType = WindowsRuntime]
function Advanced { (New-Object Windows.UI.ViewManagement.UISettings).AdvancedEffectsEnabled }
Write-Host "AdvancedEffectsEnabled khi bật trong suốt: $(Advanced)"

$app = Start-Process $path -PassThru
try {
    $null = Wait-For 10 { $app.Refresh(); $app.MainWindowHandle -ne $none }
    $window = $app.MainWindowHandle
    $null = [Boost]::MoveWindow($window, 0, 0, 900, 900, $true)
    Start-Sleep 2
    Show-Tab 7
    $page = Page
    Write-Host $page
    $running = (Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard -ClassName Win32_DeviceGuard).SecurityServicesRunning -contains 2
    Assert "Bảo vệ nhân khớp với WMI" (($page -like "*Đang tắt sẵn.*") -ne $running) "WMI báo đang chạy: $running"
    Assert "Game Bar khớp với danh sách app" (($page -like "*Máy này không có.*") -eq (-not (Get-AppxPackage -AllUsers Microsoft.XboxGamingOverlay))) ""
    Assert "Mở tab không đổi gì" ((Snapshot) -eq $before -and -not (Enabled 100)) (Snapshot)

    Write-Host "--- Cuộn"
    $shown = ""
    $null = [Boost]::SetWindowPos($window, [IntPtr](-1), 0, 0, 900, 480, 0x40) # HWND_TOPMOST
    Assert-Clean "cửa sổ thấp"
    foreach ($step in 1..3) { $null = [Boost]::SendMessage((Item 113), 0x115, [IntPtr]1, $none) } # WM_VSCROLL, SB_LINEDOWN
    Assert-Clean "cuộn xuống từng dòng"
    foreach ($place in 20, 90, 60, 170) { $null = [Boost]::SendMessage((Item 113), 0x115, [IntPtr](5 + $place * 65536), $none) } # SB_THUMBTRACK
    Assert-Clean "kéo thanh cuộn"
    foreach ($step in 1..2) { $null = [Boost]::SendMessage((Item 113), 0x20A, [IntPtr](120 * 65536), $none) } # WM_MOUSEWHEEL
    Assert-Clean "lăn chuột lên"
    $null = [Boost]::MoveWindow($window, 0, 0, 560, 480, $true)
    Assert-Clean "thu hẹp khi đang cuộn"
    $null = [Boost]::MoveWindow($window, 0, 0, 900, 900, $true)
    Assert-Clean "mở rộng lại"

    Write-Host "--- Nguồn điện"
    Press 1
    Assert "Bật" (Wait-For 10 { (Scheme) -eq "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" -and (Enabled 3) }) (Scheme)
    Press 3
    Assert "Hoàn tác" (Wait-For 10 { (Snapshot) -eq $before -and -not (Enabled 3) }) (Snapshot)

    Write-Host "--- Hiệu ứng"
    Press 4
    Assert "Bật" (Wait-For 10 { [Boost]::Client() -eq 0 -and [Boost]::Window() -eq 0 -and (Transparent) -eq 0 -and (Enabled 6) }) (Snapshot)
    Write-Host "AdvancedEffectsEnabled khi tắt trong suốt: $(Advanced)"
    Press 6
    Assert "Hoàn tác" (Wait-For 10 { (Snapshot) -eq $before -and -not (Enabled 6) }) (Snapshot)
    Assert "Không để lại phần ghi nhớ" ((Memories) -eq "False/False") (Memories)

    Write-Host "--- Bị nơi khác đổi"
    Press 4
    $null = Wait-For 10 { Enabled 6 }
    [Microsoft.Win32.Registry]::SetValue($theme, "EnableTransparency", 7)
    Show-Tab 0; Show-Tab 7
    Assert "Nhận ra" ((Page) -like "*Đã bị nơi khác đổi*") ""
    Press 6
    $isAsked = Answer $false
    Start-Sleep 1
    Assert "Chọn để nguyên thì không đổi" ($isAsked -and (Transparent) -eq 7) (Snapshot)
    Press 6
    $null = Answer $true
    Assert "Vẫn trả về được" (Wait-For 10 { (Snapshot) -eq $before }) (Snapshot)

    Write-Host "--- Tạm dừng cập nhật"
    Press 10
    $isAsked = Answer $false
    Start-Sleep 1
    Assert "Bấm Hủy thì không đổi" ($isAsked -and (Snapshot) -eq $before) (Snapshot)
    Press 10
    $null = Answer $true
    $wanted = (Get-Date).AddDays(-28).ToString("yyyy-MM-dd")
    Assert "Tạm dừng 7 ngày" (Wait-For 10 { (Paused) -eq $wanted -and (Enabled 12) }) (Paused)
    $kind = (Get-Item "Registry::$pause").GetValueKind("PauseQualityUpdatesStartTime")
    $end = (Get-Date).AddDays(7)
    Assert "Hiện ngày hết hạn" ((Page) -like "*tới ngày $($end.Day)/$($end.Month)/$($end.Year)*" -and $kind -eq "String") "$kind"
    Assert "Bấm được Hoàn tác tất cả" (Enabled 100) ""
    Start-Sleep 1 # Nút đổi màu dần
    Picture "dang-bat"
    $defender = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
    if (Test-Path $defender) {
        $update = Start-Process $defender -ArgumentList "-SignatureUpdate" -PassThru -WindowStyle Hidden
        if ($update.WaitForExit(60000)) { Write-Host "Cập nhật mẫu virus trong lúc tạm dừng: mã $($update.ExitCode)" } else { $update.Kill(); Write-Host "Cập nhật mẫu virus trong lúc tạm dừng: quá 60 giây" }
    }
    Show-Tab 6
    Assert "Tab Vì sao chậm nhắc" ((Page 112) -like "*giảm bảo mật*Tạm dừng Windows Update*Hoàn tác*") (Page 112)
    Press 5 112
    Assert "Hoàn tác từ tab Vì sao chậm" (Wait-For 10 { (Snapshot) -eq $before }) (Snapshot)
    Assert "Hết nhắc" (Wait-For 5 { (Page 112) -notlike "*giảm bảo mật*" }) ""
    Show-Tab 7

    Write-Host "--- Hoàn tác tất cả"
    Press 1; $null = Wait-For 10 { Enabled 3 }
    Press 4; $null = Wait-For 10 { Enabled 6 }
    Press 11; $null = Answer $true
    Assert "Tạm dừng 35 ngày" (Wait-For 10 { (Paused) -eq (Get-Date).ToString("yyyy-MM-dd") -and (Enabled 12) }) (Snapshot)
    Press 100
    Assert "Trở lại hết" (Wait-For 10 { (Snapshot) -eq $before -and -not (Enabled 100) }) (Snapshot)
    Assert "Không để lại phần ghi nhớ" ((Memories) -eq "False/False") (Memories)

    Write-Host "--- Hết hạn"
    $code = Run-Own "--tang-toc bat cap-nhat-7"
    [Microsoft.Win32.Registry]::SetValue($pause, "PauseQualityUpdatesStartTime", "2026-01-01")
    [Microsoft.Win32.Registry]::SetValue("HKEY_LOCAL_MACHINE\SOFTWARE\QCTaskManager\HoanTac", "TamDungCapNhat.Moi", "chu:2026-01-01")
    Show-Tab 0; Show-Tab 7
    Assert "Hiện ngày đã hết hạn" ($code -eq 0 -and (Page) -like "*hết hạn tạm dừng từ ngày 5/2/2026*" -and (Enabled 10) -and (Enabled 12)) ""
    $code = Run-Own "--tang-toc bat cap-nhat-7"
    $undone = Run-Own "--tang-toc tat cap-nhat"
    Assert "Tạm dừng lại rồi hoàn tác" ($code -eq 0 -and $undone -eq 0 -and (Snapshot) -eq $before) (Snapshot)

    Write-Host "--- Chính sách của nơi khác"
    [Microsoft.Win32.Registry]::SetValue($pause, "PauseQualityUpdatesStartTime", "2026-12-01")
    Show-Tab 0; Show-Tab 7
    $code = Run-Own "--tang-toc bat cap-nhat-7"
    Assert "Khóa mục, không ghi đè" ($code -eq 10 -and (Page) -like "*chính sách khác quản lý*" -and (Paused) -eq "2026-12-01") "mã $code, $(Paused)"
    Remove-ItemProperty "Registry::$pause" -Name PauseQualityUpdatesStartTime # Khóa này có sẵn, chỉ bỏ giá trị vừa ghi

    Write-Host "--- Mục máy này không có"
    $codes = (Run-Own "--tang-toc bat game"), (Run-Own "--tang-toc bat nhan"), (Run-Own "--tang-toc bat la"), (Run-Own "--tang-toc tat cap-nhat la")
    Assert "Không ghi gì" ("$codes" -eq "10 10 14 14" -and (Snapshot) -eq $before -and (Memories) -eq "False/False") "$codes"

    Write-Host "--- Gỡ app"
    $code = Run-Own "--thay bat"
    $null = Run-Own "--tang-toc bat cap-nhat-7"
    $isPaused = [bool](Paused)
    $removed = Run-Own "--thay hoan-tac-go"
    Assert "Hoàn tác rồi gỡ" ($code -eq 0 -and $isPaused -and $removed -eq 0 -and (Snapshot) -eq $before -and -not (Has "HKEY_LOCAL_MACHINE\SOFTWARE\QCTaskManager")) "mã $removed, $(Snapshot)"
} finally {
    $null = $app.CloseMainWindow()
    if (-not $app.WaitForExit(10000)) { $app.Kill(); $null = $failures.Add("App không thoát") }
}
$admx = "$env:windir\PolicyDefinitions\DeviceGuard.admx"
if (Test-Path $admx) { Select-String $admx -Pattern 'key="[^"]*"|valueName="Hypervisor[^"]*"' | ForEach-Object { $_.Line.Trim() } | Select-Object -Unique -First 12 }
if ($failures.Count) { throw "$($failures.Count) lỗi: $($failures -join '; ')" }
