//! Tab Tiến trình: danh sách ảo, chỉ vẽ lại ô có chữ hoặc màu thay đổi.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{ClientToScreen, DeleteObject, HFONT, InvalidateRect};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, VK_LEFT, VK_RIGHT, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PWSTR, Result};

use super::details::{Detail, Details, Request};
use super::draw::{self, Arrow, COLUMNS, Cells, Layout, Mark};
use super::{Controls, actions, message_font, scale, send};
use crate::act::Target;
use crate::model::list::{self, Column, Id, Item, Kind, Row, SECTIONS, Title, View};
use crate::model::text;
use crate::read::system;
use crate::read::worker::{Tick, Worker};

/// Độ rộng ba cột số ở 96 DPI. Cột tên lấy phần còn lại.
const NUMBER_WIDTHS: [i32; COLUMNS - 1] = [90, 100, 170];
const MIN_NAME_WIDTH: i32 = 160;
const ROW_HEIGHT: i32 = 22;

struct State {
    controls: Controls,
    dpi: i32,
    font: HFONT,
    layout: Layout,
    widths: [i32; COLUMNS],
    threads: u32,
    worker: Worker,
    details: Details,
    tick: Option<Tick>,
    /// Cùng thứ tự với `tick.items`.
    titles: Vec<Title>,
    rows: Vec<Row>,
    view: View,
    selected: Option<Id>,
    /// Đang tự chuyển lựa chọn theo dòng, không phải người dùng chọn.
    is_moving: bool,
    /// Những gì đang có trên màn hình, từ dòng `shown_from`.
    shown: Vec<Cells>,
    shown_from: usize,
    /// Đã bỏ qua lần vẽ vì cửa sổ bị che.
    is_stale: bool,
    heads: [String; COLUMNS],
    /// Chữ đang hiện ở dòng trạng thái.
    status: String,
    /// Số tiến trình và RAM của máy.
    summary: String,
    /// Câu về việc đóng app, hiện thay dòng trạng thái tới khi người dùng chọn dòng khác.
    note: Option<String>,
    /// Tên app theo đường dẫn. `None` là đã hỏi mà chưa có, hoặc file không ghi tên.
    names: HashMap<Arc<str>, Option<Title>>,
    icons: HIMAGELIST,
    /// Bộ ảnh rỗng, chỉ để đặt chiều cao dòng.
    spacer: HIMAGELIST,
    /// Vị trí trong `icons` theo đường dẫn; 0 là icon chung.
    icon_of: HashMap<Arc<str>, i32>,
    has_generic_icon: bool,
}

impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: các đối tượng này do ta tạo; cửa sổ dùng chúng đang bị huỷ.
        unsafe {
            let _ = ImageList_Destroy(Some(self.icons));
            let _ = ImageList_Destroy(Some(self.spacer));
            let _ = DeleteObject(self.font.into());
        }
    }
}

thread_local! {
    /// Chỉ luồng giao diện dùng. Không gửi thông điệp Windows trong lúc đang mượn,
    /// vì Windows có thể gọi lại `window_proc` ngay lúc đó.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<T>(action: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|state| state.try_borrow_mut().ok()?.as_mut().map(action))
}

pub fn list_style() -> WINDOW_STYLE {
    WINDOW_STYLE(LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS)
}

pub fn controls() -> Option<Controls> {
    with_state(|state| state.controls)
}

pub fn has_rows() -> bool {
    with_state(|state| !state.rows.is_empty()) == Some(true)
}

