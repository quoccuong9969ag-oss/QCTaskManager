//! Tab Vì sao chậm: mỗi kết luận là một khối chữ kèm nút mở app đó ở tab Tiến trình.
//!
//! Dùng ô chữ và nút có sẵn của Windows để trình đọc màn hình và phím Tab đi qua được.

use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::{create_child, message_font, processes, scale, scaled_message_font, send};
use crate::model::diagnose::{Finding, Report};
use crate::model::performance::uptime;

const CLASS: PCWSTR = w!("QCTaskManagerSlow");
/// Bằng số kết luận tối đa của phần chẩn đoán.
const BLOCKS: usize = 4;
const ID_BUTTON: usize = 1;

/// Kích thước ở 96 DPI.
const PADDING: i32 = 16;
const GAP: i32 = 4;
const BUTTON_WIDTH: i32 = 120;
const BUTTON_HEIGHT: i32 = 26;
const LINE: i32 = 40;

#[derive(Clone, Copy)]
struct Block {
    title: HWND,
    text: HWND,
    button: HWND,
}

struct Pane {
    window: HWND,
    dpi: i32,
    font: HFONT,
    big_font: HFONT,
    heading: HWND,
    blocks: [Block; BLOCKS],
    footer: HWND,
    report: Option<Report>,
    scrolled: i32,
}

impl Drop for Pane {
    fn drop(&mut self) {
        // SAFETY: hai phông do ta tạo; các ô dùng chúng đang bị huỷ.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.big_font.into());
        }
    }
}

thread_local! {
    /// Không gửi thông điệp Windows trong lúc đang mượn.
    static PANE: RefCell<Option<Pane>> = const { RefCell::new(None) };
}

fn with<R>(action: impl FnOnce(&mut Pane) -> R) -> Option<R> {
    PANE.with(|pane| pane.try_borrow_mut().ok()?.as_mut().map(action))
}

pub fn create(parent: HWND, id: usize, dpi: i32) -> Result<HWND> {
    // SAFETY: tên lớp là chuỗi tĩnh; `pane_proc` có đúng chữ ký mà Windows yêu cầu.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(pane_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // Theo tài liệu của WNDCLASSEXW: màu hệ thống phải cộng thêm 1.
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
    let window = create_child(
        parent,
        CLASS,
        w!("Vì sao chậm"),
        WS_VSCROLL | WS_CLIPCHILDREN,
        id,
    )?;
    // SAFETY: cửa sổ vừa tạo; WS_EX_CONTROLPARENT để phím Tab đi vào các nút bên trong.
    unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, WS_EX_CONTROLPARENT.0 as isize) };
    let label = || {
        let label = create_child(window, w!("STATIC"), w!(""), WINDOW_STYLE(SS_NOPREFIX), 0)?;
        // SAFETY: ô vừa tạo; ô chữ không nhận phím Tab.
        unsafe {
            let style = GetWindowLongPtrW(label, GWL_STYLE) & !(WS_TABSTOP.0 as isize);
            SetWindowLongPtrW(label, GWL_STYLE, style);
        }
        Ok::<_, windows::core::Error>(label)
    };
    let block = |index: usize| {
        Ok::<_, windows::core::Error>(Block {
            title: label()?,
            text: label()?,
            button: create_child(
                window,
                w!("BUTTON"),
                w!("Xem tiến trình"),
                WINDOW_STYLE(BS_PUSHBUTTON as u32),
                ID_BUTTON + index,
            )?,
        })
    };
    let pane = Pane {
        window,
        dpi,
        font: HFONT::default(),
        big_font: HFONT::default(),
        heading: label()?,
        blocks: [block(0)?, block(1)?, block(2)?, block(3)?],
        footer: label()?,
        report: None,
        scrolled: 0,
    };
    PANE.set(Some(pane));
    apply_dpi(dpi);
    Ok(window)
}

/// `SS_NOPREFIX`: dấu `&` trong tên app là chữ thường, không phải phím tắt.
const SS_NOPREFIX: u32 = windows::Win32::System::SystemServices::SS_NOPREFIX.0;

pub fn stop() {
    drop(PANE.take());
}

