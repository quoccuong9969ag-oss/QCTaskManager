//! Các lệnh dùng chung cho danh sách ảo.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::send;

pub fn style() -> WINDOW_STYLE {
    let list = LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS;
    // Bộ ảnh do app giữ, danh sách không được tự huỷ.
    WINDOW_STYLE(list | LVS_SHAREIMAGELISTS)
}

pub fn selected(list: HWND) -> Option<usize> {
    let from = usize::MAX; // -1: tìm từ đầu.
    usize::try_from(send(list, LVM_GETNEXTITEM, from, LVNI_SELECTED as isize)).ok()
}

/// Bỏ chọn hết rồi chọn `row`.
pub fn select(list: HWND, row: Option<usize>) {
    let mask = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
    let mut item = LVITEMW {
        stateMask: mask,
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, usize::MAX, &raw const item as isize);
    if let Some(row) = row {
        item.state = mask;
        send(list, LVM_SETITEMSTATE, row, &raw const item as isize);
    }
}

pub fn row_area(list: HWND, row: usize) -> Option<RECT> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    (send(list, LVM_GETITEMRECT, row, &raw mut area as isize) != 0).then_some(area)
}

pub fn invalidate(list: HWND, area: RECT) {
    // SAFETY: danh sách còn sống; `area` là biến cục bộ.
    let _ = unsafe { InvalidateRect(Some(list), Some(&area), false) };
}

/// Xoá chỗ của các dòng cuối vừa mất; `count` là số dòng còn lại.
pub fn erase_below(list: HWND, count: usize) {
    let mut area = RECT::default();
    // SAFETY: danh sách còn sống; `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(list, &mut area) };
    if let Some(last) = count.checked_sub(1).and_then(|row| row_area(list, row)) {
        area.top = last.bottom;
    }
    // SAFETY: danh sách còn sống; cần xoá nền vì không còn dòng nào vẽ lên đó.
    let _ = unsafe { InvalidateRect(Some(list), Some(&area), true) };
}

/// Trả chữ của một ô cho Windows, gồm cả trình đọc màn hình và các công cụ hỗ trợ.
///
/// # Safety
/// `item` phải là cấu trúc danh sách gửi kèm `LVN_GETDISPINFOW`.
pub unsafe fn write_text(item: &mut LVITEMW, text: &str) {
    if !item.mask.contains(LVIF_TEXT) || item.cchTextMax <= 0 {
        return;
    }
    let room = item.cchTextMax as usize - 1;
    let units: Vec<u16> = text.encode_utf16().take(room).chain([0]).collect();
    // SAFETY: vùng nhớ có `cchTextMax` ký tự và `units` không dài hơn thế.
    unsafe {
        item.pszText
            .0
            .copy_from_nonoverlapping(units.as_ptr(), units.len());
    }
}

/// Cửa sổ chứa `control` đang thu nhỏ hoặc bị che kín, hoặc `control` thuộc tab không mở.
pub fn is_out_of_sight(control: HWND) -> bool {
    // SAFETY: các hàm chỉ hỏi thông tin.
    unsafe {
        let window = GetAncestor(control, GA_ROOT);
        IsIconic(window).as_bool() || !IsWindowVisible(control).as_bool() || is_covered(window)
    }
}

/// Cửa sổ đang dùng che kín cửa sổ này. Che bằng nhiều cửa sổ ghép lại thì không nhận ra; khi đó app
/// chỉ vẽ thừa chứ không sai.
fn is_covered(window: HWND) -> bool {
    let bounds = |window: HWND| {
        let mut area = RECT::default();
        // SAFETY: `area` là biến cục bộ và được truyền kèm đúng kích thước.
        unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut area).cast(),
                size_of::<RECT>() as u32,
            )
        }
        .ok()
        .map(|()| area)
    };
    // SAFETY: các hàm chỉ hỏi thông tin.
    let front = unsafe {
        let front = GetForegroundWindow();
        let style = |window| GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        // Cửa sổ có thể trong suốt thì không coi là che.
        if front.is_invalid()
            || front == window
            || style(window) & WS_EX_TOPMOST.0 != 0
            || style(front) & (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 != 0
            || !IsWindowVisible(front).as_bool()
            || IsIconic(front).as_bool()
        {
            return false;
        }
        front
    };
    match (bounds(window), bounds(front)) {
        (Some(own), Some(front)) => {
            front.left <= own.left
                && front.top <= own.top
                && front.right >= own.right
                && front.bottom >= own.bottom
        }
        _ => false,
    }
}