pub fn start(
    controls: Controls,
    dpi: i32,
    worker: Worker,
    on_details: impl Fn() + Send + 'static,
) -> Result<()> {
    // Không dùng LVS_EX_DOUBLEBUFFER: khi đó danh sách vẽ vào ảnh đệm nên không biết ô nào thật sự
    // phải vẽ lại, và mỗi nhịp sẽ vẽ hết các dòng đang thấy.
    let extended = LVS_EX_FULLROWSELECT as isize;
    send(
        controls.list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        extended as usize,
        extended,
    );
    for index in 0..COLUMNS {
        let info = LVCOLUMNW {
            mask: LVCF_FMT,
            fmt: if index == 0 {
                LVCFMT_LEFT
            } else {
                LVCFMT_RIGHT
            },
            ..Default::default()
        };
        send(
            controls.list,
            LVM_INSERTCOLUMNW,
            index,
            &raw const info as isize,
        );
    }
    STATE.set(Some(State {
        controls,
        dpi,
        font: HFONT::default(),
        layout: Layout::new(dpi),
        widths: [0; COLUMNS],
        threads: system::threads(),
        worker,
        details: Details::start(on_details),
        tick: None,
        titles: Vec::new(),
        rows: Vec::new(),
        view: View {
            sort: Column::Name,
            descending: false,
            search: String::new(),
            open: HashSet::new(),
        },
        selected: None,
        is_moving: false,
        shown: Vec::new(),
        shown_from: 0,
        is_stale: false,
        heads: Default::default(),
        status: String::new(),
        summary: String::new(),
        note: None,
        names: HashMap::new(),
        icons: HIMAGELIST::default(),
        spacer: HIMAGELIST::default(),
        icon_of: HashMap::new(),
        has_generic_icon: false,
    }));
    apply_dpi(dpi);
    update_heads();
    Ok(())
}

/// Dừng luồng đọc và trả lại mọi thứ khi cửa sổ bị huỷ.
pub fn stop() {
    drop(STATE.take());
}

/// Đặt lại phông, icon và độ rộng cột theo DPI của màn hình.
pub fn apply_dpi(dpi: i32) {
    let layout = Layout::new(dpi);
    let size = layout.icon_size;
    // SAFETY: không truyền con trỏ; hai bộ ảnh được `State` giữ và huỷ.
    let (mut icons, mut spacer) = unsafe {
        (
            ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, 32, 32),
            ImageList_Create(1, scale(ROW_HEIGHT, dpi), ILC_COLOR32, 1, 1),
        )
    };
    // Để dành chỗ đầu cho icon chung. Lấy icon này phải nạp Shell nên làm ở luồng nền.
    // SAFETY: bộ ảnh vừa được tạo.
    let _ = unsafe { ImageList_SetImageCount(icons, 1) };
    let mut font = message_font(dpi);
    let new = (font, spacer);
    let Some(controls) = with_state(|state| {
        state.dpi = dpi;
        state.layout = layout;
        state.icon_of.clear();
        state.has_generic_icon = false;
        state.details.ask(Request::Icon(None, size as u32));
        state.shown.clear();
        std::mem::swap(&mut state.font, &mut font);
        std::mem::swap(&mut state.icons, &mut icons);
        std::mem::swap(&mut state.spacer, &mut spacer);
        state.controls
    }) else {
        return;
    };
    for control in [
        controls.tab,
        controls.search,
        controls.list,
        controls.status,
        controls.button,
    ] {
        send(control, WM_SETFONT, new.0.0 as usize, 1);
    }
    send(
        controls.list,
        LVM_SETIMAGELIST,
        LVSIL_SMALL as usize,
        new.1.0,
    );
    for (index, width) in NUMBER_WIDTHS.into_iter().enumerate() {
        let width = scale(width, dpi) as isize;
        send(controls.list, LVM_SETCOLUMNWIDTH, index + 1, width);
    }
    // SAFETY: ba đối tượng cũ không còn control nào dùng.
    unsafe {
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
        if !icons.is_invalid() {
            let _ = ImageList_Destroy(Some(icons));
            let _ = ImageList_Destroy(Some(spacer));
        }
    }
}

/// Cho cột tên chiếm phần còn trống.
pub fn fit_columns() {
    let Some((list, dpi)) = with_state(|state| (state.controls.list, state.dpi)) else {
        return;
    };
    let mut area = RECT::default();
    // SAFETY: danh sách còn sống; `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(list, &mut area) };
    let others: i32 = widths(list)[1..].iter().sum();
    let name = (area.right - others).max(scale(MIN_NAME_WIDTH, dpi));
    send(list, LVM_SETCOLUMNWIDTH, 0, name as isize);
}

fn widths(list: HWND) -> [i32; COLUMNS] {
    std::array::from_fn(|index| send(list, LVM_GETCOLUMNWIDTH, index, 0) as i32)
}

