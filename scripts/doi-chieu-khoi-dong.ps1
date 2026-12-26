# Đối chiếu trạng thái bật, tắt app khởi động với Task Manager thật.
# Chỉ chạy trên máy ảo GitHub Actions: script này ghi registry và bấm nút trong Task Manager.
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Chỉ chạy trên GitHub Actions" }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$auto = [System.Windows.Automation.AutomationElement]
$names = "QcMauUser", "QcMauMachine", "QcMauWow", "QcMauLink"

$run = "Software\Microsoft\Windows\CurrentVersion\Run"
foreach ($name in $names) { Copy-Item "$env:SystemRoot\System32\where.exe" "C:\$name.exe" }
reg add "HKCU\$run" /v QcMauUser /d "C:\QcMauUser.exe" /f | Out-Null
reg add "HKLM\$run" /v QcMauMachine /d "C:\QcMauMachine.exe" /f | Out-Null
reg add "HKLM\$run" /v QcMauWow /d "C:\QcMauWow.exe" /f /reg:32 | Out-Null
$startup = [Environment]::GetFolderPath("Startup")
New-Item $startup -ItemType Directory -Force | Out-Null
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$startup\QcMauLink.lnk")
$link.TargetPath = "C:\QcMauLink.exe"
$link.Save()

function Invoke-App($Step) {
    $env:QC_BUOC = $Step
    # cargo viết tiến độ ra luồng lỗi, không phải là lỗi.
    $ErrorActionPreference = "Continue"
    cargo test --locked --target $env:TARGET doi_chieu_task_manager -- --ignored --nocapture 2>&1 | ForEach-Object { "$_" } | Select-Object -Last 6
    if ($LASTEXITCODE -ne 0) { throw "QCTaskManager không khớp ở bước '$Step'" }
}

function Get-Elements($Window) {
    $Window.FindAll("Descendants", [System.Windows.Automation.Condition]::TrueCondition)
}

function Stop-TaskManager {
    $old = Get-Process Taskmgr -ErrorAction SilentlyContinue
    if ($old) { $old | Stop-Process -Force; $old | Wait-Process -Timeout 20 }
}

function Get-Row($Window, $Name) {
    Get-Elements $Window | Where-Object {
        $_.Current.Name -eq $Name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.TreeItem"
    } | Select-Object -First 1
}

# Mở Task Manager, gọi $Action với cửa sổ rồi đóng.
function Use-TaskManager($Action) {
    $condition = New-Object System.Windows.Automation.PropertyCondition($auto::NameProperty, "Task Manager")
    try {
        # Có lúc Task Manager mở lên mà không hiện dòng nào, chờ thêm cũng không có; khi đó mở lại.
        foreach ($open in 1..3) {
            # Task Manager có thể chuyển sang một tiến trình khác, nên đóng theo tên; máy ảo này chỉ có một.
            Stop-TaskManager
            Start-Process taskmgr.exe -ArgumentList "/7", "/startup"
            foreach ($try in 1..40) {
                Start-Sleep -Milliseconds 500
                $window = $auto::RootElement.FindFirst("Children", $condition)
                if ($window -and -not ($names | Where-Object { -not (Get-Row $window $_) })) {
                    & $Action $window
                    return
                }
            }
            Write-Host "Task Manager chưa hiện đủ app mẫu (lần mở $open)."
        }
        throw "Task Manager không hiện đủ app mẫu sau 3 lần mở"
    } finally {
        Stop-TaskManager
    }
}

# Dòng của từng app và chữ trạng thái đứng ngay sau nó.
function Get-States($Window) {
    $states = @{}
    $current = $null
    foreach ($element in Get-Elements $Window) {
        $name = $element.Current.Name
        if ($element.Current.ControlType.ProgrammaticName -eq "ControlType.TreeItem") {
            $current = $name
        } elseif ($current -and $name -match "^(Enabled|Disabled)$") {
            $states[$current] = $name
        }
    }
    $states
}

function Assert-States($Want) {
    Use-TaskManager {
        param($window)
        # Task Manager điền dần từng dòng, nên chờ tới khi cả bốn app đều có chữ trạng thái.
        foreach ($try in 1..40) {
            $states = Get-States $window
            if (-not ($names | Where-Object { -not $states[$_] })) { break }
            Start-Sleep -Milliseconds 500
        }
        if ($states.Count -eq 0) {
            $seen = Get-Elements $window | Select-Object -First 80 | ForEach-Object { $_.Current.Name }
            Write-Host "Không đọc được dòng nào. Cửa sổ có: $($seen -join ' | ')"
        }
        foreach ($name in $names) {
            Write-Host "Task Manager: $name = $($states[$name])"
            if ($states[$name] -ne $Want) { throw "Task Manager không thấy $name là $Want" }
        }
    }
}

Invoke-App "la-bat"
Assert-States "Enabled"
Invoke-App "tat"
Assert-States "Disabled"
Invoke-App "bat"
Assert-States "Enabled"

# Chiều ngược lại: Task Manager tắt, QCTaskManager phải đọc đúng.
Use-TaskManager {
    param($window)
    foreach ($name in $names) {
        $row = Get-Row $window $name
        if (-not $row) { throw "Task Manager không còn dòng $name" }
        $row.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
        Start-Sleep -Milliseconds 700
        $button = Get-Elements $window | Where-Object { $_.Current.Name -eq "Disable" } | Select-Object -First 1
        if (-not $button) { throw "Task Manager không có nút Disable cho $name" }
        $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 700
    }
}
Invoke-App "la-tat"
Write-Host "Trạng thái khớp Task Manager ở cả hai chiều."
exit 0
