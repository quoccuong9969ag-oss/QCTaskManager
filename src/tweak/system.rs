//! Máy này có gói nguồn, Game Bar và bảo vệ nhân không. Chỉ đọc.

use windows::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemCodeIntegrityInformation,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::{FindPackagesByPackageFamily, PACKAGE_FILTER_HEAD};
use windows::Win32::System::Power::{ACCESS_SCHEME, PowerEnumerate};
use windows::Win32::System::WindowsProgramming::{
    CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED, SYSTEM_CODEINTEGRITY_INFORMATION,
};
use windows::core::{GUID, w};

/// Gói Hiệu năng cao có sẵn: <https://learn.microsoft.com/windows/win32/power/power-policy-settings>
pub const HIGH_PERFORMANCE: &str = "8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C";

/// Máy có thể không có gói này, nhất là máy tính xách tay đời mới.
pub fn has_high_performance() -> bool {
    let mut index = 0;
    loop {
        let mut id = GUID::zeroed();
        let mut size = size_of::<GUID>() as u32;
        // SAFETY: `size` là đúng số byte của `id`.
        let status = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                index,
                Some((&raw mut id).cast()),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return false;
        }
        if format!("{id:?}") == HIGH_PERFORMANCE {
            return true;
        }
        index += 1;
    }
}

/// `None` khi không đọc được.
pub fn has_game_bar() -> Option<bool> {
    let (mut count, mut length) = (0, 0);
    // SAFETY: không đưa vùng nhớ nào, Windows chỉ trả về số gói và độ dài cần.
    let status = unsafe {
        FindPackagesByPackageFamily(
            w!("Microsoft.XboxGamingOverlay_8wekyb3d8bbwe"),
            PACKAGE_FILTER_HEAD,
            &mut count,
            None,
            &mut length,
            None,
            None,
        )
    };
    matches!(status, ERROR_SUCCESS | ERROR_INSUFFICIENT_BUFFER).then_some(count > 0)
}

/// Bảo vệ nhân đang chạy thật, không phải chỉ được bật trong cài đặt. `None` khi không đọc được.
/// <https://learn.microsoft.com/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation>
pub fn is_memory_integrity_on() -> Option<bool> {
    let mut info = SYSTEM_CODEINTEGRITY_INFORMATION {
        Length: size_of::<SYSTEM_CODEINTEGRITY_INFORMATION>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` là biến cục bộ, truyền kèm đúng kích thước.
    let status = unsafe {
        NtQuerySystemInformation(
            SystemCodeIntegrityInformation,
            (&raw mut info).cast(),
            info.Length,
            std::ptr::null_mut(),
        )
    };
    let is_on = info.CodeIntegrityOptions & CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED != 0;
    status.is_ok().then_some(is_on)
}
