# Tam thoi: xem Windows chuyen huong taskmgr.exe the nao. Chi tren may ao GitHub, khong xoa hay thay file nao.
if (-not $env:GITHUB_ACTIONS) { throw "Chi chay tren GitHub Actions" }
$ErrorActionPreference = "Continue"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32")] static extern void keybd_event(byte v, byte s, int f, IntPtr e);
  [DllImport("user32", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  public static void Keys(byte[] k) { foreach (byte x in k) keybd_event(x,0,0,IntPtr.Zero); Array.Reverse(k); foreach (byte x in k) keybd_event(x,0,2,IntPtr.Zero); }
}
"@
$sys = "$env:windir\System32\taskmgr.exe"; $wow = "$env:windir\SysWOW64\taskmgr.exe"
"--- May"; (Get-CimInstance Win32_OperatingSystem).Caption; [Environment]::OSVersion.Version.ToString()
"EnableLUA $((Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System).EnableLUA)"
whoami /groups | Select-String "Mandatory Level"
foreach ($f in $sys, $wow) {
  "--- $f"
  if (Test-Path $f) {
    icacls $f; fsutil hardlink list $f
    (Get-Item $f).VersionInfo | Select-Object FileVersion, CompanyName | Format-List
    $s = Get-AuthenticodeSignature $f; "$($s.Status) $($s.SignatureType) $($s.SignerCertificate.Subject)"
  } else { "khong co" }
}
"--- quyen System32"; icacls "$env:windir\System32" | Select-Object -First 12
"--- Chuyen huong"
$ifeo = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe"
"da co khoa: $(Test-Path $ifeo)"; if (Test-Path $ifeo) { Get-ItemProperty $ifeo }
New-Item C:\thu -ItemType Directory -Force | Out-Null
$src = 'using System; using System.IO; class P { static void Main() { File.WriteAllText(@"C:\thu\goi-" + DateTime.Now.Ticks + ".txt", Environment.CommandLine); } }'
Add-Type -TypeDefinition $src -OutputAssembly C:\thu\giam.exe -OutputType ConsoleApplication
if (-not (Test-Path $ifeo)) { New-Item $ifeo | Out-Null }
New-ItemProperty $ifeo -Name Debugger -Value '"C:\thu\giam.exe"' -Force | Out-Null
function Calls { @(Get-ChildItem C:\thu -Filter goi-*.txt) }
function Try-Way($Name, $Do) {
  $before = (Calls).Count
  try { & $Do | Out-Null } catch { "  $_" }
  $w = [Diagnostics.Stopwatch]::StartNew()
  while ((Calls).Count -eq $before -and $w.Elapsed.TotalSeconds -lt 6) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 300
  $new = Calls | Sort-Object Name | Select-Object -Skip $before
  "$Name => $(if ($new) { ($new | ForEach-Object { Get-Content $_.FullName }) -join ' | ' } else { 'KHONG' })  [taskmgr goc: $(@(Get-Process taskmgr -ErrorAction SilentlyContinue).Count)]"
}
"session: $((Get-Process -Id $PID).SessionId)"
Get-Process explorer, sihost, StartMenuExperienceHost, SearchHost, SearchApp -ErrorAction SilentlyContinue | Select-Object Name, Id, SessionId | Format-Table
$shell = New-Object -ComObject WScript.Shell
Try-Way "Start-Process taskmgr" { Start-Process taskmgr }
Try-Way "cmd start" { cmd /c start taskmgr }
Try-Way "SysWOW64" { Start-Process $wow }
Try-Way "Ctrl+Shift+Esc" { [W]::Keys([byte[]](0x11, 0x10, 0x1B)) }
Try-Way "Thanh tac vu" { [W]::PostMessage([W]::FindWindow("Shell_TrayWnd", $null), 0x111, [IntPtr]420, [IntPtr]::Zero) }
Try-Way "Win+R" { [W]::Keys([byte[]](0x5B, 0x52)); Start-Sleep 2; $shell.SendKeys("taskmgr{ENTER}") }
Try-Way "Win+X, T" { [W]::Keys([byte[]](0x5B, 0x58)); Start-Sleep 2; [W]::Keys([byte[]](, 0x54)) }
Try-Way "Tim trong Start" { [W]::Keys([byte[]](, 0x5B)); Start-Sleep 3; $shell.SendKeys("task manager"); Start-Sleep 4; $shell.SendKeys("{ENTER}") }
Get-ChildItem "$env:LOCALAPPDATA\Microsoft\Windows\WinX" -Recurse -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter "*Task*" | Select-Object -ExpandProperty FullName
