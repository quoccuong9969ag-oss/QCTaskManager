//! Bật COM cho luồng hiện tại.

use std::marker::PhantomData;

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// Giữ COM hoạt động trên luồng tạo ra nó, tự tắt khi hết dùng.
pub struct Com {
    started: bool,
    /// Phải tắt trên đúng luồng đã bật, nên không cho chuyển sang luồng khác.
    _same_thread: PhantomData<*const ()>,
}

impl Com {
    pub fn start() -> Self {
        // SAFETY: tham số dành riêng để trống; lần bật thành công được tắt đúng một lần ở `drop`.
        let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Self {
            started,
            _same_thread: PhantomData,
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.started {
            // SAFETY: đi cặp với lần bật thành công ở `start`, trên cùng luồng.
            unsafe { CoUninitialize() };
        }
    }
}
