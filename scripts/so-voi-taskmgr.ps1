# So QCTaskManager với Task Manager theo mục B3 của PLAN.md: thời gian mở, RAM riêng, CPU.
# Chạy bằng quyền quản trị. Chỉ đọc số liệu; chỉ mở và đóng hai app cần đo.
#   -Nhanh    đo ngắn, chỉ để thử script trên máy ảo GitHub. Không dùng để kết luận.
#   -LanDau   chỉ đo tốc độ mở: một lần đầu ngay sau khi khởi động lại máy, rồi vài lần mở lại.
#             Chạy hai lần, mỗi lần sau một lượt khởi động lại. App mở trước phải chờ Windows đọc những
#             file mà app mở sau dùng lại, nên mỗi lần một app được mở trước, rồi so hai số mở trước.
#   -ChiMo    chỉ đo tốc độ mở lại, nhiều lượt, và thời gian từng khâu lúc mở của QCTaskManager.
param(
    [string]$Exe = "",
    [string]$Out = "",
    [int]$Runs = 5,
    [int]$CpuSeconds = 60,
    [int]$SettleSeconds = 10,
    [switch]$Nhanh,
    [switch]$LanDau,
    [switch]$ChiMo
)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if ($ChiMo -and $Runs -eq 5) { $Runs = 15 }
if ($Nhanh) { $Runs = 1; $CpuSeconds = 5; $SettleSeconds = 3 }
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $Exe) {
    $Exe = @("$here\qctaskmanager.exe", "$here\..\target\x86_64-pc-windows-msvc\release\qctaskmanager.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Exe) { throw "Không thấy qctaskmanager.exe cạnh file đo" }
$Exe = (Resolve-Path $Exe).Path
if (-not $Out) { $Out = "$here\ket-qua-do$(if ($LanDau) { '-lan-dau' } elseif ($ChiMo) { '-toc-do-mo' }).txt" }

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "Phải chạy bằng quyền quản trị" }
$redirect = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe"
$debugger = if (Test-Path $redirect) { (Get-Item $redirect).GetValue("Debugger") }
if ($debugger -like "*QCTaskManager.exe*") { throw "QCTaskManager đang thay Task Manager nên không so được. Mở QCTaskManager, bỏ chọn Tùy chọn > Thay Task Manager của Windows, đóng app rồi chạy lại" }
if ($debugger) { throw "Task Manager đang bị app khác thay thế, không đo được" }
$taskmgr = "$env:SystemRoot\System32\taskmgr.exe"
if ((Get-Item $taskmgr).VersionInfo.CompanyName -ne "Microsoft Corporation") { throw "taskmgr.exe không phải bản của Microsoft" }
if (Get-Process taskmgr, qctaskmanager -ErrorAction SilentlyContinue) { throw "Hãy đóng Task Manager và QCTaskManager rồi chạy lại" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int command);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr w, IntPtr area, IntPtr region, uint flags);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w, uint message, IntPtr a, IntPtr b);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    public static ulong Cycles(IntPtr process) {
        ulong cycles;
        if (!QueryProcessCycleTime(process, out cycles)) throw new System.ComponentModel.Win32Exception();
        return cycles;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string name, string title);
    // Dò liên tục, không ngủ giữa hai lần: ngủ thì sai số tới 15 ms, gần bằng khoảng cách giữa hai app.
    public static IntPtr WaitVisible(string name, int milliseconds) {
        var watch = System.Diagnostics.Stopwatch.StartNew();
        while (watch.ElapsedMilliseconds < milliseconds) {
            var found = FindWindow(name, null);
            if (found != IntPtr.Zero && IsWindowVisible(found)) return found;
            System.Threading.Thread.Yield();
        }
        return IntPtr.Zero;
    }
    delegate bool Visit(IntPtr w, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder name, int size);
    public static string ClassOf(IntPtr w) { var name = new StringBuilder(256); GetClassName(w, name, name.Capacity); return name.ToString(); }
    public static IntPtr[] Children(IntPtr parent) {
        var found = new List<IntPtr>();
        EnumChildWindows(parent, (w, data) => { found.Add(w); return true; }, IntPtr.Zero);
        return found.ToArray();
    }
}
"@