// ---------- Lệnh từ cửa sổ ----------

pub fn refresh() {
    with_state(|state| state.worker.refresh());
}

pub fn set_interval(interval: u32) {
    with_state(|state| state.worker.set_interval(interval));
}

pub fn set_hidden(is_hidden: bool) {
    with_state(|state| state.worker.set_hidden(is_hidden));
}

pub fn on_activate() {
    if with_state(|state| state.is_stale) == Some(true) {
        repaint();
    }
}

pub fn search(edit: HWND) {
    let mut buffer = [0u16; 256];
    // SAFETY: vùng nhớ còn sống trong lúc gọi.
    let length = unsafe { GetWindowTextW(edit, &mut buffer) } as usize;
    let text = String::from_utf16_lossy(buffer.get(..length).unwrap_or_default()).to_lowercase();
    with_state(|state| state.view.search = text);
    rebuild(false);
}

pub fn open_all(is_open: bool) {
    with_state(|state| {
        state.view.open.clear();
        if is_open && let Some(tick) = &state.tick {
            let keys = tick.items.iter().filter(|item| item.members.len() > 1);
            state.view.open.extend(keys.map(|item| item.key.clone()));
        }
    });
    rebuild(true);
}

fn sort_by(column: Column) {
    with_state(|state| {
        let view = &mut state.view;
        view.descending = match view.sort == column {
            true => !view.descending,
            // Cột số thì xem dòng lớn nhất trước.
            false => column != Column::Name,
        };
        view.sort = column;
    });
    update_heads();
    rebuild(false);
}

/// Mở hoặc đóng một nhóm. `wanted` là `None` thì đảo trạng thái.
fn toggle(row: usize, wanted: Option<bool>) {
    let is_changed = with_state(|state| {
        let Some(Row {
            id: Id::Group(key),
            kind: Kind::Group {
                open: Some(open), ..
            },
        }) = state.rows.get(row)
        else {
            return false;
        };
        let wanted = wanted.unwrap_or(!open);
        if wanted == *open {
            return false;
        }
        if wanted {
            state.view.open.insert(key.clone());
        } else {
            state.view.open.remove(key);
        }
        true
    });
    if is_changed == Some(true) {
        rebuild(true);
    }
}

// ---------- Số liệu mới ----------

pub fn on_tick() {
    match with_state(|state| state.worker.take()).flatten() {
        None => {}
        Some(Err(error)) => set_status(format!("Không đọc được danh sách tiến trình: {error}")),
        Some(Ok(tick)) => {
            let status = status(&tick);
            with_state(|state| {
                for path in tick.items.iter().filter_map(|item| item.path.as_ref()) {
                    if !state.names.contains_key(path) {
                        state.names.insert(path.clone(), None);
                        state.details.ask(Request::Name(path.clone()));
                    }
                }
                // Nhóm đã đóng hết thì quên trạng thái mở của nó.
                let alive: HashSet<&Arc<str>> = tick.items.iter().map(|item| &item.key).collect();
                state.view.open.retain(|key| alive.contains(key));
                state.tick = Some(tick);
            });
            update_heads();
            set_status(status);
            rebuild(should_hold());
        }
    }
}

fn status(tick: &Tick) -> String {
    let memory = match &tick.memory {
        Some(memory) => {
            let gb =
                |bytes: u64| format!("{:.1}", bytes as f64 / f64::from(1 << 30)).replace('.', ",");
            let used = memory.total.saturating_sub(memory.free);
            format!("RAM đang dùng {}/{} GB", gb(used), gb(memory.total))
        }
        None => "Không đọc được RAM".to_owned(),
    };
    format!("{} tiến trình. {memory}", tick.processes)
}

