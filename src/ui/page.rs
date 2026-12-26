//! Trang chữ và nút có thanh cuộn, dùng cho tab Vì sao chậm và Tăng tốc.
//!
//! Dùng ô chữ và nút có sẵn của Windows để trình đọc màn hình và phím Tab đi qua được.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::SS_NOPREFIX;
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::{create_child, message_font, scale, scaled_message_font, send};

/// Kích thước ở 96 DPI.
pub const PADDING: i32 = 16;
pub const GAP: i32 = 4;
pub const BUTTON_HEIGHT: i32 = 26;
const LINE: i32 = 40;

pub struct Fonts {
    pub normal: HFONT,
    pub big: HFONT,
}

impl Fonts {
    pub fn new(dpi: i32) -> Self {
        Self {
            normal: message_font(dpi),
            big: scaled_message_font(dpi, 1.25),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: hai phông do ta tạo; các ô dùng chúng đã nhận phông khác hoặc đang bị huỷ.
        unsafe {
            let _ = DeleteObject(self.normal.into());
            let _ = DeleteObject(self.big.into());
        }
    }
}

pub fn create(
    parent: HWND,
    class: PCWSTR,
    title: PCWSTR,
    id: usize,
    window_proc: WNDPROC,
) -> Result<HWND> {
    // SAFETY: tên lớp là chuỗi tĩnh; `window_proc` có đúng chữ ký mà Windows yêu cầu.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: window_proc,
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // Theo tài liệu của WNDCLASSEXW: màu hệ thống phải cộng thêm 1.
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
    let window = create_child(parent, class, title, WS_VSCROLL | WS_CLIPCHILDREN, id)?;
    // SAFETY: cửa sổ vừa tạo; WS_EX_CONTROLPARENT để phím Tab đi vào các nút bên trong.
    unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, WS_EX_CONTROLPARENT.0 as isize) };
    Ok(window)
}

/// Ô chữ. Dấu `&` trong đó là chữ thường, không phải phím tắt.
pub fn label(window: HWND) -> Result<HWND> {
    let style = WINDOW_STYLE(SS_NOPREFIX.0);
    let label = create_child(window, w!("STATIC"), w!(""), style, 0)?;
    // SAFETY: ô vừa tạo; ô chữ không nhận phím Tab.
    unsafe {
        let style = GetWindowLongPtrW(label, GWL_STYLE) & !(WS_TABSTOP.0 as isize);
        SetWindowLongPtrW(label, GWL_STYLE, style);
    }
    Ok(label)
}

pub fn button(window: HWND, text: PCWSTR, id: usize) -> Result<HWND> {
    let style = WINDOW_STYLE(BS_PUSHBUTTON as u32);
    create_child(window, w!("BUTTON"), text, style, id)
}

pub fn set_font(control: HWND, font: HFONT) {
    send(control, WM_SETFONT, font.0 as usize, 0);
}

/// Chỗ của các ô cần hiện, theo toạ độ của trang, chưa trừ phần đã cuộn.
pub struct Layout {
    window: HWND,
    dpi: i32,
    /// Phần nhìn thấy được.
    area: RECT,
    places: Vec<(HWND, Option<String>, RECT)>,
    pub top: i32,
}

impl Layout {
    /// `None` khi cửa sổ chưa có chỗ để hiện.
    pub fn new(window: HWND, dpi: i32) -> Option<Self> {
        let mut area = RECT::default();
        // SAFETY: cửa sổ còn sống; `area` là biến cục bộ.
        let _ = unsafe { GetClientRect(window, &mut area) };
        let layout = Self {
            window,
            dpi,
            area,
            places: Vec::new(),
            top: scale(PADDING, dpi),
        };
        (layout.width() > 0 && area.bottom > 0).then_some(layout)
    }

    pub fn size(&self, value: i32) -> i32 {
        scale(value, self.dpi)
    }

    /// Bề ngang trừ lề hai bên.
    pub fn width(&self) -> i32 {
        self.area.right - self.size(PADDING) * 2
    }

    pub fn space(&mut self, value: i32) {
        self.top += self.size(value);
    }

    pub fn text(&mut self, control: HWND, text: String, font: HFONT, width: i32) {
        let height = height_of(self.window, font, &text, width);
        let place = at(self.size(PADDING), self.top, width, height);
        self.places.push((control, Some(text), place));
        self.top += height;
    }

    /// Nút ở mép phải, không làm dời `top`. Trả về mép dưới của nút.
    pub fn right_button(&mut self, control: HWND, top: i32, width: i32) -> i32 {
        let left = self.area.right - self.size(PADDING + width);
        self.button_at(control, left, top, width)
    }

    pub fn left_button(&mut self, control: HWND, width: i32) {
        self.top = self.button_at(control, self.size(PADDING), self.top, width);
    }

    fn button_at(&mut self, control: HWND, left: i32, top: i32, width: i32) -> i32 {
        let place = at(left, top, self.size(width), self.size(BUTTON_HEIGHT));
        self.places.push((control, None, place));
        place.bottom
    }

    /// Chỗ cuộn hợp lệ gần `scrolled` nhất.
    pub fn clamp(&self, scrolled: i32) -> i32 {
        scrolled.clamp(0, (self.total() - self.area.bottom).max(0))
    }

    fn total(&self) -> i32 {
        self.top + self.size(PADDING)
    }

