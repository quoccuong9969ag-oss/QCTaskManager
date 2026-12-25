//! Các DLL nặng chỉ được nạp khi dùng tới, để cửa sổ hiện sớm hơn (danh sách ở `build.rs`).

use std::ffi::{CStr, c_char, c_void};

use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExA};
use windows::core::PCSTR;

/// `DelayLoadInfo` trong `delayimp.h`. Chỉ khai báo các trường đứng trước và gồm tên DLL.
#[repr(C)]
pub struct DelayLoadInfo {
    size: u32,
    descriptor: *const c_void,
    function: *const c_void,
    dll: *const c_char,
}

type Hook = unsafe extern "system" fn(u32, *const DelayLoadInfo) -> *mut c_void;

/// `dliNotePreLoadLibrary`: sắp nạp một DLL; trả về handle thì phần nạp mặc định bị bỏ qua.
const BEFORE_LOAD: u32 = 2;

/// Phần nạp mặc định tìm cả trong thư mục của app, nên DLL giả đặt cạnh file exe có thể được nạp.
/// Hàm này chỉ cho nạp từ System32.
unsafe extern "system" fn from_system32(event: u32, info: *const DelayLoadInfo) -> *mut c_void {
    if event != BEFORE_LOAD {
        return std::ptr::null_mut();
    }
    // SAFETY: linker gọi hàm này với `info` hợp lệ, và tên DLL là chuỗi tĩnh trong file exe.
    let loaded = unsafe {
        let name = CStr::from_ptr((*info).dll);
        LoadLibraryExA(
            PCSTR(name.as_ptr().cast()),
            None,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    match loaded {
        Ok(module) => module.0,
        // Windows bản được hỗ trợ luôn có các DLL này. Thiếu thì dừng, không để tìm ở nơi khác.
        Err(_) => std::process::abort(),
    }
}

/// Tên biến do linker quy định: https://learn.microsoft.com/cpp/build/reference/understanding-the-helper-function
#[unsafe(no_mangle)]
#[used]
#[allow(non_upper_case_globals)]
pub static __pfnDliNotifyHook2: Hook = from_system32;
