//! Cửa sổ chính. Giai đoạn 0 chỉ có cửa sổ trống.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH, UpdateWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

const CLASS_NAME: PCWSTR = w!("QCTaskManagerMain");
const TITLE: PCWSTR = w!("QCTaskManager");

/// Kích thước ở 96 DPI.
const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;
const MIN_WIDTH: i32 = 480;
const MIN_HEIGHT: i32 = 320;
const BASE_DPI: i32 = 96;

/// Mở cửa sổ chính và chạy tới khi người dùng đóng.
pub fn run() -> Result<()> {
    // SAFETY: các con trỏ truyền vào là hằng chuỗi tĩnh hoặc biến cục bộ còn sống khi gọi;
    // `window_proc` có đúng chữ ký mà Windows yêu cầu.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: app_icon(instance, SM_CXICON),
            hIconSm: app_icon(instance, SM_CXSMICON),
            // Theo tài liệu của WNDCLASSEXW: màu hệ thống phải cộng thêm 1.
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            None,
            None,
            Some(instance),
            None,
        )?;
        let dpi = GetDpiForWindow(window) as i32;
        let _ = SetWindowPos(
            window,
            None,
            0,
            0,
            scale(WIDTH, dpi),
            scale(HEIGHT, dpi),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = UpdateWindow(window);
        message_loop()
    }
}

pub fn show_error(text: &str) {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | MB_ICONERROR);
    }
}

fn scale(value: i32, dpi: i32) -> i32 {
    value * dpi / BASE_DPI
}

/// Icon trong file exe (`build.rs` đặt mã 1), đúng cỡ theo màn hình.
fn app_icon(instance: HINSTANCE, metric: SYSTEM_METRICS_INDEX) -> HICON {
    // Quy ước MAKEINTRESOURCE: mã tài nguyên được truyền dưới dạng con trỏ.
    let id = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: `id` là mã số, Windows không đọc nó như con trỏ.
    unsafe {
        let size = GetSystemMetrics(metric);
        LoadImageW(Some(instance), id, IMAGE_ICON, size, size, LR_SHARED)
            .map_or(HICON::default(), |handle| HICON(handle.0))
    }
}

fn message_loop() -> Result<()> {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` là biến cục bộ hợp lệ trong suốt vòng lặp.
        unsafe {
            match GetMessageW(&mut message, None, 0, 0).0 {
                -1 => return Err(Error::from_thread()),
                0 => return Ok(()),
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows gọi hàm này với `window` hợp lệ. Với từng thông điệp bên dưới,
    // `lparam` trỏ tới đúng cấu trúc nêu trong tài liệu và còn sống trong lúc xử lý.
    unsafe {
        match message {
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(window) as i32;
                info.ptMinTrackSize.x = scale(MIN_WIDTH, dpi);
                info.ptMinTrackSize.y = scale(MIN_HEIGHT, dpi);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let area = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    window,
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scale;

    #[test]
    fn doi_kich_thuoc_theo_dpi() {
        assert_eq!(scale(800, 96), 800);
        assert_eq!(scale(800, 144), 1200);
    }
}