$AE = [Windows.Automation.AutomationElement]
$CT = [Windows.Automation.ControlType]
$below = [Windows.Automation.TreeScope]::Descendants
function New-TypeCondition($Type) { New-Object Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $Type) }
$isTmRow = New-Object Windows.Automation.PropertyCondition($AE::ClassNameProperty, "TmViewItemSelector") # Dòng của Task Manager
$isRow = New-Object Windows.Automation.OrCondition(@((New-TypeCondition $CT::DataItem), (New-TypeCondition $CT::ListItem), (New-TypeCondition $CT::TreeItem), $isTmRow))
$isTabBar = New-Object Windows.Automation.PropertyCondition($AE::AutomationIdProperty, "tabctrl")

# Đếm loại phần tử trong cửa sổ, để biết vì sao không nhận ra danh sách.
# Chỉ ghi loại và tên lớp, không ghi chữ trên màn hình vì đó là tên app của người dùng.
$notes = New-Object Collections.ArrayList
function Show-Elements($Window) {
    $kinds = @{}
    $walker = [Windows.Automation.TreeWalker]::RawViewWalker
    $queue = New-Object Collections.Queue
    $queue.Enqueue($AE::FromHandle($Window))
    $seen = 0
    while ($queue.Count -and $seen -lt 1500) {
        $element = $queue.Dequeue(); $seen++
        try {
            $kinds["$($element.Current.ControlType.ProgrammaticName) $($element.Current.ClassName)"] += 1
            $child = $walker.GetFirstChild($element)
            while ($child) { $queue.Enqueue($child); $child = $walker.GetNextSibling($child) }
        } catch { $kinds["Lỗi $($_.Exception.GetType().Name)"] += 1 }
    }
    $null = $notes.Add("Phần tử (UI Automation): $(($kinds.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name) x$($_.Value)" }) -join '; ')")
    $null = $notes.Add("Cửa sổ con: $((([Win]::Children($Window) | ForEach-Object { [Win]::ClassOf($_) }) | Group-Object | ForEach-Object { "$($_.Name) x$($_.Count)" }) -join '; ')")
}

function Open-App($Path) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process $Path -PassThru
    $null = $app.Handle # Giữ handle để vẫn đọc được số sau này.
    $class = if ($Path -eq $Exe) { "QCTaskManagerMain" } else { "TaskManagerWindow" }
    $window = [Win]::WaitVisible($class, 30000)
    $shown = $watch.Elapsed.TotalMilliseconds
    if ($window -eq [IntPtr]::Zero) {
        if ($app.HasExited) { throw "App tự thoát, mã $($app.ExitCode)" }
        $app.Kill(); throw "Quá 30 giây chưa hiện cửa sổ"
    }
    [pscustomobject]@{ Process = $app; Window = $window; Watch = $watch; WindowMs = [math]::Round($shown) }
}

# Danh sách có từ 5 dòng trở lên thì coi là đã có dữ liệu. Danh sách của Task Manager chỉ đọc được bằng
# UI Automation; danh sách của QCTaskManager là SysListView32, loại PowerShell chỉ đếm được bằng lệnh của
# Windows, và phải đợi nó vẽ xong mới tính. Mỗi lần dò UI Automation tốn thời gian nên ghi kèm mốc
# sớm nhất có thể: lúc bắt đầu lần dò cuối cùng chưa thấy danh sách.
function Wait-Rows($Opened, $Seconds) {
    $earliest = $Opened.WindowMs
    while ($Opened.Watch.Elapsed.TotalSeconds -lt $Seconds) {
        $start = [math]::Round($Opened.Watch.Elapsed.TotalMilliseconds)
        # Task Manager cũng có SysListView32 ở các tab khác, nên chỉ tìm loại này trong app của mình.
        $list = if ($Opened.Process.ProcessName -eq "qctaskmanager") { [Win]::Children($Opened.Window) | Where-Object { [Win]::ClassOf($_) -eq "SysListView32" } | Select-Object -First 1 }
        if ($list) {
            $isReady = [int][Win]::SendMessage($list, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero) -ge 5 # LVM_GETITEMCOUNT
            if ($isReady) { $null = [Win]::RedrawWindow($list, [IntPtr]::Zero, [IntPtr]::Zero, 0x101) } # RDW_INVALIDATE | RDW_UPDATENOW
        } else {
            # Lấy lại phần tử gốc mỗi vòng: lần đầu có thể rơi vào lúc cửa sổ chưa dựng xong.
            $isReady = $AE::FromHandle($Opened.Window).FindAll($below, $isRow).Count -ge 5
        }
        if ($isReady) { return [pscustomobject]@{ Ms = [math]::Round($Opened.Watch.Elapsed.TotalMilliseconds); Earliest = $earliest } }
        $earliest = $start
        Start-Sleep -Milliseconds 10
    }
    $null
}

