//! Vẽ một dòng của danh sách bằng GDI.

use windows::Win32::Foundation::{COLORREF, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, DC_BRUSH, DC_PEN, DRAW_TEXT_FORMAT, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DrawFocusRect, DrawTextW, FillRect,
    GetStockObject, GetSysColor, HBRUSH, HDC, Polyline, SelectObject, SetBkMode, SetDCBrushColor,
    SetDCPenColor, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{HIMAGELIST, ILD_TRANSPARENT, ImageList_Draw};

use super::scale;

pub const COLUMNS: usize = 4;

const fn rgb(red: u32, green: u32, blue: u32) -> COLORREF {
    COLORREF(red | green << 8 | blue << 16)
}

/// Nền của ô số, từ nhạt tới đậm. Số luôn được ghi kèm nên màu chỉ để nhìn nhanh.
const HEAT: [COLORREF; 5] = [
    rgb(0xFF, 0xF9, 0xE5),
    rgb(0xFF, 0xEF, 0xC2),
    rgb(0xFF, 0xDF, 0x8F),
    rgb(0xFF, 0xC4, 0x5C),
    rgb(0xFF, 0x9D, 0x4D),
];
const HEADING: COLORREF = rgb(0x00, 0x33, 0x99);
const SELECTED: COLORREF = rgb(0xCC, 0xE8, 0xFF);
/// Chữ trên nền màu của app. Nền của Windows thì dùng màu chữ của Windows.
const DARK: COLORREF = rgb(0, 0, 0);
const ARROW: COLORREF = rgb(0x60, 0x60, 0x60);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    None,
    Closed,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Selected,
    /// Đang chọn và danh sách đang nhận phím.
    Focused,
}

/// Mọi thứ cần để vẽ một dòng. Hai dòng bằng nhau thì trên màn hình cũng giống nhau.
#[derive(Clone, PartialEq, Eq)]
pub struct Cells {
    pub texts: [String; COLUMNS],
    /// Mức tô màu của ba cột số. `None` là dòng tiêu đề nhóm.
    pub levels: Option<[usize; COLUMNS - 1]>,
    pub arrow: Arrow,
    pub is_member: bool,
    /// Vị trí icon trong bộ icon.
    pub icon: Option<i32>,
}

/// Chỗ của mũi tên, icon và chữ trong cột tên, tính từ mép trái của dòng.
pub struct Layout {
    pub arrow_right: i32,
    icon: i32,
    text: i32,
    pub icon_size: i32,
    padding: i32,
}

impl Layout {
    pub fn new(dpi: i32) -> Self {
        let icon_size = scale(16, dpi);
        let arrow_right = scale(22, dpi);
        Self {
            arrow_right,
            icon: arrow_right,
            text: arrow_right + icon_size + scale(6, dpi),
            icon_size,
            padding: scale(6, dpi),
        }
    }
}

/// # Safety
/// `dc` và `icons` phải còn dùng được trong lúc gọi.
pub unsafe fn row(
    dc: HDC,
    row: RECT,
    widths: [i32; COLUMNS],
    layout: &Layout,
    icons: HIMAGELIST,
    cells: &Cells,
    mark: Mark,
) {
    let is_selected = mark != Mark::None;
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm. Bút, cọ và phông trong `dc` do Windows giữ
    // nên không phải huỷ; bút cũ được trả lại ở cuối.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
        let normal = COLORREF(GetSysColor(COLOR_WINDOWTEXT));
        let window = COLORREF(GetSysColor(COLOR_WINDOW));
        let is_heading = cells.levels.is_none();
        let mut left = row.left;
        for (column, width) in widths.into_iter().enumerate() {
            let cell = RECT {
                left,
                right: left + width,
                ..row
            };
            left = cell.right;
            let back = match (is_selected, cells.levels) {
                (true, _) => SELECTED,
                (false, Some(levels)) if column > 0 => HEAT[levels[column - 1].min(4)],
                _ => window,
            };
            fill(dc, cell, back);
            let ink = if back == window { normal } else { DARK };
            let mut text = cell;
            text.right -= layout.padding;
            let mut format = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            if column > 0 {
                text.left += layout.padding;
                format |= DT_RIGHT;
                SetTextColor(dc, ink);
            } else {
                let indent = if cells.is_member { layout.icon_size } else { 0 };
                text.left += match is_heading {
                    true => layout.padding,
                    false => layout.text + indent,
                };
                format |= DT_LEFT;
                SetTextColor(dc, if is_heading { HEADING } else { ink });
                arrow(dc, cell, layout, cells.arrow);
                if let Some(icon) = cells.icon {
                    let top = (cell.top + cell.bottom - layout.icon_size) / 2;
                    let at = cell.left + layout.icon + indent;
                    let _ = ImageList_Draw(icons, icon, dc, at, top, ILD_TRANSPARENT);
                }
            }
            draw_text(dc, &cells.texts[column], text, format);
        }
        let rest = RECT { left, ..row };
        if rest.left < rest.right {
            fill(dc, rest, if is_selected { SELECTED } else { window });
        }
        if mark == Mark::Focused {
            let _ = DrawFocusRect(dc, &row);
        }
        SelectObject(dc, old_pen);
    }
}

unsafe fn fill(dc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: `dc` còn dùng được; DC_BRUSH là cọ có sẵn của Windows.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &area, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

unsafe fn draw_text(dc: HDC, text: &str, mut area: RECT, format: DRAW_TEXT_FORMAT) {
    if text.is_empty() || area.left >= area.right {
        return;
    }
    let mut text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: `dc` còn dùng được; chữ và khung là biến cục bộ.
    unsafe { DrawTextW(dc, &mut text, &mut area, format) };
}

unsafe fn arrow(dc: HDC, cell: RECT, layout: &Layout, arrow: Arrow) {
    let half = layout.icon_size / 4;
    let x = cell.left + layout.arrow_right / 2;
    let y = (cell.top + cell.bottom) / 2;
    let point = |x, y| POINT { x, y };
    let points = match arrow {
        Arrow::None => return,
        Arrow::Closed => [
            point(x - half / 2, y - half),
            point(x + half / 2, y),
            point(x - half / 2, y + half + 1),
        ],
        Arrow::Open => [
            point(x - half, y - half / 2),
            point(x, y + half / 2),
            point(x + half + 1, y - half / 2 - 1),
        ],
    };
    // SAFETY: `dc` còn dùng được và đang giữ bút DC_PEN.
    unsafe {
        SetDCPenColor(dc, ARROW);
        let _ = Polyline(dc, &points);
    }
}
