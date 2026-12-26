# Thử tab Tiến trình bằng cách bấm thật vào cửa sổ. Chỉ dùng trên máy ảo GitHub.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe")
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Ui {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, string b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, System.Text.StringBuilder b);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int command);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr w, IntPtr area, IntPtr region, uint flags);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint kind);
}
"@
$failures = New-Object Collections.ArrayList
function Assert($Name, $Pass, $Detail) {
    Write-Host "$(if ($Pass) { 'ĐẠT' } else { 'LỖI' })  $Name`: $Detail"
    if (-not $Pass) { $null = $failures.Add($Name) }
}
$none = [IntPtr]::Zero
$path = (Resolve-Path $Exe).Path
$helpers = @()
$app = Start-Process $path -PassThru
try {
    $null = $app.Handle
    Start-Sleep -Seconds 1
    $app.Refresh()
    Assert "Mở lên là cửa sổ đang dùng" ([Ui]::GetForegroundWindow() -eq $app.MainWindowHandle) "$($app.MainWindowTitle)"
    # Thêm 200 tiến trình của chính bài thử để danh sách dài như máy đang nhiều việc.
    $helpers = @(foreach ($index in 1..200) { Start-Process ping -ArgumentList "-n 600 127.0.0.1" -WindowStyle Hidden -PassThru })
    Start-Sleep -Seconds 4
    $app.Refresh()
    $window = $app.MainWindowHandle
    $list = [Ui]::GetDlgItem($window, 101)
    $search = [Ui]::GetDlgItem($window, 102)
    function Count { [int][Ui]::SendMessage($list, 0x1004, $none, $none) } # LVM_GETITEMCOUNT
    function Command($Id) { $null = [Ui]::SendMessage($window, 0x111, [IntPtr]$Id, $none) } # WM_COMMAND
    function Find-Text($Text) { $null = [Ui]::SendMessage($search, 0xC, $none, $Text) } # WM_SETTEXT

    $closed = Count
    Assert "Có danh sách" ($closed -gt 20) "$closed dòng"
    Command 204
    $open = Count
    Assert "Mở rộng tất cả" ($open -ge $closed + 200) "$closed thành $open dòng"

    function Measure-Slowest($Times, $Action, $Pause = 0) {
        $worst = 0
        foreach ($index in 1..$Times) {
            if ($Pause) { Start-Sleep -Milliseconds $Pause }
            $watch = [Diagnostics.Stopwatch]::StartNew()
            & $Action $index
            $null = [Ui]::RedrawWindow($list, $none, $none, 0x101) # RDW_INVALIDATE | RDW_UPDATENOW
            $worst = [math]::Max($worst, $watch.Elapsed.TotalMilliseconds)
            if ($watch.Elapsed.TotalMilliseconds -ge 50) { Write-Host "  Khựng $([math]::Round($watch.Elapsed.TotalMilliseconds)) ms ở lần $index, $([math]::Round(((Get-Date) - $app.StartTime).TotalSeconds, 2)) giây sau khi mở app" }
        }
        [math]::Round($worst, 1)
    }
    $scroll = Measure-Slowest 100 { param($index) $null = [Ui]::SendMessage($list, 0x1014, $none, [IntPtr]$(if ($index % 20 -lt 10) { 69 } else { -69 })) } # LVM_SCROLL
    Assert "Cuộn $open dòng, lần chậm nhất dưới 50 ms" ($scroll -lt 50) "$scroll ms"
    $header = [Ui]::SendMessage($list, 0x101F, $none, $none) # LVM_GETHEADER
    $width = [int][Ui]::SendMessage($list, 0x101D, $none, $none) # LVM_GETCOLUMNWIDTH
    $point = [IntPtr]((8 -shl 16) -bor ($width + 30))
    # Kéo dài khoảng 8 giây, để gặp cả các nhịp chẩn đoán.
    $sort = Measure-Slowest 160 { $null = [Ui]::SendMessage($header, 0x201, [IntPtr]1, $point); $null = [Ui]::SendMessage($header, 0x202, $none, $point) } 50 # Bấm cột CPU
    Assert "Sắp xếp, lần chậm nhất dưới 50 ms" ($sort -lt 50) "$sort ms"

    Command 205
    Find-Text "ping"
    $found = Count
    Assert "Tìm 'ping'" ($found -ge 2 -and $found -lt 10) "$found dòng"
    Find-Text "khong-co-app-nay"
    Assert "Tìm tên không có" ((Count) -eq 0) "$(Count) dòng"
    Find-Text ""
    Assert "Xoá ô tìm" ((Count) -gt 20) "$(Count) dòng"

    $second = Start-Process $path -PassThru
    Assert "Mở lần hai thì dùng cửa sổ đang có" ($second.WaitForExit(5000) -and $second.ExitCode -eq 0) "mã thoát $($second.ExitCode)"

    # Tốc độ nhanh nhất, vừa chạy vừa thu nhỏ, mở lại, mở rộng và thu gọn.
    Command 210
    function Read-Use {
        $app.Refresh()
        $memory = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($app.Id)"
        [pscustomobject]@{ Handles = $app.HandleCount; Threads = $app.Threads.Count; Gdi = [Ui]::GetGuiResources($app.Handle, 0); User = [Ui]::GetGuiResources($app.Handle, 1); Ram = [math]::Round($memory.WorkingSetPrivate / 1MB, 2) }
    }
    function Use-App($Times) {
        foreach ($index in 1..$Times) {
            $null = [Ui]::ShowWindow($window, 6); Start-Sleep -Milliseconds 150
            $null = [Ui]::ShowWindow($window, 9); Command 204; Start-Sleep -Milliseconds 300
            Command 205; Command 203; Start-Sleep -Milliseconds 150
        }
    }
    Use-App 20
    $before = Read-Use
    Use-App 60
    $after = Read-Use
    Write-Host "Trước: $before"; Write-Host "Sau:   $after"
    Assert "Handle không tăng dần" ($after.Handles -le $before.Handles + 10) "$($before.Handles) thành $($after.Handles)"
    Assert "Luồng không tăng dần" ($after.Threads -le $before.Threads + 2) "$($before.Threads) thành $($after.Threads)"
    Assert "GDI và USER không tăng dần" ($after.Gdi -le $before.Gdi + 3 -and $after.User -le $before.User + 3) "GDI $($before.Gdi) thành $($after.Gdi), USER $($before.User) thành $($after.User)"
    Assert "RAM không tăng dần" ($after.Ram -le $before.Ram + 1) "$($before.Ram) thành $($after.Ram) MB"

    # Đổi tab 100 lần: không sót bộ đếm, luồng hay đối tượng vẽ.
    $tab = [Ui]::GetDlgItem($window, 104)
    function Show-Tab($Index) { $null = [Ui]::SendMessage($tab, 0x1330, [IntPtr]$Index, $none) } # TCM_SETCURFOCUS
    function Use-Tabs($Times) { foreach ($index in 1..$Times) { Show-Tab ($index % 8); Start-Sleep -Milliseconds 120 }; Show-Tab 0; Start-Sleep -Seconds 1 }
    # RAM lên xuống khoảng 1 MB theo từng nhịp đọc, nên mỗi lượt lấy số thấp nhất và xem nó có tăng qua các lượt.
    $rounds = @(foreach ($round in 0..3) {
        Use-Tabs 100
        $reads = @(foreach ($index in 1..4) { Read-Use; Start-Sleep -Milliseconds 400 })
        $use = $reads[-1]; $use.Ram = ($reads | Measure-Object Ram -Minimum).Minimum
        $use
    })
    $before, $after = $rounds[0], $rounds[-1]
    $rounds | ForEach-Object { Write-Host "Sau mỗi 100 lần đổi tab: $_" }
    Assert "Đổi tab thêm 300 lần không sót gì" ($after.Handles -le $before.Handles + 10 -and $after.Threads -le $before.Threads + 2 -and $after.Gdi -le $before.Gdi + 3 -and $after.User -le $before.User + 3 -and $after.Ram -le $before.Ram + 1) "handle $($before.Handles) thành $($after.Handles), RAM $(($rounds.Ram) -join ', ') MB"
    $slowest = Measure-Slowest 12 { param($index) Show-Tab ($index % 8) }
    Assert "Đổi tab, lần chậm nhất dưới 50 ms" ($slowest -lt 50) "$slowest ms"
    Command 211

    Show-Tab 1; Start-Sleep -Seconds 4
    $pane = [Ui]::GetDlgItem($window, 106)
    function Read-Pane { $text = New-Object Text.StringBuilder 2000; $null = [Ui]::SendMessage($pane, 0xD, [IntPtr]2000, $text); $text.ToString() }
    $text = Read-Pane
    Assert "Tab Hiệu năng có số CPU" ($text -match "^CPU \d+%.*Mức dùng: \d+%; Tốc độ: [\d,]+ GHz" -and $text -notmatch "Không đọc được") $text
    $null = [Ui]::SendMessage($pane, 0x100, [IntPtr]0x28, $none); Start-Sleep -Seconds 2
    $text = Read-Pane
    Assert "Mục RAM có đủ số" ($text -match "^RAM .*Bộ nhớ đệm: [\d,]+ GB" -and $text -notmatch "Không đọc được") $text
    $null = [Ui]::SendMessage($pane, 0x100, [IntPtr]0x28, $none); Start-Sleep -Seconds 2
    $text = Read-Pane
    Assert "Mục ổ đĩa có đủ số" ($text -match "^Ổ đĩa 0 .*Tốc độ ghi: " -and $text -notmatch "Tốc độ ghi: Không") $text

    Show-Tab 4; Start-Sleep -Seconds 2
    $details = [Ui]::GetDlgItem($window, 107)
    function Count-Details { [int][Ui]::SendMessage($details, 0x1004, $none, $none) }
    Assert "Tab Chi tiết: mỗi tiến trình một dòng" ((Count-Details) -ge 250) "$(Count-Details) dòng"
    Find-Text "ping"
    Assert "Tìm trong tab Chi tiết" ((Count-Details) -ge 200 -and (Count-Details) -lt 210) "$(Count-Details) dòng"
    Find-Text ""
    Show-Tab 0; Start-Sleep -Seconds 1

    # Tiến trình thoát thì phải mất khỏi danh sách.
    Command 204; $many = Count
    $helpers | ForEach-Object { $_.Kill() }; $helpers = @()
    Start-Sleep -Seconds 2
    Assert "App đã đóng mất khỏi danh sách" ((Count) -le $many - 190) "$many thành $(Count) dòng"

    $watch = [Diagnostics.Stopwatch]::StartNew()
    $null = $app.CloseMainWindow()
    Assert "Bấm X thì thoát hẳn" ($app.WaitForExit(5000) -and $app.ExitCode -eq 0) "$($watch.ElapsedMilliseconds) ms"
} finally {
    $helpers | Where-Object { -not $_.HasExited } | ForEach-Object { $_.Kill() }
    if (-not $app.HasExited) { $app.Kill() }
}
if ($failures.Count) { throw "$($failures.Count) mục lỗi: $($failures -join '; ')" }
