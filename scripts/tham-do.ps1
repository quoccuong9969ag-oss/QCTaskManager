# Tạm thời: vì sao lần mở đầu sau khi bật máy cửa sổ hiện chậm. Chỉ chạy trên máy ảo GitHub.
param([string]$Mode = "")
$ErrorActionPreference = "Stop"
$own = (Resolve-Path "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe").Path
$tm = "$env:windir\System32\taskmgr.exe"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class P {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string name, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("ntdll.dll")] static extern int RtlAdjustPrivilege(int id, bool on, bool thread, out bool old);
    [DllImport("ntdll.dll")] static extern int NtSetSystemInformation(int kind, ref int command, int size);
    public static IntPtr Wait(string name, int ms) {
        var watch = System.Diagnostics.Stopwatch.StartNew();
        while (watch.ElapsedMilliseconds < ms) { var w = FindWindow(name, null); if (w != IntPtr.Zero && IsWindowVisible(w)) return w; System.Threading.Thread.Yield(); }
        return IntPtr.Zero;
    }
    public static string Purge() { bool old; RtlAdjustPrivilege(13, true, false, out old); var r = ""; foreach (var c in new[] { 2, 3, 4 }) { var x = c; r += NtSetSystemInformation(80, ref x, 4).ToString("x") + " "; } return r; }
}
"@
function Open($Path) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process $Path -PassThru
    $null = $app.Handle
    $w = [P]::Wait($(if ($Path -eq $own) { "QCTaskManagerMain" } else { "TaskManagerWindow" }), 30000)
    $ms = $watch.Elapsed.TotalMilliseconds
    $real = ([DateTime]::Now - $app.StartTime).TotalMilliseconds
    Start-Sleep -Milliseconds 700
    $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(5000)) { Write-Host "  chưa đóng: $Path"; try { $app.Kill() } catch { Write-Host "  $_" } }
    "$([math]::Round($ms)) (từ lúc có tiến trình $([math]::Round($real)))"
}
$new = $own
$old = (Resolve-Path "cu\target\x86_64-pc-windows-msvc\release\qctaskmanager.exe").Path
function Cold { $null = [P]::Purge(); Start-Sleep -Milliseconds 700; $null = [P]::Wait("KhongCo", 30) }
function One($Path) { $script:own = $(if ($Path -eq $tm) { "" } else { $Path }); [int](Open $Path).Split(" ")[0] }
$kinds = [ordered]@{ cu = $old; moi = $new; taskmgr = $tm }
foreach ($path in $kinds.Values) { $null = One $path }
$got = @{}; foreach ($k in $kinds.Keys) { $got[$k] = @(); $got["nong $k"] = @() }
foreach ($i in 1..12) {
    $names = @($kinds.Keys); $names = $names[($i % 3)..2] + $names[0..2] | Select-Object -Unique
    foreach ($k in $names) { Cold; $got[$k] += One $kinds[$k]; $got["nong $k"] += One $kinds[$k] }
    Write-Host "  lượt $i"
}
foreach ($k in $got.Keys | Sort-Object) { $s = @($got[$k] | Sort-Object); Write-Host "  $($s[6]) ms  $k  [$($s -join ' ')]" }
