//! Danh sách ảo dạng bảng, chỉ vẽ lại ô có chữ thay đổi. Dùng cho các tab không gộp nhóm.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::thread::LocalKey;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::core::PWSTR;

use super::draw::{self, Mark};
use super::{actions, list, processes, scale, send};

const PADDING: i32 = 6;
const ROW_HEIGHT: i32 = 22;

pub struct Column {
    pub title: &'static str,
    /// Ở 96 DPI. Cột cuối lấy phần còn lại nếu còn chỗ.
    pub width: i32,
    pub is_number: bool,
}

impl Column {
    pub const fn new(title: &'static str, width: i32, is_number: bool) -> Self {
        Self {
            title,
            width,
            is_number,
        }
    }
}

pub trait Line: 'static {
    type Key: Clone + PartialEq;
    fn key(&self) -> Self::Key;
    fn text(&self, column: usize) -> String;

    /// Chiều tăng dần. Cột số phải tự so theo số.
    fn compare(&self, other: &Self, column: usize) -> Ordering {
        by_text(self, other, column)
    }
}

pub fn by_text<T: Line + ?Sized>(a: &T, b: &T, column: usize) -> Ordering {
    let lower = |line: &T| line.text(column).to_lowercase();
    lower(a).cmp(&lower(b))
}

pub struct Table<T: Line> {
    list: HWND,
    columns: &'static [Column],
    dpi: i32,
    pub rows: Vec<T>,
    /// Mọi dòng của nhịp gần nhất, kể cả dòng bị ô tìm lọc đi. Chỉ có khi dùng `fill`.
    all: Vec<T>,
    pub sort: usize,
    pub descending: bool,
    selected: Option<T::Key>,
    /// Đang tự chuyển lựa chọn theo dòng, không phải người dùng chọn.
    is_moving: bool,
    /// Chữ đang có trên màn hình, từ dòng `shown_from`.
    shown: Vec<Vec<String>>,
    shown_from: usize,
    is_stale: bool,
    /// Bộ ảnh rỗng, chỉ để đặt chiều cao dòng.
    spacer: HIMAGELIST,
}

impl<T: Line> Drop for Table<T> {
    fn drop(&mut self) {
        // SAFETY: bộ ảnh do ta tạo; danh sách dùng nó đang bị huỷ và không tự huỷ bộ ảnh.
        let _ = unsafe { ImageList_Destroy(Some(self.spacer)) };
    }
}

/// Chỗ giữ bảng của một tab. Không gửi thông điệp Windows trong lúc đang mượn.
pub type Slot<T> = LocalKey<RefCell<Option<Table<T>>>>;

pub fn with<T: Line, R>(
    slot: &'static Slot<T>,
    action: impl FnOnce(&mut Table<T>) -> R,
) -> Option<R> {
    slot.with(|table| table.try_borrow_mut().ok()?.as_mut().map(action))
}

/// Gắn bảng vào danh sách vừa tạo.
pub fn start<T: Line>(slot: &'static Slot<T>, list: HWND, columns: &'static [Column], dpi: i32) {
    let extended = LVS_EX_FULLROWSELECT as isize;
    send(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        extended as usize,
        extended,
    );
    for (index, column) in columns.iter().enumerate() {
        let mut title: Vec<u16> = column.title.encode_utf16().chain([0]).collect();
        let info = LVCOLUMNW {
            mask: LVCF_FMT | LVCF_TEXT,
            fmt: if column.is_number {
                LVCFMT_RIGHT
            } else {
                LVCFMT_LEFT
            },
            pszText: PWSTR(title.as_mut_ptr()),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, index, &raw const info as isize);
    }
    slot.set(Some(Table {
        list,
        columns,
        dpi,
        rows: Vec::new(),
        all: Vec::new(),
        sort: 0,
        descending: false,
        selected: None,
        is_moving: false,
        shown: Vec::new(),
        shown_from: 0,
        is_stale: false,
        spacer: HIMAGELIST::default(),
    }));
    apply_dpi(slot, dpi);
    show_sort(slot);
}

