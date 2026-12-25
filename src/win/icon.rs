//! Lấy icon của một file exe. Chỉ đọc.

use windows::Win32::Foundation::S_OK;
use windows::Win32::UI::Shell::{
    SHDefExtractIconW, SHGSI_ICON, SHGSI_SMALLICON, SHGetStockIconInfo, SHSTOCKICONINFO,
    SIID_APPLICATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CopyIcon, DestroyIcon, HICON, IDI_APPLICATION, LoadIconW,
};
use windows::core::HSTRING;

/// Icon tự huỷ khi hết dùng.
pub struct Icon(HICON);

// SAFETY: HICON là handle dùng chung cho cả tiến trình, không gắn với luồng tạo ra nó.
unsafe impl Send for Icon {}

impl Icon {
    pub fn handle(&self) -> HICON {
        self.0
    }

    /// Icon chung của Windows cho app không có icon riêng.
    pub fn generic() -> Option<Self> {
        let mut info = SHSTOCKICONINFO {
            cbSize: size_of::<SHSTOCKICONINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` đã khai báo đúng kích thước; icon trả về thuộc quyền sở hữu của ta.
        let stock = unsafe {
            SHGetStockIconInfo(SIID_APPLICATION, SHGSI_ICON | SHGSI_SMALLICON, &mut info)
        };
        if stock.is_ok() {
            return Some(Self(info.hIcon));
        }
        // SAFETY: icon có sẵn của Windows; bản sao thuộc quyền sở hữu của ta.
        let icon = unsafe { CopyIcon(LoadIconW(None, IDI_APPLICATION).ok()?) };
        icon.ok().map(Self)
    }

    pub fn of_file(path: &str, size: u32) -> Option<Self> {
        let mut icon = HICON::default();
        // SAFETY: `icon` là biến cục bộ hợp lệ. Hàm chỉ đọc tài nguyên, không chạy file.
        let result =
            unsafe { SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut icon), None, size) };
        (result == S_OK && !icon.is_invalid()).then_some(Self(icon))
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: icon do ta tạo và chỉ huỷ một lần.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn co_icon_chung_tren_luong_nen() {
        let has_icon = std::thread::spawn(|| Icon::generic().is_some()).join();
        assert!(has_icon.unwrap());
    }
}