pub fn apply_dpi(dpi: i32) {
    let mut fonts = (message_font(dpi), scaled_message_font(dpi, 1.25));
    let Some((small, big, blocks, heading, footer)) = with(|pane| {
        pane.dpi = dpi;
        std::mem::swap(&mut pane.font, &mut fonts.0);
        std::mem::swap(&mut pane.big_font, &mut fonts.1);
        (
            pane.font,
            pane.big_font,
            pane.blocks,
            pane.heading,
            pane.footer,
        )
    }) else {
        // Tab chưa được mở lần nào.
        for font in [fonts.0, fonts.1] {
            // SAFETY: phông vừa tạo và chưa ai dùng.
            let _ = unsafe { DeleteObject(font.into()) };
        }
        return;
    };
    let set = |control, font: HFONT| send(control, WM_SETFONT, font.0 as usize, 0);
    for block in blocks {
        set(block.title, big);
        set(block.text, small);
        set(block.button, small);
    }
    set(heading, big);
    set(footer, small);
    for font in [fonts.0, fonts.1] {
        if !font.is_invalid() {
            // SAFETY: phông cũ do ta tạo và không còn ô nào dùng.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
    arrange();
}

/// Kết quả chẩn đoán mới. Tab chưa mở thì không làm gì.
pub fn on_report(report: &Report) {
    let is_new = with(|pane| {
        let is_new = pane.report.as_ref() != Some(report);
        if is_new {
            pane.report = Some(report.clone());
        }
        is_new
    });
    if is_new == Some(true) {
        arrange();
    }
}

fn heading(report: Option<&Report>) -> &'static str {
    match report {
        Some(report) if report.is_paused => {
            "Đang tạm dừng làm mới nên không chẩn đoán. Mở Xem, Tốc độ làm mới để chạy lại."
        }
        Some(report) if !report.findings.is_empty() => "Những thứ đang làm chậm máy",
        Some(report) if !report.is_measuring => "Không thấy gì đang làm chậm máy",
        _ => "Đang đo, cần khoảng 10 giây...",
    }
}

fn block_text(finding: &Finding) -> String {
    match finding.culprit.is_empty() {
        true => finding.advice.clone(),
        false => format!("{}\n{}", finding.culprit, finding.advice),
    }
}

fn footer(report: Option<&Report>) -> String {
    let Some(report) = report.filter(|report| !report.is_paused) else {
        return String::new();
    };
    let mut lines: Vec<String> = report
        .reminders
        .iter()
        .map(|reminder| format!("(i) {reminder}"))
        .collect();
    if !report.unread.is_empty() {
        lines.push(format!("Không đọc được: {}.", report.unread.join(", ")));
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    // Không ghi giây, để dòng này không phải vẽ lại ở mỗi nhịp.
    let time = uptime(report.uptime);
    let time = time.rsplit_once(':').map_or(&*time, |(time, _)| time);
    lines.push(format!("Máy đã chạy {time} (giờ:phút)."));
    lines.push(
        "Phần này không xét mạng chậm, máy nóng và card đồ họa, vì chưa đo được chắc chắn."
            .to_owned(),
    );
    lines.join("\n")
}

/// Đặt chữ và chỗ cho mọi ô. Chỉ động vào ô có thay đổi, để không nhấp nháy.
fn arrange() {
    let Some((window, dpi, fonts, controls, report, scrolled)) = with(|pane| {
        (
            pane.window,
            pane.dpi,
            (pane.font, pane.big_font),
            (pane.heading, pane.blocks, pane.footer),
            pane.report.clone(),
            pane.scrolled,
        )
    }) else {
        return;
    };
    let size = |value| scale(value, dpi);
    let mut area = RECT::default();
    // SAFETY: cửa sổ còn sống; `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(window, &mut area) };
    let width = area.right - size(PADDING) * 2;
    if width <= 0 || area.bottom <= 0 {
        return;
    }
    let (heading_label, blocks, footer_label) = controls;
    let report = report.as_ref();
    // Các ô cần hiện: ô, chữ, chỗ (theo toạ độ của trang, chưa trừ phần đã cuộn).
    let mut places: Vec<(HWND, Option<String>, RECT)> = Vec::new();
    let mut top = size(PADDING);
    let mut add = |control, text: String, font, width: i32, top: &mut i32| {
        let height = height_of(window, font, &text, width);
        places.push((control, Some(text), at(size(PADDING), *top, width, height)));
        *top += height;
    };
    let title = heading(report).to_owned();
    add(heading_label, title, fonts.1, width, &mut top);
    top += size(PADDING);
    let findings = report.map_or(&[][..], |report| &report.findings);
    let mut buttons = Vec::new();
    for (finding, block) in findings.iter().zip(blocks) {
        let left = width - size(BUTTON_WIDTH) - size(PADDING);
        let start = top;
        let title = format!("(!) {}", finding.title);
        add(block.title, title, fonts.1, left, &mut top);
        top += size(GAP);
        add(block.text, block_text(finding), fonts.0, left, &mut top);
        if finding.app.is_some() {
            let left = area.right - size(PADDING + BUTTON_WIDTH);
            let place = at(left, start, size(BUTTON_WIDTH), size(BUTTON_HEIGHT));
            buttons.push((block.button, None, place));
            top = top.max(place.bottom);
        }
        top += size(PADDING);
    }
    add(footer_label, footer(report), fonts.0, width, &mut top);
    places.extend(buttons);
    let total = top + size(PADDING);
    let scrolled = scrolled.clamp(0, (total - area.bottom).max(0));
    with(|pane| pane.scrolled = scrolled);

    let all = [heading_label, footer_label].into_iter().chain(
        blocks
            .into_iter()
            .flat_map(|block| [block.title, block.text, block.button]),
    );
    for control in all {
        let shown = places.iter().find(|(shown, ..)| *shown == control);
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
            let mut corner = [windows::Win32::Foundation::POINT {
                x: now.left,
                y: now.top,
            }];
            MapWindowPoints(None, Some(window), &mut corner);
            let (width, height) = (place.right - place.left, place.bottom - place.top);
            let wanted = (place.left, place.top - scrolled, width, height);
            let old = (
                corner[0].x,
                corner[0].y,
                now.right - now.left,
                now.bottom - now.top,
            );
            if wanted != old {
                let _ = MoveWindow(control, wanted.0, wanted.1, width, height, true);
            }
            let _ = ShowWindow(control, SW_SHOWNA);
        }
    }
    let info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMax: total - 1,
        nPage: area.bottom as u32,
        nPos: scrolled,
        ..Default::default()
    };
    // SAFETY: cửa sổ còn sống; `info` đã khai báo đúng kích thước.
    unsafe { SetScrollInfo(window, SB_VERT, &info, true) };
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

fn scroll_by(change: i32) {
    with(|pane| pane.scrolled = pane.scrolled.saturating_add(change));
    arrange();
}

extern "system" fn pane_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let line = with(|pane| scale(LINE, pane.dpi)).unwrap_or(LINE);
    // SAFETY: Windows gọi hàm này với `window` hợp lệ.
    unsafe {
        match message {
            WM_SIZE => {
                arrange();
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => {
                let dc = HDC(wparam.0 as *mut _);
                SetTextColor(
                    dc,
                    windows::Win32::Foundation::COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                );
                SetBkColor(
                    dc,
                    windows::Win32::Foundation::COLORREF(GetSysColor(COLOR_WINDOW)),
                );
                LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
            }
            WM_COMMAND => {
                let index = (wparam.0 & 0xFFFF).wrapping_sub(ID_BUTTON);
                let app: Option<Arc<str>> =
                    with(|pane| pane.report.as_ref()?.findings.get(index)?.app.clone()).flatten();
                if let Some(app) = app.filter(|_| wparam.0 >> 16 == BN_CLICKED as usize) {
                    processes::reveal(app);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let is_up = ((wparam.0 >> 16) as i16) > 0;
                scroll_by(if is_up { -line } else { line });
                LRESULT(0)
            }
            WM_VSCROLL => {
                let mut area = RECT::default();
                let _ = GetClientRect(window, &mut area);
                let place = ((wparam.0 >> 16) & 0xFFFF) as i32;
                match SCROLLBAR_COMMAND((wparam.0 & 0xFFFF) as i32) {
                    SB_LINEUP => scroll_by(-line),
                    SB_LINEDOWN => scroll_by(line),
                    SB_PAGEUP => scroll_by(-area.bottom),
                    SB_PAGEDOWN => scroll_by(area.bottom),
                    SB_THUMBTRACK => {
                        with(|pane| pane.scrolled = place);
                        arrange();
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}
