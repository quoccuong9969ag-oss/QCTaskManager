//! Tab Hiệu năng: các mục ở cột trái, biểu đồ và số của mục đang chọn ở bên phải.

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VK_DOWN, VK_END, VK_HOME, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::draw::{SELECTED, fill, rgb};
use super::{list, message_font, processes, scale};
use crate::model::performance::{self, Chart, History, Id, Item, Sample, Unit, WINDOW};
use crate::model::text;
use crate::read::performance::Focus;

const CLASS: PCWSTR = w!("QCTaskManagerPerformance");

/// Kích thước ở 96 DPI.
const SIDE_WIDTH: i32 = 220;
const ENTRY_HEIGHT: i32 = 56;
const MINI_WIDTH: i32 = 56;
const PADDING: i32 = 8;
const FIGURE_WIDTH: i32 = 150;
const FIGURE_HEIGHT: i32 = 40;
const HEAD_HEIGHT: i32 = 34;
const LINE_HEIGHT: i32 = 18;
const MIN_CHART_HEIGHT: i32 = 50;

const GRID_COLUMNS: i32 = 6;
const GRID_ROWS: i32 = 4;

struct Pane {
    window: HWND,
    dpi: i32,
    font: HFONT,
    big_font: HFONT,
    items: Vec<Item>,
    history: History,
    selected: Id,
    /// Số mục đã cuộn qua ở cột trái.
    scrolled: usize,
    is_stale: bool,
    /// Chữ cho trình đọc màn hình.
    spoken: String,
}

impl Drop for Pane {
    fn drop(&mut self) {
        // SAFETY: hai phông do ta tạo và không còn được chọn vào vùng vẽ nào.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.big_font.into());
        }
    }
}

