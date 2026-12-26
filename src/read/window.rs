//! Cửa sổ của các app đang mở và cửa sổ không phản hồi.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible,
    WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PCWSTR, Result, w};

pub struct Window {
    /// HWND của khung ngoài cùng.
    pub handle: isize,
    /// Sai khi đang có hộp thoại đè lên.
    pub is_enabled: bool,
    pub pid: u32,
    pub is_hung: bool,
}

/// Các cửa sổ mà người dùng thấy như một app đang mở.
pub fn open() -> Result<Vec<Window>> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `add` chỉ dùng `windows` trong lúc `EnumWindows` chạy.
    unsafe { EnumWindows(Some(add), LPARAM(&raw mut windows as isize)) }?;
    Ok(windows.into_iter().filter_map(describe).collect())
}

extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` là địa chỉ `windows` trong hàm `open`, còn sống và không ai khác đang dùng.
    unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
    true.into()
}

fn describe(window: HWND) -> Option<Window> {
    // SAFETY: các hàm chỉ hỏi thông tin; cửa sổ đã đóng thì chúng trả về lỗi hoặc 0.
    unsafe {
        let is_app = IsWindowVisible(window).as_bool()
            && GetWindow(window, GW_OWNER).is_err()
            && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
            && GetWindowTextLengthW(window) > 0
            && !is_cloaked(window);
        if !is_app {
            return None;
        }
        let owner = match class(window).as_str() {
            // Cửa sổ Windows dựng thay cho cửa sổ bị treo. Tên lớp: CHƯA XÁC MINH, sẽ kiểm tra khi
            // làm tab Tiến trình.
            // `Progman` là nền Desktop.
            "Ghost" | "Progman" => return None,
            // Khung của app Microsoft Store; app thật nằm trong cửa sổ con.
            "ApplicationFrameWindow" => FindWindowExW(
                Some(window),
                None,
                w!("Windows.UI.Core.CoreWindow"),
                PCWSTR::null(),
            )
            .ok()?,
            _ => window,
        };
        let mut pid = 0;
        GetWindowThreadProcessId(owner, Some(&mut pid));
        (pid != 0).then(|| Window {
            handle: window.0 as isize,
            is_enabled: IsWindowEnabled(window).as_bool(),
            pid,
            is_hung: IsHungAppWindow(owner).as_bool(),
        })
    }
}

/// Windows giấu cửa sổ của app Store đang ngủ và của màn hình ảo khác, dù chúng vẫn "hiện".
fn is_cloaked(window: HWND) -> bool {
    let mut value = 0u32;
    // SAFETY: `value` là biến cục bộ và được truyền kèm đúng kích thước.
    let result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut value).cast(),
            size_of::<u32>() as u32,
        )
    };
    result.is_ok() && value != 0
}

fn class(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: vùng nhớ còn sống trong lúc gọi.
    let length = unsafe { GetClassNameW(window, &mut buffer) } as usize;
    String::from_utf16_lossy(buffer.get(..length).unwrap_or_default())
}
