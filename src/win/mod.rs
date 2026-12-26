//! Bọc các lời gọi Windows dùng chung.

pub mod com;
#[cfg(target_env = "msvc")]
mod delay_load;
pub mod elevation;
pub mod event;
pub mod file_info;
pub mod handle;
pub mod icon;
pub mod link;
pub mod registry;
pub mod startup;
pub mod version;

use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::core::PWSTR;

/// Thư mục Windows, như `C:\Windows`.
pub fn windows_folder() -> Option<String> {
    let mut buffer = [0u16; 260];
    // SAFETY: `buffer` còn sống trong lúc gọi và độ dài được truyền theo lát cắt.
    let length = unsafe { GetWindowsDirectoryW(Some(&mut buffer)) } as usize;
    (length > 0).then(|| buffer.get(..length).map(String::from_utf16_lossy))?
}

/// Đọc chuỗi Windows trả về; con trỏ rỗng thì cho chuỗi rỗng.
///
/// # Safety
/// `text` phải rỗng, hoặc trỏ tới chuỗi UTF-16 kết thúc bằng 0 còn sống trong lúc gọi.
pub unsafe fn text(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: theo điều kiện của hàm này.
    String::from_utf16_lossy(unsafe { text.as_wide() })
}