pub fn on_details() {
    let has_names = with_state(|state| {
        let mut has_names = false;
        for detail in state.details.take() {
            match detail {
                Detail::Name(path, name) => {
                    has_names |= name.is_some();
                    state.names.insert(path, name.as_deref().map(Title::new));
                }
                Detail::Icon(path, size, Some(icon)) if size == state.layout.icon_size as u32 => {
                    let place = if path.is_some() { -1 } else { 0 };
                    // SAFETY: bộ ảnh và icon còn sống; bộ ảnh giữ bản sao riêng.
                    let index = unsafe { ImageList_ReplaceIcon(state.icons, place, icon.handle()) };
                    match path {
                        Some(path) => {
                            state.icon_of.insert(path, index.max(0));
                        }
                        None => state.has_generic_icon = index == 0,
                    }
                }
                Detail::Icon(..) => {}
            }
        }
        has_names
    });
    match has_names {
        Some(true) => rebuild(should_hold()),
        _ => repaint(),
    }
}

/// Giữ thứ tự dòng khi người dùng đang trỏ vào danh sách hoặc đã chọn một dòng, để không bấm nhầm.
fn should_hold() -> bool {
    let Some((controls, has_selection)) =
        with_state(|state| (state.controls, state.selected.is_some()))
    else {
        return false;
    };
    let mut cursor = POINT::default();
    // SAFETY: `cursor` là biến cục bộ; các hàm chỉ hỏi thông tin.
    let is_pointing = unsafe {
        GetForegroundWindow() == controls.window
            && GetCursorPos(&mut cursor).is_ok()
            && WindowFromPoint(cursor) == controls.list
    };
    has_selection || is_pointing
}

/// Tính lại các dòng rồi vẽ phần thay đổi.
fn rebuild(is_held: bool) {
    let had_selection = with_state(|state| state.selected.is_some());
    let Some((list, old_count, count, selected)) = with_state(|state| {
        let State {
            tick, names, rows, ..
        } = state;
        let old_count = rows.len();
        let Some(tick) = tick else {
            return (state.controls.list, 0, 0, None);
        };
        state.titles = tick.items.iter().map(|item| title(item, names)).collect();
        let held: Option<HashMap<Id, usize>> = is_held.then(|| {
            let places = rows.iter().enumerate();
            places.map(|(place, row)| (row.id.clone(), place)).collect()
        });
        *rows = list::rows(&tick.items, &state.titles, &state.view, held.as_ref());
        let selected = state
            .selected
            .as_ref()
            .and_then(|id| rows.iter().position(|row| row.id == *id));
        if selected.is_none() {
            state.selected = None;
        }
        (state.controls.list, old_count, rows.len(), selected)
    }) else {
        return;
    };
    if count != old_count {
        let flags = (LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL) as isize;
        send(list, LVM_SETITEMCOUNT, count, flags);
    }
    if selected_row(list) != selected {
        select(list, selected);
    }
    // App đang chọn vừa đóng.
    if had_selection == Some(true) && selected.is_none() {
        update_actions();
    }
    repaint();
}

/// Tên dịch vụ cho `svchost.exe`, còn lại là tên app ghi trong file, không có thì tên file.
fn title(item: &Item, names: &HashMap<Arc<str>, Option<Title>>) -> Title {
    if item.name.eq_ignore_ascii_case("svchost.exe")
        && let Some(services) = &item.services
    {
        return Title::new(&format!("Dịch vụ: {services}"));
    }
    let known = item.path.as_ref().and_then(|path| names.get(path)?.clone());
    known.unwrap_or_else(|| Title::new(&item.name))
}

fn selected_row(list: HWND) -> Option<usize> {
    let from = usize::MAX; // -1: tìm từ đầu.
    usize::try_from(send(list, LVM_GETNEXTITEM, from, LVNI_SELECTED as isize)).ok()
}

/// Chọn lại đúng dòng cũ sau khi danh sách đổi thứ tự.
fn select(list: HWND, row: Option<usize>) {
    let wanted = with_state(|state| {
        state.is_moving = true;
        state.selected.clone()
    })
    .flatten();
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
    // Hai lệnh trên báo LVN_ITEMCHANGED, làm mất lựa chọn đang nhớ.
    with_state(|state| {
        state.selected = wanted;
        state.is_moving = false;
    });
}

/// Những gì người dùng đang chọn, để đóng hoặc xem thêm.
pub struct Selection {
    pub name: String,
    pub path: Option<Arc<str>>,
    pub targets: Vec<Target>,
    /// Chữ của cả dòng, các cột cách nhau bằng tab.
    pub line: String,
}