function Close-App($App) {
    if ($App.HasExited) { return }
    $null = $App.CloseMainWindow()
    if (-not $App.WaitForExit(5000)) { $App.Kill(); $App.WaitForExit() }
}

$cyclesPerMs = (Get-ItemProperty "HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0")."~MHz" * 1000
function Measure-Load($App) {
    Start-Sleep -Seconds $SettleSeconds
    # GetProcessTimes nhảy từng nấc 15,6 ms nên có thể bỏ sót hết các lần thức dậy ngắn và cho ra 0.
    # Vì vậy số chính lấy từ chu kỳ CPU thật; số của GetProcessTimes ghi kèm để đối chiếu.
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $App.Refresh(); $before = $App.TotalProcessorTime.TotalMilliseconds; $cycles = [Win]::Cycles($App.Handle)
    Start-Sleep -Seconds $CpuSeconds
    $App.Refresh(); $used = $App.TotalProcessorTime.TotalMilliseconds - $before; $cycles = [Win]::Cycles($App.Handle) - $cycles
    $total = $watch.Elapsed.TotalMilliseconds * [Environment]::ProcessorCount
    $ticks = 100 * $used / $total
    $cpu = 100 * $cycles / $cyclesPerMs / $total
    # Bộ đếm "Working Set - Private" của Windows, không phải số do app tự hiện.
    $memory = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($App.Id)"
    [pscustomobject]@{
        Cpu = [math]::Round($cpu, 3)
        Ticks = [math]::Round($ticks, 3)
        Ram = $(if ($memory) { [math]::Round($memory.WorkingSetPrivate / 1MB, 2) } else { $null })
    }
}

$samples = New-Object Collections.ArrayList
function Add-Sample($App, $What, $Value) { $null = $samples.Add([pscustomobject]@{ App = $App; What = $What; Value = $Value }) }

# Tên tab đổi theo ngôn ngữ nên chọn theo vị trí, ba tab cuối đếm từ cuối lên:
# Windows 10 có 7 tab, bản Server có 5 (không có Lịch sử ứng dụng và Khởi động).
$tabs = @(@("Tiến trình", 0), @("Hiệu năng", 1), @("Người dùng", -3), @("Chi tiết", -2), @("Dịch vụ", -1))
$startupTab = @("Khởi động", 3)

# Các tab đã làm trong QCTaskManager, theo thứ tự hiện.
$ownTabs = @(@("Tiến trình", 0), @("Hiệu năng", 1), @("Khởi động", 2), @("Người dùng", 3), @("Chi tiết", 4), @("Dịch vụ", 5), @("Vì sao chậm", 6), @("Tăng tốc", 7))

# Đang ở chế độ "Ít chi tiết hơn" thì không có tab: bấm nút mở rộng. Task Manager nhớ chế độ này khi đóng.
function Expand-Taskmgr($Window) {
    $root = $AE::FromHandle($Window)
    if ($root.FindFirst($below, $isTabBar)) { return }
    $named = New-Object Windows.Automation.PropertyCondition($AE::AutomationIdProperty, "CBExpandoButtonImage")
    $button = $root.FindFirst($below, $named)
    if ($null -eq $button) { return }
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Seconds 3
}

function Get-TabBar($Window) { [Win]::Children($Window) | Where-Object { [Win]::ClassOf($_) -eq "SysTabControl32" } | Select-Object -First 1 }
function Get-TabCount($Window) {
    $bar = Get-TabBar $Window
    if ($bar) { [int][Win]::SendMessage($bar, 0x1304, [IntPtr]::Zero, [IntPtr]::Zero) } else { 0 } # TCM_GETITEMCOUNT
}