thread_local! {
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
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(pane_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
    let window = super::create_child(parent, CLASS, w!("Hiệu năng"), WINDOW_STYLE(0), id)?;
    PANE.set(Some(Pane {
        window,
        dpi,
        font: HFONT::default(),
        big_font: HFONT::default(),
        items: Vec::new(),
        history: History::default(),
        selected: Id::Cpu,
        scrolled: 0,
        is_stale: false,
        spoken: String::new(),
    }));
    apply_dpi(dpi);
    Ok(window)
}

pub fn stop() {
    drop(PANE.take());
}

pub fn apply_dpi(dpi: i32) {
    let mut fonts = (message_font(dpi), super::scaled_message_font(dpi, 1.6));
    with(|pane| {
        pane.dpi = dpi;
        std::mem::swap(&mut pane.font, &mut fonts.0);
        std::mem::swap(&mut pane.big_font, &mut fonts.1);
    });
    for font in [fonts.0, fonts.1] {
        if !font.is_invalid() {
            // SAFETY: phông cũ do ta tạo và không còn được dùng.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
    redraw();
}

pub fn on_tick(sample: &Sample) {
    let items = performance::items(sample);
    let is_changed = with(|pane| {
        pane.history.add(sample.at, &items);
        pane.items = items;
        // Ổ đĩa hay card mạng đang xem vừa được rút ra.
        let is_lost = pane.items.iter().all(|item| item.id != pane.selected);
        if is_lost && !sample.is_first {
            pane.selected = Id::Cpu;
        }
        is_lost && !sample.is_first
    });
    if is_changed == Some(true) {
        focus();
    }
    speak();
    redraw();
}

pub fn on_activate() {
    if with(|pane| pane.is_stale) == Some(true) {
        redraw();
    }
}

fn redraw() {
    let Some(window) = with(|pane| pane.window) else {
        return;
    };
    let is_stale = list::is_out_of_sight(window);
    with(|pane| pane.is_stale = is_stale);
    if !is_stale {
        // SAFETY: cửa sổ còn sống.
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    }
}

/// Mục đang chọn được đặt làm chữ của cửa sổ, để trình đọc màn hình đọc được.
fn speak() {
    let changed = with(|pane| {
        let item = pane.items.iter().find(|item| item.id == pane.selected)?;
        let mut spoken = format!("{} {}", item.title, item.brief);
        for (name, value) in &item.figures {
            spoken.push_str(&format!("; {name}: {value}"));
        }
        (spoken != pane.spoken).then(|| {
            pane.spoken.clone_from(&spoken);
            (pane.window, spoken)
        })
    });
    if let Some(Some((window, spoken))) = changed {
        // SAFETY: cửa sổ còn sống; chuỗi sống tới hết câu lệnh.
        let _ = unsafe { SetWindowTextW(window, &HSTRING::from(spoken)) };
    }
}

/// Báo cho luồng đọc biết mục nào đang mở.
pub fn focus() {
    let focus = match with(|pane| pane.selected) {
        Some(Id::Memory) => Focus::Memory,
        Some(Id::Gpu) => Focus::Gpu,
        _ => Focus::Other,
    };
    processes::focus(focus);
}

/// Chọn mục thứ `index`, cuộn cột trái cho thấy mục đó.
fn select(index: usize) {
    let is_changed = with(|pane| {
        let Some(item) = pane.items.get(index) else {
            return false;
        };
        let is_changed = pane.selected != item.id;
        pane.selected = item.id;
        let page = pane.page();
        pane.scrolled = pane.scrolled.clamp((index + 1).saturating_sub(page), index);
        is_changed
    });
    if is_changed == Some(true) {
        focus();
        speak();
        redraw();
    }
}

fn scroll(by: isize) {
    with(|pane| {
        let most = pane.items.len().saturating_sub(pane.page());
        pane.scrolled = pane.scrolled.saturating_add_signed(by).min(most);
    });
    redraw();
}

impl Pane {
    /// Số mục hiện đủ ở cột trái.
    fn page(&self) -> usize {
        let mut area = RECT::default();
        // SAFETY: cửa sổ còn sống; `area` là biến cục bộ.
        let _ = unsafe { GetClientRect(self.window, &mut area) };
        (area.bottom / scale(ENTRY_HEIGHT, self.dpi)).max(1) as usize
    }
}

extern "system" fn pane_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows gọi hàm này với `window` hợp lệ.
    unsafe {
        match message {
            WM_ERASEBKGND => LRESULT(1), // Mỗi lần vẽ đều phủ kín.
            WM_PAINT => {
                paint(window);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let _ = SetFocus(Some(window));
                let (x, y) = (
                    i32::from(lparam.0 as i16),
                    i32::from((lparam.0 >> 16) as i16),
                );
                let clicked = with(|pane| {
                    let is_inside = x < scale(SIDE_WIDTH, pane.dpi) && y >= 0;
                    let row = y / scale(ENTRY_HEIGHT, pane.dpi);
                    is_inside.then_some(pane.scrolled + row as usize)
                });
                if let Some(index) = clicked.flatten() {
                    select(index);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let is_up = ((wparam.0 >> 16) as i16) > 0;
                scroll(if is_up { -1 } else { 1 });
                LRESULT(0)
            }
            WM_GETDLGCODE => LRESULT(DLGC_WANTARROWS as isize),
            WM_KEYDOWN => {
                let place = with(|pane| {
                    let at = pane.items.iter().position(|item| item.id == pane.selected);
                    (at.unwrap_or(0), pane.items.len().saturating_sub(1))
                });
                if let Some((at, last)) = place {
                    match wparam.0 as u16 {
                        key if key == VK_UP.0 => select(at.saturating_sub(1)),
                        key if key == VK_DOWN.0 => select((at + 1).min(last)),
                        key if key == VK_HOME.0 => select(0),
                        key if key == VK_END.0 => select(last),
                        _ => {}
                    }
                }
                LRESULT(0)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                let _ = InvalidateRect(Some(window), None, false);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// Vẽ hết vào một ảnh đệm rồi đưa lên màn hình một lần, để không nháy.
fn paint(window: HWND) {
    let mut info = PAINTSTRUCT::default();
    let mut area = RECT::default();
    // SAFETY: cửa sổ còn sống; ảnh đệm và vùng vẽ tạm được trả lại đủ ở cuối khối.
    unsafe {
        let screen = BeginPaint(window, &mut info);
        let _ = GetClientRect(window, &mut area);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, area.right.max(1), area.bottom.max(1));
        let old = SelectObject(memory, bitmap.into());
        let saved = SaveDC(memory);
        let has_focus = GetFocus() == window;
        with(|pane| draw(memory, area, pane, has_focus));
        let _ = RestoreDC(memory, saved);
        let _ = BitBlt(
            screen,
            0,
            0,
            area.right,
            area.bottom,
            Some(memory),
            0,
            0,
            SRCCOPY,
        );
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        let _ = EndPaint(window, &info);
    }
}

fn color(id: Id) -> COLORREF {
    match id {
        Id::Cpu => rgb(0x1F, 0x6F, 0xB5),
        Id::Memory => rgb(0x7A, 0x3F, 0xA0),
        Id::Disk(_) => rgb(0x3C, 0x8D, 0x2F),
        Id::Network(_) => rgb(0xA8, 0x56, 0x1B),
        Id::Gpu => rgb(0x1B, 0x84, 0x84),
    }
}

/// Pha `ink` vào nền, `share` phần trăm.
fn mix(ink: COLORREF, back: COLORREF, share: u32) -> COLORREF {
    let part = |shift: u32| {
        let (ink, back) = (ink.0 >> shift & 0xFF, back.0 >> shift & 0xFF);
        ((ink * share + back * (100 - share)) / 100) << shift
    };
    COLORREF(part(0) | part(8) | part(16))
}

/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
unsafe fn draw(dc: HDC, area: RECT, pane: &Pane, has_focus: bool) {
    let size = |value| scale(value, pane.dpi);
    let padding = size(PADDING);
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm; hai phông do `pane` giữ.
    unsafe {
        let back = COLORREF(GetSysColor(COLOR_WINDOW));
        let ink = COLORREF(GetSysColor(COLOR_WINDOWTEXT));
        fill(dc, area, back);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, ink);
        SelectObject(dc, pane.font.into());
        let side = size(SIDE_WIDTH).min(area.right / 2);
        for (row, item) in pane.items.iter().skip(pane.scrolled).enumerate() {
            let top = row as i32 * size(ENTRY_HEIGHT);
            if top >= area.bottom {
                break;
            }
            let entry = RECT {
                left: 0,
                top,
                right: side,
                bottom: top + size(ENTRY_HEIGHT),
            };
            let is_selected = item.id == pane.selected;
            if is_selected {
                fill(dc, entry, SELECTED);
                SetTextColor(dc, COLORREF(0));
            }
            let mini = RECT {
                left: padding,
                top: top + padding,
                right: padding + size(MINI_WIDTH),
                bottom: entry.bottom - padding,
            };
            if let Some(chart) = item.charts.first() {
                plot(dc, mini, pane, item.id, 0, chart, false);
            }
            let line = |index: i32| RECT {
                left: mini.right + padding,
                top: mini.top + index * size(LINE_HEIGHT),
                right: side - padding / 2,
                bottom: mini.top + (index + 1) * size(LINE_HEIGHT),
            };
            text_in(dc, &item.title, line(0), DT_LEFT);
            // Card mạng có hai số nên phần dưới có thể dài hai dòng.
            let brief = RECT {
                bottom: entry.bottom,
                ..line(1)
            };
            let mut units: Vec<u16> = item.brief.encode_utf16().collect();
            let mut brief = brief;
            let format = DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS;
            if !units.is_empty() {
                DrawTextW(dc, &mut units, &mut brief, format);
            }
            SetTextColor(dc, ink);
            if is_selected && has_focus {
                let _ = DrawFocusRect(dc, &entry);
            }
        }
        let edge = RECT {
            left: side,
            right: side + 1,
            ..area
        };
        fill(dc, edge, mix(ink, back, 20));
        let Some(item) = pane.items.iter().find(|item| item.id == pane.selected) else {
            return;
        };
        let main = RECT {
            left: side + padding * 2,
            top: padding / 2,
            right: area.right - padding * 2,
            bottom: area.bottom - padding / 2,
        };
        if main.right <= main.left {
            return;
        }
        // Tên mục và tên thiết bị.
        SelectObject(dc, pane.big_font.into());
        let head = RECT {
            bottom: main.top + size(HEAD_HEIGHT),
            ..main
        };
        text_in(dc, &item.title, head, DT_LEFT);
        let taken = width_of(dc, &item.title) + padding * 2;
        SelectObject(dc, pane.font.into());
        let device = RECT {
            left: (head.left + taken).min(head.right),
            ..head
        };
        text_in(dc, &item.device, device, DT_RIGHT);
        // Các số nằm dưới cùng, biểu đồ chiếm phần còn lại.
        let columns = ((main.right - main.left) / size(FIGURE_WIDTH)).max(1);
        let rows = (item.figures.len() as i32 + columns - 1) / columns;
        let figures_top = main.bottom - rows * size(FIGURE_HEIGHT);
        let count = item.charts.len().max(1) as i32;
        let least = size(MIN_CHART_HEIGHT + LINE_HEIGHT * 2);
        let height = ((figures_top - head.bottom) / count).max(least);
        for (index, chart) in item.charts.iter().enumerate() {
            let top = head.bottom + index as i32 * height;
            let area = RECT {
                top,
                bottom: top + height,
                ..main
            };
            chart_with_labels(dc, area, pane, item.id, index, chart);
        }
        let figures_top = figures_top.max(head.bottom + count * height);
        let faint = mix(ink, back, 65);
        for (index, (name, value)) in item.figures.iter().enumerate() {
            let (column, row) = (index as i32 % columns, index as i32 / columns);
            let left = main.left + column * size(FIGURE_WIDTH);
            let top = figures_top + row * size(FIGURE_HEIGHT);
            let cell = |line: i32| RECT {
                left,
                top: top + line * size(LINE_HEIGHT),
                right: left + size(FIGURE_WIDTH) - padding,
                bottom: top + (line + 1) * size(LINE_HEIGHT),
            };
            SetTextColor(dc, faint);
            text_in(dc, name, cell(0), DT_LEFT);
            SetTextColor(dc, ink);
            text_in(dc, value, cell(1), DT_LEFT);
        }
    }
}

/// Biểu đồ kèm tên, chú thích từng đường, mức cao nhất và khoảng thời gian.
///
/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
unsafe fn chart_with_labels(dc: HDC, area: RECT, pane: &Pane, id: Id, index: usize, chart: &Chart) {
    let line = scale(LINE_HEIGHT, pane.dpi);
    let show = |value: f64| match chart.unit {
        Unit::Percent => text::percent(Some(value)),
        Unit::Bytes => text::speed(value),
        Unit::Bits => text::bit_rate(value),
    };
    let head = RECT {
        bottom: area.top + line,
        ..area
    };
    let body = RECT {
        top: head.bottom,
        bottom: area.bottom - line,
        ..area
    };
    let foot = RECT {
        top: body.bottom,
        ..area
    };
    let mut title = chart.title.clone();
    if chart.lines.len() > 1 {
        let lines: Vec<String> = chart
            .lines
            .iter()
            .enumerate()
            .map(|(index, (name, _))| match index {
                0 => format!("{name}: nét liền"),
                _ => format!("{name}: nét đứt"),
            })
            .collect();
        title = format!("{title} ({})", lines.join(", "));
    }
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm.
    unsafe {
        text_in(dc, &title, head, DT_LEFT);
        text_in(
            dc,
            &show(pane.history.top(id, index, chart)),
            head,
            DT_RIGHT,
        );
        plot(dc, body, pane, id, index, chart, true);
        text_in(dc, &format!("{WINDOW} giây"), foot, DT_LEFT);
        text_in(dc, "Bây giờ", foot, DT_RIGHT);
    }
}

/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
unsafe fn plot(
    dc: HDC,
    area: RECT,
    pane: &Pane,
    id: Id,
    index: usize,
    chart: &Chart,
    has_grid: bool,
) {
    let (width, height) = (area.right - area.left - 1, area.bottom - area.top - 1);
    if width < 2 || height < 2 {
        return;
    }
    let ink = color(id);
    let top = pane.history.top(id, index, chart);
    let point = |(x, value): (f64, f64)| POINT {
        x: area.left + (x * f64::from(width)).round() as i32,
        y: area.bottom - 1 - (value / top * f64::from(height)).round() as i32,
    };
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm; bút tạo ở đây được bỏ chọn trước khi huỷ, và
    // vùng cắt được trả lại ở cuối.
    unsafe {
        let saved = SaveDC(dc);
        let back = COLORREF(GetSysColor(COLOR_WINDOW));
        fill(dc, area, back);
        IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
        SelectObject(dc, GetStockObject(DC_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        let line = |points: &[POINT]| {
            let _ = Polyline(dc, points);
        };
        let segments: Vec<Vec<Vec<POINT>>> = (0..chart.lines.len())
            .map(|line| {
                let segments = pane.history.segments(id, index, line);
                let points = segments.into_iter();
                points.map(|s| s.into_iter().map(point).collect()).collect()
            })
            .collect();
        // Tô phần dưới đường đầu tiên.
        let light = mix(ink, back, 15);
        SetDCPenColor(dc, light);
        SetDCBrushColor(dc, light);
        for segment in segments.iter().take(1).flatten() {
            if let (Some(first), Some(last)) = (segment.first(), segment.last()) {
                let mut shape = segment.clone();
                shape.push(POINT {
                    y: area.bottom,
                    ..*last
                });
                shape.push(POINT {
                    y: area.bottom,
                    ..*first
                });
                let _ = Polygon(dc, &shape);
            }
        }
        if has_grid {
            SetDCPenColor(dc, mix(ink, back, 25));
            for column in 1..GRID_COLUMNS {
                let x = area.left + width * column / GRID_COLUMNS;
                line(&[POINT { x, y: area.top }, POINT { x, y: area.bottom }]);
            }
            for row in 1..GRID_ROWS {
                let y = area.top + height * row / GRID_ROWS;
                line(&[POINT { x: area.left, y }, POINT { x: area.right, y }]);
            }
        }
        SetDCPenColor(dc, ink);
        for (index, segments) in segments.iter().enumerate() {
            // Đường thứ hai là nét đứt, để không phải phân biệt bằng màu.
            let dotted = (index > 0).then(|| CreatePen(PS_DOT, 1, ink));
            if let Some(pen) = dotted {
                SelectObject(dc, pen.into());
            }
            for segment in segments {
                line(segment);
            }
            SelectObject(dc, GetStockObject(DC_PEN));
            if let Some(pen) = dotted {
                let _ = DeleteObject(pen.into());
            }
        }
        let (right, bottom) = (area.right - 1, area.bottom - 1);
        let corner = |x, y| POINT { x, y };
        line(&[
            corner(area.left, area.top),
            corner(right, area.top),
            corner(right, bottom),
            corner(area.left, bottom),
            corner(area.left, area.top),
        ]);
        let _ = RestoreDC(dc, saved);
    }
}

/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
unsafe fn text_in(dc: HDC, text: &str, mut area: RECT, align: DRAW_TEXT_FORMAT) {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    if text.is_empty() || area.left >= area.right {
        return;
    }
    let format = align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm; chữ và khung là biến cục bộ.
    unsafe { DrawTextW(dc, &mut text, &mut area, format) };
}

/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
unsafe fn width_of(dc: HDC, text: &str) -> i32 {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm; `size` là biến cục bộ.
    let _ = unsafe { GetTextExtentPoint32W(dc, &text, &mut size) };
    size.cx
}