pub fn apply_dpi<T: Line>(slot: &'static Slot<T>, dpi: i32) {
    // SAFETY: không truyền con trỏ; bộ ảnh được bảng giữ và huỷ.
    let mut spacer = unsafe { ImageList_Create(1, scale(ROW_HEIGHT, dpi), ILC_COLOR32, 1, 1) };
    let new = spacer;
    let Some((list, columns)) = with(slot, |table| {
        table.dpi = dpi;
        table.shown.clear();
        std::mem::swap(&mut table.spacer, &mut spacer);
        (table.list, table.columns)
    }) else {
        return;
    };
    send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, new.0);
    for (index, column) in columns.iter().enumerate() {
        send(
            list,
            LVM_SETCOLUMNWIDTH,
            index,
            scale(column.width, dpi) as isize,
        );
    }
    if !spacer.is_invalid() {
        // SAFETY: bộ ảnh cũ không còn danh sách nào dùng.
        let _ = unsafe { ImageList_Destroy(Some(spacer)) };
    }
}

/// Đặt mũi tên sắp xếp ở đầu cột.
fn show_sort<T: Line>(slot: &'static Slot<T>) {
    let Some((list, columns, sort, descending)) = with(slot, |table| {
        (table.list, table.columns, table.sort, table.descending)
    }) else {
        return;
    };
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _);
    for (index, column) in columns.iter().enumerate() {
        let align = if column.is_number {
            HDF_RIGHT
        } else {
            HDF_LEFT
        };
        let arrow = match (index == sort, descending) {
            (false, _) => HEADER_CONTROL_FORMAT_FLAGS(0),
            (true, true) => HDF_SORTDOWN,
            (true, false) => HDF_SORTUP,
        };
        let item = HDITEMW {
            mask: HDI_FORMAT,
            fmt: HEADER_CONTROL_FORMAT_FLAGS(HDF_STRING.0 | align.0 | arrow.0),
            ..Default::default()
        };
        send(header, HDM_SETITEMW, index, &raw const item as isize);
    }
}

pub fn selected<T: Line, R>(slot: &'static Slot<T>, read: impl FnOnce(&T) -> R) -> Option<R> {
    with(slot, |table| {
        let key = table.selected.as_ref()?;
        table.rows.iter().find(|row| row.key() == *key).map(read)
    })
    .flatten()
}

/// Chữ của cả dòng đang chọn, các cột cách nhau bằng tab.
pub fn selected_line<T: Line>(slot: &'static Slot<T>) -> Option<String> {
    let columns = with(slot, |table| table.columns.len())?;
    selected(slot, |row| {
        let texts: Vec<String> = (0..columns).map(|column| row.text(column)).collect();
        texts.join("\t")
    })
}

/// Chỗ mở thực đơn khi dùng bàn phím, theo toạ độ màn hình.
pub fn selected_place<T: Line>(slot: &'static Slot<T>) -> POINT {
    let mut place = POINT::default();
    if let Some((list, edge)) = with(slot, |table| (table.list, scale(PADDING * 3, table.dpi))) {
        if let Some(area) = list::selected(list).and_then(|row| list::row_area(list, row)) {
            place = POINT {
                x: area.left.max(0) + edge,
                y: area.bottom,
            };
        }
        // SAFETY: danh sách còn sống; `place` là biến cục bộ.
        let _ = unsafe { ClientToScreen(list, &mut place) };
    }
    place
}

/// Thay toàn bộ dòng, đã sắp xếp sẵn. Trả về `true` nếu dòng đang chọn vừa mất.
pub fn set_rows<T: Line>(slot: &'static Slot<T>, rows: Vec<T>) -> bool {
    let Some((list, is_resized, selected, is_lost)) = with(slot, |table| {
        let is_resized = rows.len() != table.rows.len();
        table.rows = rows;
        let selected = table
            .selected
            .as_ref()
            .and_then(|key| table.rows.iter().position(|row| row.key() == *key));
        let is_lost = table.selected.is_some() && selected.is_none();
        if is_lost {
            table.selected = None;
        }
        if is_resized {
            table.is_moving = true;
        }
        (table.list, is_resized, selected, is_lost)
    }) else {
        return false;
    };
    if is_resized {
        let flags = (LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL) as isize;
        let count = with(slot, |table| table.rows.len()).unwrap_or(0);
        send(list, LVM_SETITEMCOUNT, count, flags);
    }
    if list::selected(list) != selected {
        with(slot, |table| table.is_moving = true);
        list::select(list, selected);
    }
    with(slot, |table| table.is_moving = false);
    repaint(slot);
    is_lost
}