    /// Cuộn từ `before` tới `scrolled`, đặt chữ và chỗ, giấu các ô còn lại của `all`. Chỉ động vào ô
    /// có thay đổi, để không nhấp nháy.
    pub fn apply(self, all: impl IntoIterator<Item = HWND>, before: i32, scrolled: i32) {
        if before != scrolled {
            // Dời cả trang một lần. Dời từng ô thì ô sau chép nhầm hình của ô trước vừa dời tới.
            // SAFETY: cửa sổ còn sống.
            unsafe {
                let flags = SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE;
                ScrollWindowEx(
                    self.window,
                    0,
                    before - scrolled,
                    None,
                    None,
                    None,
                    None,
                    flags,
                );
            }
        }
        for control in all {
            let shown = self.places.iter().find(|(shown, ..)| *shown == control);
            // SAFETY: các ô còn sống; chuỗi sống tới hết câu lệnh.
            unsafe {
                let Some((_, text, place)) = shown else {
                    let _ = ShowWindow(control, SW_HIDE);
                    continue;
                };
                if let Some(text) = text
                    && text_of(control) != *text
                {
                    let _ = SetWindowTextW(control, &HSTRING::from(text));
                }
                let mut now = RECT::default();
                let _ = GetWindowRect(control, &mut now);
                let mut corner = [POINT {
                    x: now.left,
                    y: now.top,
                }];
                MapWindowPoints(None, Some(self.window), &mut corner);
                let (width, height) = (place.right - place.left, place.bottom - place.top);
                let wanted = (place.left, place.top - scrolled, width, height);
                let old = (
                    corner[0].x,
                    corner[0].y,
                    now.right - now.left,
                    now.bottom - now.top,
                );
                if wanted != old {
                    // Không chép hình ở chỗ cũ, vì ô khác có thể đã đè lên đó.
                    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
                    let _ = SetWindowPos(control, None, wanted.0, wanted.1, width, height, flags);
                }
                let _ = ShowWindow(control, SW_SHOWNA);
            }
        }
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMax: self.total() - 1,
            nPage: self.area.bottom as u32,
            nPos: scrolled,
            ..Default::default()
        };
        // SAFETY: cửa sổ còn sống; `info` đã khai báo đúng kích thước.
        unsafe {
            SetScrollInfo(self.window, SB_VERT, &info, true);
            // Vẽ xong ngay, để lần cuộn sau không dời những phần chưa vẽ.
            let flags = RDW_UPDATENOW | RDW_ALLCHILDREN;
            let _ = RedrawWindow(Some(self.window), None, None, flags);
        }
    }
}

fn at(left: i32, top: i32, width: i32, height: i32) -> RECT {
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn text_of(control: HWND) -> String {
    // SAFETY: ô còn sống; vùng nhớ đủ chỗ cho cả ký tự kết thúc.
    unsafe {
        let mut units = vec![0u16; GetWindowTextLengthW(control).max(0) as usize + 1];
        let length = GetWindowTextW(control, &mut units) as usize;
        String::from_utf16_lossy(units.get(..length).unwrap_or_default())
    }
}

/// Chiều cao của đoạn chữ khi tự xuống dòng trong `width`.
fn height_of(window: HWND, font: HFONT, text: &str, width: i32) -> i32 {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() {
        return 0;
    }
    let mut area = at(0, 0, width, 0);
    // SAFETY: vùng vẽ được trả lại đúng một lần, sau khi đặt lại phông cũ; các biến là biến cục bộ.
    unsafe {
        let dc = GetDC(Some(window));
        let old = SelectObject(dc, font.into());
        let format = DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EXPANDTABS;
        DrawTextW(dc, &mut units, &mut area, format);
        SelectObject(dc, old);
        ReleaseDC(Some(window), dc);
    }
    area.bottom
}

/// Các thông điệp chung của trang. `scroll` nhận chỗ đang cuộn và trả về chỗ mới.
pub fn handle(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    dpi: i32,
    scroll: impl FnOnce(&dyn Fn(i32) -> i32),
) -> LRESULT {
    let line = scale(LINE, dpi);
    // SAFETY: Windows gọi hàm này với `window` hợp lệ.
    unsafe {
        match message {
            WM_SIZE => scroll(&|now| now),
            WM_CTLCOLORSTATIC => {
                let dc = HDC(wparam.0 as *mut _);
                SetTextColor(dc, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
                SetBkColor(dc, COLORREF(GetSysColor(COLOR_WINDOW)));
                return LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize);
            }
            WM_MOUSEWHEEL => {
                let is_up = ((wparam.0 >> 16) as i16) > 0;
                scroll(&|now| now.saturating_add(if is_up { -line } else { line }));
            }
            WM_VSCROLL => {
                let mut area = RECT::default();
                let _ = GetClientRect(window, &mut area);
                let place = ((wparam.0 >> 16) & 0xFFFF) as i32;
                scroll(&|now| match SCROLLBAR_COMMAND((wparam.0 & 0xFFFF) as i32) {
                    SB_LINEUP => now.saturating_sub(line),
                    SB_LINEDOWN => now.saturating_add(line),
                    SB_PAGEUP => now.saturating_sub(area.bottom),
                    SB_PAGEDOWN => now.saturating_add(area.bottom),
                    SB_THUMBTRACK => place,
                    _ => now,
                });
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}
