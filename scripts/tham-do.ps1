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
    Start-Sleep -Milliseconds 1500
    $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(5000)) { $app.Kill() }
    "$([math]::Round($ms)) (từ lúc có tiến trình $([math]::Round($real)))"
}
if ($Mode) {
    if ($Mode -like "warm*") { Start-Process cmd -ArgumentList "/c exit" -PassThru -WindowStyle Hidden | ForEach-Object { $null = $_.Handle; $_.WaitForExit() }; $null = [P]::Wait("KhongCo", 50) }
    $path = if ($Mode -like "*own") { $own } else { $tm }
    Write-Host "  $Mode`: $(Open $path), lần hai $(Open $path)"
    return
}
$null = Open $own; $null = Open $tm
Write-Host "--- PowerShell vừa mở, chưa hâm nóng hay đã hâm nóng"
foreach ($i in 1..3) { foreach ($m in "cold-own", "cold-tm", "warm-own", "warm-tm") { powershell -NoProfile -File $PSCommandPath -Mode $m } }
Write-Host "--- Xóa bộ nhớ đệm file rồi mở"
foreach ($i in 1..6) { foreach ($path in $own, $tm) { $r = [P]::Purge(); Start-Sleep -Milliseconds 700; $null = [P]::Wait("KhongCo", 30); Write-Host "  $(Split-Path $path -Leaf): $(Open $path)   [$r]" } }
Write-Host "--- Từng khâu, sau khi xóa bộ nhớ đệm"
foreach ($i in 1..4) { $null = [P]::Purge(); Start-Sleep 1; Start-Process $own -ArgumentList "--do-mo", "k.txt" -Wait; Write-Host "Lượt $i"; Get-Content k.txt -Encoding UTF8 | Out-Host }
Write-Host "--- Từng khâu, mở lại"
Start-Process $own -ArgumentList "--do-mo", "k.txt" -Wait; Get-Content k.txt -Encoding UTF8 | Out-Host
