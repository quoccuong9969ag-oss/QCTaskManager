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
$null = Open $own; $null = Open $tm
function Cold { $null = [P]::Purge(); Start-Sleep -Milliseconds 700; $null = [P]::Wait("KhongCo", 30) }
Write-Host "--- Thứ tự: xóa bộ nhớ đệm, mở app thứ nhất, rồi mở ngay app thứ hai"
foreach ($i in 1..5) {
    Cold; $a = Open $own; $b = Open $tm; Write-Host "  qctaskmanager trước: $a, taskmgr sau: $b"
    Cold; $a = Open $tm; $b = Open $own; Write-Host "  taskmgr trước: $a, qctaskmanager sau: $b"
}
Write-Host "--- Từng khâu (luồng đọc sớm / muộn)"
$all = @{ som = @{}; muon = @{} }
foreach ($i in 1..10) { foreach ($v in "som", "muon") {
    if ($v -eq "muon") { $env:QC_LATE = "1" } else { Remove-Item Env:QC_LATE -ErrorAction SilentlyContinue }
    Cold; Start-Process $own -ArgumentList "--do-mo", "k.txt" -Wait
    foreach ($line in Get-Content k.txt -Encoding UTF8) { if ($line -match '^\s*([\d.]+) ms  (.+)$') { if (-not $all[$v][$matches[2]]) { $all[$v][$matches[2]] = @() }; $all[$v][$matches[2]] += [double]$matches[1] } }
} }
foreach ($v in "som", "muon") { Write-Host "Lượt $v"; $all[$v].GetEnumerator() | ForEach-Object { $s = @($_.Value | Sort-Object); [pscustomobject]@{ N = $_.Key; M = $s[[int][math]::Floor($s.Count / 2)]; A = $s -join " " } } | Sort-Object M | ForEach-Object { Write-Host "  $($_.M) ms  $($_.N)  [$($_.A)]" } }
