# Tam thoi: doc tai lieu chinh sach co san trong Windows va thu tam dung cap nhat. Chi tren may ao GitHub.
if (-not $env:GITHUB_ACTIONS) { throw "Chi chay tren GitHub Actions" }
$ErrorActionPreference = "Continue"
"--- ADMX"
Select-String -Path "$env:windir\PolicyDefinitions\WindowsUpdate.admx" -Pattern "PauseQuality" -Context 3, 3 | Select-Object -First 8 | Out-String -Width 220
Get-Content "$env:windir\PolicyDefinitions\GameDVR.admx" | Select-Object -Last 25
Select-String -Path "$env:windir\PolicyDefinitions\en-US\WindowsUpdate.adml" -Pattern "Pause Quality|35 days|yyyy" | Select-Object -First 12 | Out-String -Width 400
"--- Nguon"; powercfg /l
"--- Hieu ung"; Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize | Format-List
Get-ItemProperty "HKCU:\Control Panel\Desktop" UserPreferencesMask | Format-List
"--- Bao ve nhan"
Get-CimInstance -ClassName Win32_DeviceGuard -Namespace root\Microsoft\Windows\DeviceGuard | Format-List *
reg query HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard /s
reg query HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceGuard /s
"--- Game Bar"; Get-AppxPackage -AllUsers Microsoft.XboxGamingOverlay | Format-List Name, Version; Test-Path "$env:windir\System32\GameBarPresenceWriter.exe"; Test-Path "$env:windir\System32\bcastdvr.exe"
"--- Tam dung cap nhat"
$policy = "HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate"
$state = "HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UpdatePolicy\Settings"
"chinh sach cu:"; reg query HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate /s
"dich vu: $(Get-Service wuauserv | Select-Object -ExpandProperty Status), $((Get-Service wuauserv).StartType)"
"trang thai cu:"; reg query HKLM\SOFTWARE\Microsoft\WindowsUpdate\UpdatePolicy /s
if (-not (Test-Path $policy)) { New-Item $policy | Out-Null }
Set-Service wuauserv -StartupType Manual; Start-Service wuauserv
New-ItemProperty $policy -Name PauseQualityUpdatesStartTime -PropertyType String -Value (Get-Date).AddDays(-28).ToString("yyyy-MM-dd") -Force | Out-Null
UsoClient.exe StartScan; Start-Sleep 45
"sau khi ghi va quet:"; reg query HKLM\SOFTWARE\Microsoft\WindowsUpdate\UpdatePolicy /s
