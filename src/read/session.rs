//! Những người đang đăng nhập vào máy.

use windows::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTS_SESSION_INFOW, WTSActive, WTSEnumerateSessionsW, WTSFreeMemory,
    WTSQuerySessionInformationW, WTSUserName,
};
use windows::core::{PWSTR, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: u32,
    pub user: String,
    /// `false` là đã ngắt kết nối: app của người đó vẫn chạy nhưng không ai đang dùng.
    pub is_active: bool,
}

/// Bỏ các phiên không có người, như phiên của dịch vụ.
pub fn all() -> Result<Vec<Session>> {
    let (mut list, mut count) = (std::ptr::null_mut::<WTS_SESSION_INFOW>(), 0u32);
    // SAFETY: Windows cấp vùng nhớ gồm `count` cấu trúc; ta đọc xong mới giải phóng, đúng một lần.
    unsafe {
        WTSEnumerateSessionsW(None, 0, 1, &mut list, &mut count)?;
        let found = std::slice::from_raw_parts(list, count as usize)
            .iter()
            .filter_map(|item| {
                Some(Session {
                    id: item.SessionId,
                    user: user(item.SessionId)?,
                    is_active: item.State == WTSActive,
                })
            })
            .collect();
        WTSFreeMemory(list.cast());
        Ok(found)
    }
}

/// `None` khi phiên không có người đăng nhập.
pub fn user(session: u32) -> Option<String> {
    let (mut text, mut size) = (PWSTR::null(), 0u32);
    // SAFETY: Windows cấp chuỗi kết thúc bằng 0; ta đọc xong mới giải phóng, đúng một lần.
    let name = unsafe {
        WTSQuerySessionInformationW(None, session, WTSUserName, &mut text, &mut size).ok()?;
        let name = crate::win::text(text);
        WTSFreeMemory(text.0.cast());
        name
    };
    (!name.is_empty()).then_some(name)
}

/// Phiên mà QCTaskManager đang chạy.
pub fn own() -> Option<u32> {
    let mut session = 0;
    // SAFETY: `session` là biến cục bộ.
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.ok()?;
    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_duoc_phien() {
        let own = own().unwrap();
        for session in all().unwrap() {
            assert!(!session.user.is_empty());
        }
        // Phiên 0 chỉ có dịch vụ.
        assert!(own == 0 || user(own).is_some());
        assert_eq!(user(0), None);
    }
}
