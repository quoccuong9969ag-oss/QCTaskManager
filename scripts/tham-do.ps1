# Tam thoi: thu thay, xoa roi khoi phuc taskmgr.exe. CHI tren may ao dung mot lan cua GitHub (chu du an da duyet 26/12/2026).
if (-not $env:GITHUB_ACTIONS) { throw "Chi chay tren GitHub Actions" }
$ErrorActionPreference = "Continue"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential, Pack=4)] struct TP { public int n; public long luid; public int attr; }
  [DllImport("advapi32", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool LookupPrivilegeValue(string s, string n, out long l);
  [DllImport("advapi32", SetLastError=true)] static extern bool OpenProcessToken(IntPtr p, int a, out IntPtr t);
  [DllImport("advapi32", SetLastError=true)] static extern bool AdjustTokenPrivileges(IntPtr t, bool d, ref TP n, int l, IntPtr a, IntPtr b);
  [DllImport("kernel32")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateFile(string n, uint a, int s, IntPtr sa, int c, uint f, IntPtr t);
  [DllImport("kernel32", SetLastError=true)] static extern bool SetFileInformationByHandle(IntPtr h, int c, byte[] b, int l);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  [DllImport("user32")] static extern void keybd_event(byte v, byte s, int f, IntPtr e);
  public static string Priv(string name) { long l; IntPtr t; LookupPrivilegeValue(null, name, out l); OpenProcessToken(GetCurrentProcess(), 0x28, out t);
    TP p = new TP(); p.n=1; p.luid=l; p.attr=2; AdjustTokenPrivileges(t,false,ref p,0,IntPtr.Zero,IntPtr.Zero); return name+": "+Marshal.GetLastWin32Error(); }
  static string Do(string path, int kind, byte[] data) {
    IntPtr h = CreateFile(path, 0x10000, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero);
    if (h == (IntPtr)(-1)) return "mo: "+Marshal.GetLastWin32Error();
    bool ok = SetFileInformationByHandle(h, kind, data, data.Length); int e=Marshal.GetLastWin32Error(); CloseHandle(h); return ok?"DAT":"loi: "+e; }
  public static string Rename(string from, string to) {
    byte[] name = System.Text.Encoding.Unicode.GetBytes(to); byte[] b = new byte[20+name.Length+4];
    BitConverter.GetBytes(name.Length).CopyTo(b,16); name.CopyTo(b,20); return Do(from, 3, b); }
  public static string Drop(string path) { return Do(path, 4, new byte[]{1}); }
  public static void Keys(byte[] k) { foreach (byte x in k) keybd_event(x,0,0,IntPtr.Zero); Array.Reverse(k); foreach (byte x in k) keybd_event(x,0,2,IntPtr.Zero); }
}
"@
New-Item C:\thu -ItemType Directory -Force | Out-Null
$src = 'using System; using System.IO; class P { static void Main() { File.WriteAllText(@"C:\thu\goi-" + DateTime.Now.Ticks + ".txt", Environment.CommandLine); } }'
Add-Type -TypeDefinition $src -OutputAssembly C:\thu\giam.exe -OutputType ConsoleApplication
function Links($Path) { @(fsutil hardlink list $Path | ForEach-Object { "C:$_" }) }
function Restore-Original($Path) {
  $w = [Diagnostics.Stopwatch]::StartNew()
  $text = (& "$env:windir\System32\sfc.exe" "/scanfile=$Path" | Out-String) -replace "`0", ""
  "sfc ma $LASTEXITCODE, $([int]$w.Elapsed.TotalSeconds) giay: $(($text -split "`r?`n" | Where-Object { $_.Trim() }) -join ' / ')"
}
"truoc khi bat quyen: $([W]::Rename("$env:windir\System32\taskmgr.exe", "$env:windir\System32\taskmgr.exe.qctm"))"
[W]::Priv("SeRestorePrivilege")
foreach ($file in "$env:windir\System32\taskmgr.exe", "$env:windir\SysWOW64\taskmgr.exe") {
  "--- $file"
  $hash = (Get-FileHash $file).Hash; $acl = (Get-Acl $file).Sddl
  $store = @(Links $file | Where-Object { $_ -match "WinSxS" })
  "kho: $store"
  Copy-Item C:\thu\giam.exe "$file.moi"
  icacls "$file.moi" | Select-Object -First 6
  "doi ten file goc: $([W]::Rename($file, "$file.qctm"))"
  "dat file moi: $([W]::Rename("$file.moi", $file))"
  $before = @(Get-ChildItem C:\thu -Filter goi-*).Count
  Start-Process $file; Start-Sleep 2
  "goi thang: $(@(Get-ChildItem C:\thu -Filter goi-*).Count - $before)"
  [W]::Keys([byte[]](0x11, 0x10, 0x1B)); Start-Sleep 2
  "them Ctrl+Shift+Esc: $(@(Get-ChildItem C:\thu -Filter goi-*).Count - $before)"
  "xoa file goc: $([W]::Drop("$file.qctm")), con: $(Test-Path "$file.qctm")"
  "kho con nguyen: $((Get-FileHash $store[0]).Hash -eq $hash), quyen nhu cu: $((Get-Acl $store[0]).Sddl -eq $acl)"
  Restore-Original $file
  "khoi phuc dung file: $((Get-FileHash $file).Hash -eq $hash), quyen nhu cu: $((Get-Acl $file).Sddl -eq $acl), chu ky: $((Get-AuthenticodeSignature $file).Status)"
  "lien ket: $(Links $file)"
}
"--- File thieu han"
$file = "$env:windir\System32\taskmgr.exe"; $hash = (Get-FileHash $file).Hash
"xoa: $([W]::Drop($file)), con: $(Test-Path $file)"
Restore-Original $file
"khoi phuc dung file: $((Test-Path $file) -and (Get-FileHash $file).Hash -eq $hash)"
"--- Task Manager dang chay"
$running = Start-Process $file -PassThru; Start-Sleep 2
"doi ten khi dang chay: $([W]::Rename($file, "$file.qctm"))"
"xoa khi dang chay: $([W]::Drop("$file.qctm"))"
"tra lai: $([W]::Rename("$file.qctm", $file)), con: $(Test-Path $file)"
$running | Stop-Process -Force