/// Số liệu mới của một tab để bảng tự lọc và sắp xếp.
pub fn fill<T: Line + Clone>(slot: &'static Slot<T>, rows: Vec<T>) {
    with(slot, |table| table.all = rows);
    arrange(slot);
    // Dòng đang chọn có thể vừa đổi trạng thái.
    actions::update();
}

/// Lọc theo ô tìm, sắp xếp rồi vẽ phần thay đổi.
pub fn arrange<T: Line + Clone>(slot: &'static Slot<T>) {
    let search = processes::search_text();
    let search = search.trim();
    let Some(rows) = with(slot, |table| {
        let columns = 0..table.columns.len();
        let has_text = |row: &&T| {
            let mut texts = columns.clone().map(|column| row.text(column));
            search.is_empty() || texts.any(|text| text.to_lowercase().contains(search))
        };
        let mut rows: Vec<T> = table.all.iter().filter(has_text).cloned().collect();
        rows.sort_by(|a, b| {
            let order = a.compare(b, table.sort).then_with(|| by_text(a, b, 0));
            if table.descending {
                order.reverse()
            } else {
                order
            }
        });
        rows
    }) else {
        return;
    };
    if set_rows(slot, rows) {
        processes::update_actions();
    }
}

/// Xử lý thông báo của bảng dùng `fill`.
///
/// # Safety
/// `lparam` phải là con trỏ mà danh sách gửi kèm `WM_NOTIFY`.
pub unsafe fn on_own_notify<T: Line + Clone>(slot: &'static Slot<T>, lparam: LPARAM) -> LRESULT {
    // SAFETY: cùng điều kiện với hàm này.
    let (result, event) = unsafe { on_notify(slot, lparam) };
    match event {
        Event::None => {}
        Event::Selected => actions::on_selection(),
        Event::Sorted => arrange(slot),
    }
    result
}

/// So từng ô đang nhìn thấy với những gì đã vẽ, chỉ yêu cầu vẽ lại ô khác.
fn repaint<T: Line>(slot: &'static Slot<T>) {
    let Some((list, columns)) = with(slot, |table| (table.list, table.columns.len())) else {
        return;
    };
    if list::is_out_of_sight(list) {
        with(slot, |table| table.is_stale = true);
        return;
    }
    let top = send(list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
    let page = send(list, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize + 1;
    let Some((changed, gone)) = with(slot, |table| {
        table.is_stale = false;
        let end = (top + page).min(table.rows.len());
        let new: Vec<Vec<String>> = table.rows[top.min(end)..end]
            .iter()
            .map(|row| (0..columns).map(|column| row.text(column)).collect())
            .collect();
        let old = std::mem::replace(&mut table.shown, new);
        let old_from = std::mem::replace(&mut table.shown_from, top);
        let mut changed: Vec<(usize, Vec<usize>)> = Vec::new();
        for (index, new) in table.shown.iter().enumerate() {
            let row = top + index;
            let old = row.checked_sub(old_from).and_then(|index| old.get(index));
            let different: Vec<usize> = (0..columns)
                .filter(|&column| old.is_none_or(|old| old[column] != new[column]))
                .collect();
            if !different.is_empty() {
                changed.push((row, different));
            }
        }
        let old_end = old_from + old.len();
        (changed, (old_end > end).then_some(end))
    }) else {
        return;
    };
    for (row, columns) in changed {
        for column in columns {
            if let Some(area) = cell_area(list, row, column) {
                list::invalidate(list, area);
            }
        }
    }
    if let Some(row) = gone {
        list::erase_below(list, row);
    }
}

/// Cửa sổ vừa hiện lại sau khi bị che.
pub fn on_activate<T: Line>(slot: &'static Slot<T>) {
    if with(slot, |table| table.is_stale) == Some(true) {
        repaint(slot);
    }
}

fn cell_area(list: HWND, row: usize, column: usize) -> Option<RECT> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        top: column as i32,
        ..Default::default()
    };
    if send(list, LVM_GETSUBITEMRECT, row, &raw mut area as isize) == 0 {
        return None;
    }
    if column == 0 {
        // Với cột đầu, Windows trả về khung của cả dòng.
        area.right = area.left + send(list, LVM_GETCOLUMNWIDTH, 0, 0) as i32;
    }
    Some(area)
}