function Select-Tab($Window, $Index) {
    $bar = Get-TabBar $Window
    $count = Get-TabCount $Window
    $isOwn = [Win]::ClassOf($Window) -eq "QCTaskManagerMain"
    if (-not $isOwn -and $count -notin 5, 7) {
        [Win]::Children($Window) | ForEach-Object { Write-Host "  $([Win]::ClassOf($_))" }
        throw "Thấy $count tab thay vì 7. Mở Task Manager, bấm 'More details', đóng lại rồi chạy lại file đo"
    }
    if ($Index -lt 0) { $Index += $count }
    $null = [Win]::SendMessage($bar, 0x1330, [IntPtr]$Index, [IntPtr]::Zero) # TCM_SETCURFOCUS
    Start-Sleep -Milliseconds 500
    $now = [int][Win]::SendMessage($bar, 0x130B, [IntPtr]::Zero, [IntPtr]::Zero) # TCM_GETCURSEL
    if ($now -ne $Index) { throw "Không chuyển được sang tab thứ $($Index + 1)" }
}

function Test-Open($Name, $Path, $Label) {
    $opened = Open-App $Path
    try {
        Add-Sample $Name "${Label}: hiện cửa sổ (ms)" $opened.WindowMs
        $rows = Wait-Rows $opened 15
        if ($null -eq $rows) {
            # Người dùng có thể đã đặt Task Manager mở ở tab khác, khi đó không có danh sách nào để chờ.
            $bar = [Win]::Children($opened.Window) | Where-Object { [Win]::ClassOf($_) -eq "SysTabControl32" } | Select-Object -First 1
            if ($bar -and [int][Win]::SendMessage($bar, 0x130B, [IntPtr]::Zero, [IntPtr]::Zero) -ne 0) {
                throw "Task Manager đang mở ở tab khác. Trong Task Manager, chọn Options > Set default tab > Processes, đóng lại rồi chạy lại file đo"
            }
            if (-not $notes.Count) { Show-Elements $opened.Window }
        }
        Add-Sample $Name "${Label}: danh sách có dữ liệu (ms)" $rows.Ms
        Add-Sample $Name "${Label}: danh sách có dữ liệu, sớm nhất có thể (ms)" $rows.Earliest
        # Dò lại khi app đã rảnh: nếu nhanh thì phần chờ ở trên là do app bận, không phải do cách dò chậm.
        if ($rows -and $Name -eq "Task Manager") {
            Start-Sleep -Seconds 2
            $probe = [Diagnostics.Stopwatch]::StartNew()
            $null = $AE::FromHandle($opened.Window).FindAll($below, $isRow).Count
            Add-Sample $Name "${Label}: riêng một lần dò khi đã mở xong (ms)" ([math]::Round($probe.Elapsed.TotalMilliseconds))
        }
    } finally { Close-App $opened.Process }
}

# Mở riêng với lần đo tốc độ mở: UI Automation dùng ở đó có thể làm app tốn thêm CPU và RAM.
function Test-Load($Name, $Path, $Tabs) {
    $opened = Open-App $Path
    try {
        Start-Sleep -Seconds 2
        $null = [Win]::SetWindowPos($opened.Window, [IntPtr]::Zero, 40, 40, 1000, 640, 0x14)
        foreach ($tab in $Tabs) {
            Select-Tab $opened.Window $tab[1]
            $load = Measure-Load $opened.Process
            Add-Sample $Name "CPU, tab $($tab[0]) (% toàn máy)" $load.Cpu
            Add-Sample $Name "CPU theo GetProcessTimes, tab $($tab[0]) (%)" $load.Ticks
            Add-Sample $Name "RAM riêng, tab $($tab[0]) (MB)" $load.Ram
        }
        # Lần mở sau phải bắt đầu ở tab Tiến trình, vì Task Manager nhớ tab cuối.
        Select-Tab $opened.Window 0
        $null = [Win]::ShowWindow($opened.Window, 6)
        Start-Sleep -Milliseconds 500
        if (-not [Win]::IsIconic($opened.Window)) { throw "Không thu nhỏ được $Name" }
        $load = Measure-Load $opened.Process
        Add-Sample $Name "CPU, khi thu nhỏ (% toàn máy)" $load.Cpu
        Add-Sample $Name "CPU theo GetProcessTimes, khi thu nhỏ (%)" $load.Ticks
    } finally { Close-App $opened.Process }
}