/// `None` khi chưa chọn gì hoặc đang chọn dòng tiêu đề nhóm.
pub fn selection() -> Option<Selection> {
    with_state(|state| {
        let selected = state.selected.clone()?;
        let place = state.rows.iter().position(|row| row.id == selected)?;
        let line = state.cells(place)?.texts.join("\t");
        let (item, member) = match state.rows[place].kind {
            Kind::Header { .. } => return None,
            Kind::Group { item, .. } => (item, None),
            Kind::Member { item, member } => (item, Some(member)),
        };
        let app = state.tick.as_ref()?.items.get(item)?;
        let title = &state.titles.get(item)?.text;
        let members = match member {
            Some(member) => std::slice::from_ref(app.members.get(member)?),
            None => &app.members[..],
        };
        Some(Selection {
            name: match member {
                Some(_) => format!("{title} (PID {})", members[0].key.pid),
                None => title.to_string(),
            },
            path: app.path.clone(),
            targets: members
                .iter()
                .map(|member| Target {
                    key: member.key,
                    name: app.name.clone(),
                    path: app.path.clone(),
                })
                .collect(),
            line,
        })
    })
    .flatten()
}

/// Chỗ mở thực đơn khi dùng bàn phím, theo toạ độ màn hình.
pub fn selected_place() -> POINT {
    let mut place = POINT::default();
    if let Some((list, edge)) = with_state(|state| (state.controls.list, state.layout.arrow_right))
    {
        if let Some(area) = selected_row(list).and_then(|row| row_area(list, row)) {
            place = POINT {
                x: area.left + edge,
                y: area.bottom,
            };
        }
        // SAFETY: danh sách còn sống; `place` là biến cục bộ.
        let _ = unsafe { ClientToScreen(list, &mut place) };
    }
    place
}

/// Lựa chọn vừa mất. Giữ câu thông báo, như "Đã đóng ...", chỉ khóa nút.
fn update_actions() {
    let note = with_state(|state| state.note.clone()).flatten();
    actions::on_selection();
    if note.is_some() {
        set_note(note);
    }
}

// ---------- Vẽ ----------

