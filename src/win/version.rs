//! Kiểm tra phiên bản Windows.

use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// Windows 10 bản 2004.
const MIN_BUILD: u32 = 19041;

pub fn is_supported() -> bool {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` là vùng nhớ hợp lệ và đã khai báo đúng kích thước.
    let status = unsafe { RtlGetVersion(&mut info) };
    status.is_ok() && meets_minimum(info.dwMajorVersion, info.dwBuildNumber)
}

fn meets_minimum(major: u32, build: u32) -> bool {
    major >= 10 && build >= MIN_BUILD
}

#[cfg(test)]
mod tests {
    use super::meets_minimum;

    #[test]
    fn chap_nhan_tu_build_19041() {
        assert!(meets_minimum(10, 19041));
        assert!(meets_minimum(10, 19045)); // Windows 10 22H2
        assert!(meets_minimum(10, 22631)); // Windows 11
    }

    #[test]
    fn tu_choi_ban_cu() {
        assert!(!meets_minimum(10, 18363)); // Windows 10 1909
        assert!(!meets_minimum(6, 9600)); // Windows 8.1
    }
}
