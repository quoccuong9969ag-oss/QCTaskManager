//! Handle tự đóng khi hết dùng.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

pub struct Handle(HANDLE);

impl Handle {
    /// Nhận quyền giữ `handle`; không ai khác được đóng nó.
    pub fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    /// Mở tiến trình chỉ để hỏi thông tin.
    pub fn of_process(pid: u32) -> windows::core::Result<Self> {
        // SAFETY: không truyền con trỏ; handle trả về được giữ và đóng ở đây.
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.map(Self)
    }

    pub fn get(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: handle hợp lệ và chỉ đóng một lần.
        let _ = unsafe { CloseHandle(self.0) };
    }
}
