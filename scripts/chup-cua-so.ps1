# Mở app, chụp cửa sổ rồi đóng nhẹ. Chỉ dùng trên máy ảo GitHub.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qctaskmanager.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Native {
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
}
"@
New-Item $Out -ItemType Directory -Force | Out-Null
$app = Start-Process (Resolve-Path $Exe).Path -PassThru
try {
    Start-Sleep -Seconds 3
    $app.Refresh()
    if ($app.MainWindowTitle -ne "QCTaskManager") { throw "Cửa sổ lạ: '$($app.MainWindowTitle)'" }
    # Tám tab, rồi chế độ Ít chi tiết hơn.
    foreach ($tab in 0..8) {
    if ($tab -eq 8) {
        $null = [Native]::SendMessage($app.MainWindowHandle, 0x111, [IntPtr]111, [IntPtr]::Zero) # Nút Ít chi tiết hơn
    } else {
        $null = [Native]::SendMessage([Native]::GetDlgItem($app.MainWindowHandle, 104), 0x1330, [IntPtr]$tab, [IntPtr]::Zero) # TCM_SETCURFOCUS
    }
    Start-Sleep -Seconds $(if ($tab -lt 2) { 5 } else { 2 })
    $r = New-Object Native+Rect
    [Native]::GetWindowRect($app.MainWindowHandle, [ref]$r) | Out-Null
    $image = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $dc = $canvas.GetHdc()
    [Native]::PrintWindow($app.MainWindowHandle, $dc, 2) | Out-Null
    $canvas.ReleaseHdc($dc)
    $image.Save((Join-Path (Resolve-Path $Out).Path "cua-so-$tab.png"))
    }
    # Lần mở sau phải bắt đầu ở chế độ đầy đủ, tab Tiến trình.
    $null = [Native]::SendMessage($app.MainWindowHandle, 0x111, [IntPtr]111, [IntPtr]::Zero)
    $null = [Native]::SendMessage([Native]::GetDlgItem($app.MainWindowHandle, 104), 0x1330, [IntPtr]::Zero, [IntPtr]::Zero)
    if (-not $app.CloseMainWindow() -or -not $app.WaitForExit(5000)) { throw "App không đóng khi bấm X" }
    if ($app.ExitCode -ne 0) { throw "Mã thoát $($app.ExitCode)" }
} finally {
    if (-not $app.HasExited) { $app.Kill() }
}