pub enum Event {
    None,
    /// Người dùng chọn dòng khác.
    Selected,
    /// Người dùng đổi cách sắp xếp; bên gọi phải sắp lại các dòng.
    Sorted,
}

/// # Safety
/// `lparam` phải là con trỏ mà danh sách gửi kèm `WM_NOTIFY`.
pub unsafe fn on_notify<T: Line>(slot: &'static Slot<T>, lparam: LPARAM) -> (LRESULT, Event) {
    let mut event = Event::None;
    // SAFETY: theo điều kiện của hàm này, `lparam` trỏ tới cấu trúc ứng với từng mã thông báo.
    unsafe {
        let header = &*(lparam.0 as *const NMHDR);
        let list = header.hwndFrom;
        match header.code {
            LVN_GETDISPINFOW => {
                let item = &mut (*(lparam.0 as *mut NMLVDISPINFOW)).item;
                let text = with(slot, |table| {
                    let row = table.rows.get(usize::try_from(item.iItem).ok()?)?;
                    Some(row.text(item.iSubItem as usize))
                });
                list::write_text(item, &text.flatten().unwrap_or_default());
            }
            LVN_COLUMNCLICK => {
                let column = (*(lparam.0 as *const NMLISTVIEW)).iSubItem as usize;
                with(slot, |table| {
                    table.descending = match table.sort == column {
                        true => !table.descending,
                        // Cột số thì xem dòng lớn nhất trước.
                        false => table.columns.get(column).is_some_and(|c| c.is_number),
                    };
                    table.sort = column;
                });
                show_sort(slot);
                event = Event::Sorted;
            }
            LVN_ITEMCHANGED => {
                let row = list::selected(list);
                let is_changed = with(slot, |table| {
                    if table.is_moving {
                        return false;
                    }
                    let key = row.and_then(|row| table.rows.get(row)).map(Line::key);
                    let is_changed = key != table.selected;
                    table.selected = key;
                    is_changed
                });
                if is_changed == Some(true) {
                    event = Event::Selected;
                }
            }
            NM_CUSTOMDRAW => {
                let info = &*(lparam.0 as *const NMLVCUSTOMDRAW);
                return (LRESULT(custom_draw(slot, list, info) as isize), event);
            }
            _ => {}
        }
    }
    (LRESULT(0), event)
}

/// # Safety
/// `info` phải là cấu trúc danh sách gửi kèm `NM_CUSTOMDRAW`.
unsafe fn custom_draw<T: Line>(slot: &'static Slot<T>, list: HWND, info: &NMLVCUSTOMDRAW) -> u32 {
    let draw = &info.nmcd;
    match draw.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => {
            let row = draw.dwItemSpec;
            let (Some(area), Some(columns)) =
                (list::row_area(list, row), with(slot, |table| table.columns))
            else {
                return CDRF_DODEFAULT;
            };
            let cells: Vec<RECT> = (0..columns.len())
                .filter_map(|column| cell_area(list, row, column))
                .collect();
            // SAFETY: hàm chỉ hỏi thông tin.
            let has_focus = unsafe { GetFocus() } == list;
            let is_drawn = with(slot, |table| {
                let line = table.rows.get(row)?;
                let mark = match (table.selected.as_ref() == Some(&line.key()), has_focus) {
                    (false, _) => Mark::None,
                    (true, false) => Mark::Selected,
                    (true, true) => Mark::Focused,
                };
                let texts = cells.iter().zip(columns).enumerate();
                let texts = texts
                    .map(|(index, (cell, column))| (*cell, line.text(index), column.is_number));
                // SAFETY: `hdc` do Windows đưa và còn dùng được.
                unsafe { draw::plain_row(draw.hdc, area, texts, scale(PADDING, table.dpi), mark) };
                Some(())
            });
            match is_drawn.flatten() {
                Some(()) => CDRF_SKIPDEFAULT,
                None => CDRF_DODEFAULT,
            }
        }
        _ => CDRF_DODEFAULT,
    }
}