# App có thể đang nhớ tab khác hoặc chế độ Ít chi tiết hơn. Cả hai app phải mở ở tab Tiến trình, nên đặt
# tạm cài đặt của chính QCTaskManager rồi trả lại sau khi đo.
$memory = "HKCU:\Software\QCTaskManager"
$kept = @{}
foreach ($name in "Tab", "TabKhiMo", "ItChiTiet") { $kept[$name] = if (Test-Path $memory) { (Get-Item $memory).GetValue($name) } }
function Restore-Settings {
    foreach ($name in $kept.Keys) {
        if ($null -ne $kept[$name]) { Set-ItemProperty $memory -Name $name -Value $kept[$name] -Type DWord }
        elseif (Test-Path $memory) { Remove-ItemProperty $memory -Name $name -ErrorAction SilentlyContinue }
    }
}
if (Test-Path $memory) { foreach ($name in $kept.Keys) { Set-ItemProperty $memory -Name $name -Value 0 -Type DWord } }

$firstFile = "$here\ket-qua-luot-1.csv"
$own = "QCTaskManager $((Get-Item $Exe).VersionInfo.FileVersion)"
$upMinutes = ((Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalMinutes
try {
if ($LanDau) {
    if ($upMinutes -gt 15 -and -not $Nhanh) { throw "Máy đã bật $([math]::Round($upMinutes)) phút. Hãy chọn Start > Power > Restart (không phải Shut down), rồi chạy lại file này ngay" }
    $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToString("yyyyMMddHHmmss")
    $first = @(if (Test-Path $firstFile) { Import-Csv $firstFile -Encoding UTF8 })
    # Số của lượt trước chỉ dùng được khi đo cùng một bản app.
    if ($first.Count -and $first[0].Exe -ne (Get-FileHash $Exe).Hash) { $first = @() }
    if ($first.Count -and $first[0].Boot -eq $boot -and -not $Nhanh) { throw "Lượt 1 đã đo xong. Hãy chọn Start > Power > Restart, rồi chạy lại file này để đo lượt 2" }
    foreach ($sample in $first) { Add-Sample $sample.App $sample.What $(if ($sample.Value) { [double]$sample.Value }) }
    Write-Host "Đang đo tốc độ mở lượt $(if ($first.Count) { 2 } else { 1 })/2, khoảng 1 phút. Đừng dùng máy trong lúc này."
    $order = @(@($own, $Exe), @("Task Manager", $taskmgr))
    if ($first.Count) { [array]::Reverse($order) }
    Test-Open $order[0][0] $order[0][1] "Lần đầu sau khi bật máy, mở trước"
    Test-Open $order[1][0] $order[1][1] "Lần đầu sau khi bật máy, mở sau"
} else {
    # Mở một lần không tính, để cả hai app đều ở tình trạng "mở lại" và Task Manager về tab Tiến trình.
    $warm = Open-App $taskmgr
    try { Start-Sleep -Seconds 3; Expand-Taskmgr $warm.Window; Select-Tab $warm.Window 0; if ((Get-TabCount $warm.Window) -eq 7) { $tabs += , $startupTab }; Start-Sleep -Seconds 1 } finally { Close-App $warm.Process }
    # QCTaskManager cũng nhớ tab cuối và chế độ Ít chi tiết hơn.
    $warm = Open-App $Exe
    try {
        Start-Sleep -Seconds 1
        if (-not [Win]::IsWindowVisible((Get-TabBar $warm.Window))) { $null = [Win]::SendMessage($warm.Window, 0x111, [IntPtr]111, [IntPtr]::Zero) }
        Select-Tab $warm.Window 0
    } finally { Close-App $warm.Process }
    $minutes = if ($ChiMo) { 2 } else { [math]::Ceiling($Runs * ($tabs.Count + $ownTabs.Count + 2) * ($CpuSeconds + $SettleSeconds) / 60) }
    Write-Host "Đang đo, khoảng $minutes phút. Đừng dùng máy trong lúc này."
}
foreach ($run in 1..$Runs) {
    Write-Host "Lượt $run/$Runs"
    Test-Open "Task Manager" $taskmgr "Mở lại"
    Test-Open $own $Exe "Mở lại"
    if ($LanDau -or $ChiMo) { continue }
    Test-Load "Task Manager" $taskmgr $tabs
    Test-Load $own $Exe $ownTabs
}
} finally { Restore-Settings }
if ($LanDau -and -not $first.Count) {
    $hash = (Get-FileHash $Exe).Hash
    $samples | Select-Object App, What, Value, @{ n = "Boot"; e = { $boot } }, @{ n = "Exe"; e = { $hash } } | Export-Csv $firstFile -NoTypeInformation -Encoding UTF8
    Write-Host "`nXONG LƯỢT 1. Hãy chọn Start > Power > Restart, rồi chạy lại file này để đo lượt 2."
    return
}
if ($LanDau) { Remove-Item $firstFile }

function Median($Values) {
    $sorted = @($Values | Sort-Object)
    if ($sorted.Count -eq 0) { return $null }
    $sorted[[math]::Floor($sorted.Count / 2)]
}
function Show-Value($App, $What) {
    $all = @($samples | Where-Object { $_.App -eq $App -and $_.What -eq $What })
    if ($all.Count -eq 0) { return "Chưa có" }
    $good = @($all | Where-Object { $null -ne $_.Value } | ForEach-Object { $_.Value })
    if ($good.Count -lt $all.Count) { return "Không đo được" }
    "$(Median $good) ($($good -join '; '))"
}

$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
# Không ghi tên máy, tên người dùng hay đường dẫn, vì kết quả được đưa lên repo công khai.
$report = @(
    "Kết quả đo $(Get-Date -Format 'dd/MM/yyyy HH:mm')$(if ($Nhanh) { ' (đo nhanh, không dùng để kết luận)' })$(if ($LanDau -or $ChiMo) { ' (chỉ tốc độ mở)' })",
    "Windows build $($os.BuildNumber), $($cpu.NumberOfCores) nhân, $([Environment]::ProcessorCount) luồng, RAM $([math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB, $((Get-Process).Count) tiến trình",
    "Máy đã bật $([math]::Round(((Get-Date) - $os.LastBootUpTime).TotalMinutes)) phút. Số lượt: $(if ($LanDau) { "2 lần bật máy, mỗi lần mở lại $Runs lượt" } else { "$Runs, mỗi lần đo CPU $CpuSeconds giây" }). Số đầu là số giữa, trong ngoặc là từng lượt.",
    "",
    "| Chỉ số | Task Manager | $own |", "|---|---|---|"
)
$wins = 0; $losses = New-Object Collections.ArrayList; $missing = New-Object Collections.ArrayList
foreach ($what in $samples.What | Select-Object -Unique) {
    $report += "| $what | $(Show-Value 'Task Manager' $what) | $(Show-Value $own $what) |"
    # Các dòng chỉ để đối chiếu.
    if ($what -like "*GetProcessTimes*" -or $what -like "*sớm nhất*" -or $what -like "*lần dò*") { continue }
    # Thiếu dù chỉ một lượt thì không so.
    if (@($samples | Where-Object { $_.What -eq $what -and $null -eq $_.Value }).Count) { $null = $missing.Add($what); continue }
    $theirs, $ours = foreach ($name in "Task Manager", $own) {
        Median @($samples | Where-Object { $_.App -eq $name -and $_.What -eq $what -and $null -ne $_.Value } | ForEach-Object { $_.Value })
    }
    if ($null -eq $theirs -or $null -eq $ours) { continue }
    # Mục B3: khi thu nhỏ thì "không nhiều hơn" là đạt, các chỉ số khác phải ít hơn hẳn.
    if ($ours -lt $theirs -or ($ours -eq $theirs -and $what -like "*thu nhỏ*")) { $wins++ } else { $null = $losses.Add($what) }
}
$report += "| File exe (MB) | $([math]::Round((Get-Item $taskmgr).Length / 1MB, 2)) | $([math]::Round((Get-Item $Exe).Length / 1MB, 2)) |"
$report += ""
$report += "QCTaskManager thắng $wins chỉ số, thua $($losses.Count)$(if ($losses.Count) { ': ' + ($losses -join '; ') }).$(if ($missing.Count) { ' Không so được: ' + ($missing -join '; ') + '.' })"
if ($ChiMo) {
    # Lấy lần chạy thứ ba, khi Windows đã nhớ sẵn file của app.
    $timing = "$env:TEMP\qctm-khau.txt"
    foreach ($index in 1..3) { Start-Process $Exe -ArgumentList "--do-mo", "`"$timing`"" -Wait }
    $report += ""; $report += "Từng khâu lúc mở QCTaskManager:"; $report += Get-Content $timing -Encoding UTF8
    Remove-Item $timing
}
if ($notes.Count) { $report += ""; $report += $notes }
$report | Out-File $Out -Encoding utf8
$report | Write-Host
if ($env:GITHUB_STEP_SUMMARY) { $report | Out-File $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8 }
if (@($samples | Where-Object { $null -eq $_.Value }).Count) { throw "Có số không đo được" }