/// So từng ô đang nhìn thấy với những gì đã vẽ, chỉ yêu cầu vẽ lại ô khác.
fn repaint() {
    let Some((window, list)) = with_state(|state| (state.controls.window, state.controls.list))
    else {
        return;
    };
    // SAFETY: cửa sổ còn sống; hàm chỉ hỏi thông tin.
    if unsafe { IsIconic(window) }.as_bool() || is_covered(window) {
        with_state(|state| state.is_stale = true);
        return;
    }
    let top = send(list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
    let page = send(list, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize + 1;
    let widths = widths(list);
    let Some(changed) = with_state(|state| {
        state.is_stale = false;
        let end = (top + page).min(state.rows.len());
        let new: Vec<Cells> = (top..end).filter_map(|row| state.cells(row)).collect();
        let old = std::mem::replace(&mut state.shown, new);
        let old_from = std::mem::replace(&mut state.shown_from, top);
        let mut changed: Vec<(usize, [bool; COLUMNS])> = Vec::new();
        for (index, new) in state.shown.iter().enumerate() {
            let row = top + index;
            let old = row.checked_sub(old_from).and_then(|index| old.get(index));
            let columns = differences(old, new);
            if columns.contains(&true) {
                changed.push((row, columns));
            }
        }
        // Các dòng cuối vừa mất: xoá chỗ của chúng.
        let old_end = old_from + old.len();
        let gone = (old_end > end).then_some(end);
        (changed, gone)
    }) else {
        return;
    };
    let (changed, gone) = changed;
    for (row, columns) in changed {
        let Some(area) = row_area(list, row) else {
            continue;
        };
        if columns == [true; COLUMNS] {
            invalidate(list, area);
            continue;
        }
        let mut left = area.left;
        for (width, is_changed) in widths.into_iter().zip(columns) {
            let right = left + width;
            if is_changed {
                invalidate(
                    list,
                    RECT {
                        left,
                        right,
                        ..area
                    },
                );
            }
            left = right;
        }
    }
    if let Some(row) = gone {
        let mut area = RECT::default();
        // SAFETY: danh sách còn sống; `area` là biến cục bộ.
        let _ = unsafe { GetClientRect(list, &mut area) };
        if let Some(last) = row.checked_sub(1).and_then(|row| row_area(list, row)) {
            area.top = last.bottom;
        }
        // SAFETY: danh sách còn sống; cần xoá nền vì không còn dòng nào vẽ lên đó.
        let _ = unsafe { InvalidateRect(Some(list), Some(&area), true) };
    }
}

fn invalidate(list: HWND, area: RECT) {
    // SAFETY: danh sách còn sống; `area` là biến cục bộ.
    let _ = unsafe { InvalidateRect(Some(list), Some(&area), false) };
}

fn row_area(list: HWND, row: usize) -> Option<RECT> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    (send(list, LVM_GETITEMRECT, row, &raw mut area as isize) != 0).then_some(area)
}

/// Cột nào của dòng phải vẽ lại.
fn differences(old: Option<&Cells>, new: &Cells) -> [bool; COLUMNS] {
    let Some(old) = old else {
        return [true; COLUMNS];
    };
    if old.levels.is_some() != new.levels.is_some() {
        return [true; COLUMNS];
    }
    std::array::from_fn(|column| {
        old.texts[column] != new.texts[column]
            || match column.checked_sub(1) {
                Some(index) => {
                    old.levels.map(|levels| levels[index]) != new.levels.map(|levels| levels[index])
                }
                None => {
                    (old.arrow, old.is_member, old.icon) != (new.arrow, new.is_member, new.icon)
                }
            }
    })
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

impl State {
    fn cells(&mut self, row: usize) -> Option<Cells> {
        let row = self.rows.get(row)?;
        let tick = self.tick.as_ref()?;
        let total = tick.memory.as_ref().map_or(0, |memory| memory.total);
        let numbers = |private, rates| {
            (
                [
                    text::cpu(rates),
                    text::memory(private),
                    text::transfer(rates),
                ],
                [
                    text::cpu_level(rates, self.threads),
                    text::memory_level(private, total),
                    text::transfer_level(rates),
                ],
            )
        };
        let (name, (texts, levels), arrow, item) = match row.kind {
            Kind::Header { count } => {
                let Id::Header(section) = &row.id else {
                    return None;
                };
                let (_, name) = SECTIONS.iter().find(|(known, _)| known == section)?;
                return Some(Cells {
                    texts: [format!("{name} ({count})"), "".into(), "".into(), "".into()],
                    levels: None,
                    arrow: Arrow::None,
                    is_member: false,
                    icon: None,
                });
            }
            Kind::Group { item, open } => {
                let app = tick.items.get(item)?;
                let title = &self.titles.get(item)?.text;
                let (name, arrow) = match open {
                    None => (title.to_string(), Arrow::None),
                    Some(open) => (
                        format!("{title} ({})", app.members.len()),
                        if open { Arrow::Open } else { Arrow::Closed },
                    ),
                };
                (name, numbers(app.private, app.rates), arrow, item)
            }
            Kind::Member { item, member } => {
                let member = tick.items.get(item)?.members.get(member)?;
                let title = &self.titles.get(item)?.text;
                let name = format!("{title} (PID {})", member.key.pid);
                let numbers = numbers(member.private, member.rates);
                (name, numbers, Arrow::None, item)
            }
        };
        let is_member = matches!(row.kind, Kind::Member { .. });
        // Icon chỉ được đọc khi dòng của nó hiện ra lần đầu.
        let icon = match &tick.items[item].path {
            None => 0,
            Some(path) => *self.icon_of.entry(path.clone()).or_insert_with(|| {
                let size = self.layout.icon_size as u32;
                self.details.ask(Request::Icon(Some(path.clone()), size));
                0
            }),
        };
        let [cpu, memory, transfer] = texts;
        Some(Cells {
            texts: [name, cpu, memory, transfer],
            levels: Some(levels),
            arrow,
            is_member,
            icon: (icon > 0 || self.has_generic_icon).then_some(icon),
        })
    }
}

/// Phần trăm của cả máy và mũi tên sắp xếp ở đầu cột.
fn update_heads() {
    let Some((list, texts, sort, descending)) = with_state(|state| {
        let tick = state.tick.as_ref();
        let show = |is_loading: bool, value: Option<f64>| match is_loading {
            true => text::WAITING.to_owned(),
            false => text::percent(value),
        };
        let cpu = tick.and_then(|tick| tick.cpu);
        let memory = tick.and_then(|tick| tick.memory.as_ref()).map(|memory| {
            let used = memory.total.saturating_sub(memory.free);
            used as f64 / memory.total.max(1) as f64 * 100.0
        });
        let texts = [
            "Tên".to_owned(),
            format!("CPU {}", show(cpu.is_none(), cpu)),
            format!("RAM {}", show(tick.is_none(), memory)),
            format!(
                "Đọc/ghi (ổ bận {})",
                show(
                    tick.is_none_or(|tick| tick.is_disk_loading),
                    tick.and_then(|tick| tick.disk)
                )
            ),
        ];
        (
            state.controls.list,
            texts,
            state.view.sort,
            state.view.descending,
        )
    }) else {
        return;
    };
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _);
    for (index, text) in texts.into_iter().enumerate() {
        let arrow = match (list::COLUMNS[index] == sort, descending) {
            (false, _) => HEADER_CONTROL_FORMAT_FLAGS(0),
            (true, true) => HDF_SORTDOWN,
            (true, false) => HDF_SORTUP,
        };
        // Mũi tên cũng nằm trong khóa so sánh, để đổi cột sắp xếp thì tiêu đề được vẽ lại.
        let key = format!("{text}|{}", arrow.0);
        let is_same = with_state(|state| {
            let is_same = state.heads[index] == key;
            state.heads[index] = key;
            is_same
        });
        if is_same != Some(false) {
            continue;
        }
        let mut text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let align = if index == 0 { HDF_LEFT } else { HDF_RIGHT };
        let item = HDITEMW {
            mask: HDI_TEXT | HDI_FORMAT,
            pszText: PWSTR(text.as_mut_ptr()),
            fmt: HEADER_CONTROL_FORMAT_FLAGS(HDF_STRING.0 | align.0 | arrow.0),
            ..Default::default()
        };
        send(header, HDM_SETITEMW, index, &raw const item as isize);
    }
}

fn set_status(text: String) {
    with_state(|state| state.summary = text);
    show_status();
}

/// `None` thì hiện lại dòng trạng thái thường.
pub fn set_note(note: Option<String>) {
    with_state(|state| state.note = note);
    show_status();
}

fn show_status() {
    let Some(text) =
        with_state(|state| state.note.clone().unwrap_or_else(|| state.summary.clone()))
    else {
        return;
    };
    let status = with_state(|state| {
        (state.status != text).then(|| {
            state.status.clone_from(&text);
            state.controls.status
        })
    });
    if let Some(Some(status)) = status {
        // SAFETY: control còn sống; chuỗi sống tới hết câu lệnh.
        let _ = unsafe { SetWindowTextW(status, &HSTRING::from(text)) };
    }
}

// ---------- Thông báo của danh sách ----------

/// # Safety
/// `lparam` phải là con trỏ mà danh sách gửi kèm `WM_NOTIFY`.
pub unsafe fn on_notify(lparam: LPARAM) -> LRESULT {
    // SAFETY: theo điều kiện của hàm này, `lparam` trỏ tới cấu trúc ứng với từng mã thông báo.
    unsafe {
        let header = &*(lparam.0 as *const NMHDR);
        let list = header.hwndFrom;
        match header.code {
            LVN_GETDISPINFOW => {
                let item = &mut (*(lparam.0 as *mut NMLVDISPINFOW)).item;
                fill_text(item);
            }
            LVN_COLUMNCLICK => {
                let index = (*(lparam.0 as *const NMLISTVIEW)).iSubItem as usize;
                if let Some(column) = list::COLUMNS.get(index) {
                    sort_by(*column);
                }
            }
            LVN_ITEMCHANGED => {
                let row = selected_row(list);
                let is_changed = with_state(|state| {
                    if state.is_moving {
                        return false;
                    }
                    let row = row.and_then(|row| state.rows.get(row));
                    let selected = row.map(|row| row.id.clone());
                    let is_changed = selected != state.selected;
                    state.selected = selected;
                    is_changed
                });
                if is_changed == Some(true) {
                    actions::on_selection();
                }
            }
            NM_CLICK | NM_DBLCLK => {
                let click = &*(lparam.0 as *const NMITEMACTIVATE);
                if let Ok(row) = usize::try_from(click.iItem) {
                    let edge = with_state(|state| state.layout.arrow_right).unwrap_or(0);
                    let left = row_area(list, row).map_or(0, |area| area.left);
                    let is_on_arrow = click.ptAction.x < left + edge;
                    // Bấm đúp vào mũi tên là hai lần bấm, mỗi lần đổi một lượt.
                    if is_on_arrow || header.code == NM_DBLCLK {
                        toggle(row, None);
                    }
                }
            }
            LVN_KEYDOWN => {
                let key = (*(lparam.0 as *const NMLVKEYDOWN)).wVKey;
                let wanted = match key {
                    key if key == VK_LEFT.0 => Some(Some(false)),
                    key if key == VK_RIGHT.0 => Some(Some(true)),
                    key if key == VK_SPACE.0 => Some(None),
                    _ => None,
                };
                if let (Some(wanted), Some(row)) = (wanted, selected_row(list)) {
                    toggle(row, wanted);
                }
            }
            NM_CUSTOMDRAW => {
                let info = &*(lparam.0 as *const NMLVCUSTOMDRAW);
                return LRESULT(custom_draw(list, info) as isize);
            }
            _ => {}
        }
    }
    LRESULT(0)
}

/// Chữ của một ô, cho trình đọc màn hình và các công cụ hỗ trợ.
///
/// # Safety
/// `item` phải là cấu trúc danh sách gửi kèm `LVN_GETDISPINFOW`.
unsafe fn fill_text(item: &mut LVITEMW) {
    if !item.mask.contains(LVIF_TEXT) || item.cchTextMax <= 0 {
        return;
    }
    let text = with_state(|state| {
        let cells = state.cells(usize::try_from(item.iItem).ok()?)?;
        cells.texts.into_iter().nth(item.iSubItem as usize)
    });
    let room = item.cchTextMax as usize - 1;
    let text = text.flatten().unwrap_or_default();
    let units: Vec<u16> = text.encode_utf16().take(room).chain([0]).collect();
    // SAFETY: vùng nhớ có `cchTextMax` ký tự và `units` không dài hơn thế.
    unsafe {
        item.pszText
            .0
            .copy_from_nonoverlapping(units.as_ptr(), units.len());
    }
}

/// # Safety
/// `info` phải là cấu trúc danh sách gửi kèm `NM_CUSTOMDRAW`.
unsafe fn custom_draw(list: HWND, info: &NMLVCUSTOMDRAW) -> u32 {
    let draw = &info.nmcd;
    match draw.dwDrawStage {
        CDDS_PREPAINT => {
            let widths = widths(list);
            with_state(|state| state.widths = widths);
            CDRF_NOTIFYITEMDRAW
        }
        CDDS_ITEMPREPAINT => {
            let row = draw.dwItemSpec;
            let Some(area) = row_area(list, row) else {
                return CDRF_DODEFAULT;
            };
            // SAFETY: hàm chỉ hỏi thông tin.
            let has_focus = unsafe { GetFocus() } == list;
            let is_drawn = with_state(|state| {
                let cells = state.cells(row)?;
                let is_selected = state.selected.as_ref() == Some(&state.rows.get(row)?.id);
                let mark = match (is_selected, has_focus) {
                    (false, _) => Mark::None,
                    (true, false) => Mark::Selected,
                    (true, true) => Mark::Focused,
                };
                // SAFETY: `hdc` do Windows đưa và còn dùng được; bộ icon do `state` giữ.
                unsafe {
                    draw::row(
                        draw.hdc,
                        area,
                        state.widths,
                        &state.layout,
                        state.icons,
                        &cells,
                        mark,
                    );
                }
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
