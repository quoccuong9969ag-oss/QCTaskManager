# Để app mở lâu, lần lượt qua từng tab: RAM, handle, GDI và luồng không được tăng dần. Chỉ dùng trên máy ảo GitHub.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe", [int]$Rounds = 5, [int]$TabMinutes = 3)
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class OpenLong {
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint kind);
}
"@
$none = [IntPtr]::Zero
$app = Start-Process (Resolve-Path $Exe).Path -PassThru
$null = $app.Handle
$failures = New-Object Collections.ArrayList
try {
    Start-Sleep -Seconds 5
    $app.Refresh()
    $window = $app.MainWindowHandle
    $samples = foreach ($round in 1..$Rounds) {
        foreach ($tab in 0..7) {
            $null = [OpenLong]::SendMessage([OpenLong]::GetDlgItem($window, 104), 0x1330, [IntPtr]$tab, $none) # TCM_SETCURFOCUS
            Start-Sleep -Seconds ($TabMinutes * 60)
            $app.Refresh()
            if ($app.HasExited) { throw "App tự đóng ở vòng $round, tab $tab" }
            $sample = [pscustomobject]@{
                Round = $round; Tab = $tab; Handles = $app.HandleCount; Threads = $app.Threads.Count
                Gdi = [OpenLong]::GetGuiResources($app.Handle, 0); User = [OpenLong]::GetGuiResources($app.Handle, 1)
                Ram = [math]::Round($app.PrivateMemorySize64 / 1MB, 2)
            }
            Write-Host "Vòng $round tab ${tab}: RAM cấp phát $($sample.Ram) MB, handle $($sample.Handles), luồng $($sample.Threads), GDI $($sample.Gdi), USER $($sample.User)"
            $sample
        }
    }
    # So cùng một tab: vòng 2, khi mọi tab đã được tạo, với vòng cuối.
    foreach ($tab in 0..7) {
        $first, $last = foreach ($round in 2, $Rounds) { $samples | Where-Object { $_.Round -eq $round -and $_.Tab -eq $tab } }
        $isStable = $last.Ram -le $first.Ram + 1 -and $last.Handles -le $first.Handles + 10 -and $last.Threads -le $first.Threads + 2 -and $last.Gdi -le $first.Gdi + 3 -and $last.User -le $first.User + 3
        Write-Host "$(if ($isStable) { 'ĐẠT' } else { 'LỖI' })  Tab ${tab}: RAM $($first.Ram) thành $($last.Ram) MB, handle $($first.Handles) thành $($last.Handles), GDI $($first.Gdi) thành $($last.Gdi)"
        if (-not $isStable) { $null = $failures.Add("tab $tab") }
    }
} finally {
    if (-not $app.HasExited) { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(10000)) { $app.Kill(); $null = $failures.Add("App không thoát") } }
}
if ($failures.Count) { throw "Tăng dần ở: $($failures -join ', ')" }
