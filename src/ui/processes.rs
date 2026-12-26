//! Tab Tiến trình: danh sách ảo, chỉ vẽ lại ô có chữ hoặc màu thay đổi.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, DeleteObject, HFONT, InvalidateRect};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, VK_LEFT, VK_RIGHT, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PWSTR, Result};

use super::details::{Detail, Details, Request};
use super::draw::{self, Arrow, COLUMNS, Cells, Layout, Mark};
use super::list as rows;
use super::{
    Controls, actions, boost, message_font, performance, process_details, scale, send, services,
    slow, startup, table, users,
};
use crate::act::Target;
use crate::model::list::{self, Column, Id, Item, Kind, Numbers, Row, SECTIONS, Title};
use crate::model::performance::Memory;
use crate::model::text;
use crate::read::performance::Focus;
use crate::read::system;
use crate::read::worker::{Data, Extras, Tick, View, Worker};

/// Độ rộng cột ở 96 DPI. Cột tên lấy phần còn lại.
fn column_width(column: Column) -> i32 {
    match column {
        Column::Name => MIN_NAME_WIDTH,
        Column::Cpu => 90,
        Column::Memory => 100,
        Column::Transfer => 170,
        Column::Network => 110,
        Column::Gpu => 110,
    }
}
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
    view: list::View,
    /// Các cột đang hiện, theo thứ tự.
    columns: Vec<Column>,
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
    /// Kết luận nặng nhất của phần chẩn đoán, hiện thay `summary` ở các tab khác.
    finding: Option<String>,
    /// App cần chọn ngay khi có danh sách.
    wanted: Option<Arc<str>>,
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

impl State {
    /// Tab Vì sao chậm đã ghi đủ, và chế độ Ít chi tiết hơn thì không chẩn đoán.
    fn line_of_finding(&self) -> Option<&String> {
        let is_shown = super::view() != View::Slow && !super::settings().extras.is_compact;
        self.finding.as_ref().filter(|_| is_shown)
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
    extras: Extras,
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
        view: list::View {
            sort: Column::Name,
            descending: false,
            search: String::new(),
            open: HashSet::new(),
            is_compact: false,
        },
        columns: Vec::new(),
        selected: None,
        is_moving: false,
        shown: Vec::new(),
        shown_from: 0,
        is_stale: false,
        heads: Default::default(),
        status: String::new(),
        summary: String::new(),
        finding: None,
        wanted: None,
        note: None,
        names: HashMap::new(),
        icons: HIMAGELIST::default(),
        spacer: HIMAGELIST::default(),
        icon_of: HashMap::new(),
        has_generic_icon: false,
    }));
    apply_dpi(dpi);
    set_columns(extras);
    Ok(())
}

/// Đổi chế độ Ít chi tiết hơn hoặc các cột bật thêm.
pub fn set_extras(extras: Extras) {
    with_state(|state| state.worker.set_extras(extras));
    set_columns(extras);
    rebuild(false);
}

fn set_columns(extras: Extras) {
    let columns = list::columns(extras.is_compact, extras.network, extras.gpu);
    let Some((list, dpi, old)) = with_state(|state| {
        state.view.is_compact = extras.is_compact;
        if !columns.contains(&state.view.sort) {
            state.view.sort = Column::Name;
            state.view.descending = false;
        }
        state.heads = Default::default();
        state.shown.clear();
        let old = std::mem::replace(&mut state.columns, columns.clone());
        (state.controls.list, state.dpi, old.len())
    }) else {
        return;
    };
    // SAFETY: danh sách còn sống; chỉ đổi một cờ của kiểu cửa sổ.
    unsafe {
        let style = GetWindowLongPtrW(list, GWL_STYLE);
        let hidden = LVS_NOCOLUMNHEADER as isize;
        let wanted = match extras.is_compact {
            true => style | hidden,
            false => style & !hidden,
        };
        if wanted != style {
            SetWindowLongPtrW(list, GWL_STYLE, wanted);
        }
    }
    for index in (1..old).rev() {
        send(list, LVM_DELETECOLUMN, index, 0);
    }
    for (index, column) in columns.iter().enumerate().skip(old.min(1)) {
        let info = LVCOLUMNW {
            mask: LVCF_FMT | LVCF_WIDTH,
            fmt: match column {
                Column::Name => LVCFMT_LEFT,
                _ => LVCFMT_RIGHT,
            },
            cx: scale(column_width(*column), dpi),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, index, &raw const info as isize);
    }
    fit_columns();
    update_heads();
    // SAFETY: danh sách còn sống. Số cột đổi thì mọi dòng phải vẽ lại.
    let _ = unsafe { InvalidateRect(Some(list), None, false) };
}

/// Dừng luồng đọc và trả lại mọi thứ khi cửa sổ bị huỷ.
pub fn stop() {
    process_details::stop();
    performance::stop();
    slow::stop();
    boost::stop();
    drop(startup::TABLE.take());
    drop(users::TABLE.take());
    drop(services::TABLE.take());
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
    let Some((controls, columns)) = with_state(|state| {
        state.dpi = dpi;
        state.layout = layout;
        state.icon_of.clear();
        state.has_generic_icon = false;
        state.details.ask(Request::Icon(None, size as u32));
        state.shown.clear();
        std::mem::swap(&mut state.font, &mut font);
        std::mem::swap(&mut state.icons, &mut icons);
        std::mem::swap(&mut state.spacer, &mut spacer);
        (state.controls, state.columns.clone())
    }) else {
        return;
    };
    let others = [
        controls.tab,
        controls.search,
        controls.status,
        controls.button,
        controls.mode,
    ];
    for control in others.into_iter().chain(super::lists(controls)) {
        send(control, WM_SETFONT, new.0.0 as usize, 1);
    }
    send(
        controls.list,
        LVM_SETIMAGELIST,
        LVSIL_SMALL as usize,
        new.1.0,
    );
    for (index, column) in columns.into_iter().enumerate().skip(1) {
        let width = scale(column_width(column), dpi) as isize;
        send(controls.list, LVM_SETCOLUMNWIDTH, index, width);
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

pub fn show(view: View) {
    with_state(|state| state.worker.show(view));
}

pub fn focus(focus: Focus) {
    with_state(|state| state.worker.focus(focus));
}

/// Ghi nhận cửa sổ của tab vừa được tạo. `list` là danh sách cần đặt phông.
pub fn set_controls(controls: Controls, list: Option<HWND>) {
    let font = with_state(|state| {
        state.controls = controls;
        state.font
    });
    if let (Some(font), Some(list)) = (font, list) {
        send(list, WM_SETFONT, font.0 as usize, 0);
    }
}

pub fn dpi() -> i32 {
    with_state(|state| state.dpi).unwrap_or(super::BASE_DPI)
}

/// Chữ trong ô tìm, đã đổi sang chữ thường.
pub fn search_text() -> String {
    with_state(|state| state.view.search.clone()).unwrap_or_default()
}

/// Tên app ghi trong từng file. File chưa đọc thì hỏi luồng nền và trả về `None`.
pub fn names<'a>(paths: impl Iterator<Item = Option<&'a Arc<str>>>) -> Vec<Option<Arc<str>>> {
    with_state(|state| {
        paths
            .map(|path| state.name(path?).map(|title| title.text.clone()))
            .collect()
    })
    .unwrap_or_default()
}

pub fn set_hidden(is_hidden: bool) {
    with_state(|state| state.worker.set_hidden(is_hidden));
}

pub fn on_activate() {
    if with_state(|state| state.is_stale) == Some(true) {
        repaint();
    }
    process_details::on_activate();
    performance::on_activate();
    table::on_activate(&startup::TABLE);
    table::on_activate(&users::TABLE);
    table::on_activate(&services::TABLE);
}

pub fn search(edit: HWND) {
    let mut buffer = [0u16; 256];
    // SAFETY: vùng nhớ còn sống trong lúc gọi.
    let length = unsafe { GetWindowTextW(edit, &mut buffer) } as usize;
    let text = String::from_utf16_lossy(buffer.get(..length).unwrap_or_default()).to_lowercase();
    with_state(|state| state.view.search = text);
    match super::view() {
        View::Processes => rebuild(false),
        view => super::rebuild(view),
    }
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
    if let Some(report) = with_state(|state| state.worker.take_report()).flatten() {
        slow::on_report(&report);
        with_state(|state| state.finding = report.summary());
        show_status();
    }
    match with_state(|state| state.worker.take()).flatten() {
        None => {}
        Some(Err(error)) => set_status(format!("Không đọc được danh sách: {error}")),
        // Kết quả của tab vừa rời đi có thể tới muộn; bảng của nó vẫn nhận được, không sao.
        Some(Ok(Data::Nothing)) => set_status("Chẩn đoán mỗi 2 giây.".to_owned()),
        Some(Ok(Data::Startup(entries))) => startup::on_tick(entries),
        Some(Ok(Data::Users(list))) => users::on_tick(list),
        Some(Ok(Data::Services(list))) => services::on_tick(list),
        Some(Ok(Data::Performance(sample))) => {
            if let Some(memory) = &sample.memory {
                set_status(status(memory.processes as usize, sample.memory.as_ref()));
            }
            performance::on_tick(&sample);
        }
        Some(Ok(Data::Details(tick))) => {
            set_status(status(tick.rows.len(), tick.memory.as_ref()));
            process_details::on_tick(tick);
        }
        Some(Ok(Data::Processes(tick))) => {
            let status = status(tick.processes, tick.memory.as_ref());
            with_state(|state| {
                for path in tick.items.iter().filter_map(|item| item.path.as_ref()) {
                    state.name(path);
                }
                // Nhóm đã đóng hết thì quên trạng thái mở của nó.
                let alive: HashSet<&Arc<str>> = tick.items.iter().map(|item| &item.key).collect();
                state.view.open.retain(|key| alive.contains(key));
                state.tick = Some(tick);
            });
            update_heads();
            set_status(status);
            rebuild(is_held());
            select_wanted();
        }
    }
}

fn status(processes: usize, memory: Option<&Memory>) -> String {
    let memory = match memory {
        Some(memory) => {
            let gb =
                |bytes: u64| format!("{:.1}", bytes as f64 / f64::from(1 << 30)).replace('.', ",");
            let used = memory.total.saturating_sub(memory.free);
            format!("RAM đang dùng {}/{} GB", gb(used), gb(memory.total))
        }
        None => "Không đọc được RAM".to_owned(),
    };
    format!("{processes} tiến trình. {memory}")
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
        Some(true) if super::view() == View::Details => process_details::rebuild(),
        Some(true) => rebuild(is_held()),
        _ => repaint(),
    }
}

fn is_held() -> bool {
    let state = with_state(|state| (state.selected.is_some(), state.controls.list));
    state.is_some_and(|(has_selection, list)| should_hold(has_selection, Some(list)))
}

/// Giữ thứ tự dòng khi người dùng đang trỏ vào danh sách hoặc đã chọn một dòng, để không bấm nhầm.
pub fn should_hold(has_selection: bool, list: Option<HWND>) -> bool {
    let mut window = HWND::default();
    if let Some(controls) = controls() {
        window = controls.window;
    }
    let mut cursor = POINT::default();
    // SAFETY: `cursor` là biến cục bộ; các hàm chỉ hỏi thông tin.
    let is_pointing = unsafe {
        GetForegroundWindow() == window
            && GetCursorPos(&mut cursor).is_ok()
            && Some(WindowFromPoint(cursor)) == list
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
    if rows::selected(list) != selected {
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

/// Mở tab Tiến trình và chọn một app, theo khoá của nhóm.
pub fn reveal(app: Arc<str>) {
    // Danh sách cũ có thể thiếu app này, nên chọn sau lần đọc mới.
    with_state(|state| state.wanted = Some(app));
    super::open_tab(View::Processes);
    if let Some(controls) = controls() {
        // SAFETY: ô tìm còn sống. Lệnh này báo EN_CHANGE, nên bộ lọc cũng được xoá.
        let _ = unsafe { SetWindowTextW(controls.search, &HSTRING::new()) };
    }
    refresh();
}

fn select_wanted() {
    let Some(app) = with_state(|state| state.wanted.take()).flatten() else {
        return;
    };
    let place = with_state(|state| {
        let id = Id::Group(app);
        let place = state.rows.iter().position(|row| row.id == id);
        if place.is_some() {
            state.selected = Some(id);
        }
        (state.controls.list, place)
    });
    match place {
        Some((list, Some(row))) => {
            rebuild(true);
            send(list, LVM_ENSUREVISIBLE, row, 0);
            actions::on_selection();
        }
        _ => set_note(Some("App này đã đóng.".to_owned())),
    }
}

/// Chọn lại đúng dòng cũ sau khi danh sách đổi thứ tự.
fn select(list: HWND, row: Option<usize>) {
    let wanted = with_state(|state| {
        state.is_moving = true;
        state.selected.clone()
    })
    .flatten();
    rows::select(list, row);
    // Lệnh trên báo LVN_ITEMCHANGED, làm mất lựa chọn đang nhớ.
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
        if let Some(area) = rows::selected(list).and_then(|row| rows::row_area(list, row)) {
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
pub fn update_actions() {
    let note = with_state(|state| state.note.clone()).flatten();
    actions::on_selection();
    if note.is_some() {
        set_note(note);
    }
}

// ---------- Vẽ ----------

/// So từng ô đang nhìn thấy với những gì đã vẽ, chỉ yêu cầu vẽ lại ô khác.
fn repaint() {
    let Some(list) = with_state(|state| state.controls.list) else {
        return;
    };
    if rows::is_out_of_sight(list) {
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
        let Some(area) = rows::row_area(list, row) else {
            continue;
        };
        if columns == [true; COLUMNS] {
            rows::invalidate(list, area);
            continue;
        }
        let mut left = area.left;
        for (width, is_changed) in widths.into_iter().zip(columns) {
            let right = left + width;
            if is_changed {
                rows::invalidate(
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
        rows::erase_below(list, row);
    }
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

impl State {
    /// Mỗi file chỉ hỏi một lần.
    fn name(&mut self, path: &Arc<str>) -> Option<&Title> {
        if !self.names.contains_key(path) {
            self.names.insert(path.clone(), None);
            self.details.ask(Request::Name(path.clone()));
        }
        self.names.get(path)?.as_ref()
    }

    fn cells(&mut self, row: usize) -> Option<Cells> {
        let row = self.rows.get(row)?;
        let tick = self.tick.as_ref()?;
        let total = tick.memory.as_ref().map_or(0, |memory| memory.total);
        let numbers = |numbers: &Numbers| {
            let Numbers {
                private,
                rates,
                network,
                gpu,
            } = *numbers;
            let show = |column: Column| match column {
                Column::Name => (String::new(), 0),
                Column::Cpu => (text::cpu(rates), text::cpu_level(rates, self.threads)),
                Column::Memory => (text::memory(private), text::memory_level(private, total)),
                Column::Transfer => (text::transfer(rates), text::transfer_level(rates)),
                Column::Network => (text::network(network), text::network_level(network)),
                Column::Gpu => (text::gpu(gpu), text::gpu_level(gpu)),
            };
            let mut texts: [String; COLUMNS] = Default::default();
            let mut levels = [0; COLUMNS - 1];
            for (index, column) in self.columns.iter().enumerate().skip(1) {
                (texts[index], levels[index - 1]) = show(*column);
            }
            (texts, levels)
        };
        let (name, (mut texts, levels), arrow, item) = match row.kind {
            Kind::Header { count } => {
                let Id::Header(section) = &row.id else {
                    return None;
                };
                let (_, name) = SECTIONS.iter().find(|(known, _)| known == section)?;
                let mut texts: [String; COLUMNS] = Default::default();
                texts[0] = format!("{name} ({count})");
                return Some(Cells {
                    texts,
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
                (name, numbers(&app.numbers), arrow, item)
            }
            Kind::Member { item, member } => {
                let member = tick.items.get(item)?.members.get(member)?;
                let title = &self.titles.get(item)?.text;
                let name = format!("{title} (PID {})", member.key.pid);
                let numbers = numbers(&member.numbers);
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
        texts[0] = name;
        Some(Cells {
            texts,
            levels: Some(levels),
            arrow,
            is_member,
            icon: (icon > 0 || self.has_generic_icon).then_some(icon),
        })
    }
}

/// Phần trăm của cả máy và mũi tên sắp xếp ở đầu cột.
fn update_heads() {
    let Some((list, heads, sort, descending)) = with_state(|state| {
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
        let text = |column: Column| match column {
            Column::Name => "Tên".to_owned(),
            Column::Cpu => format!("CPU {}", show(cpu.is_none(), cpu)),
            Column::Memory => format!("RAM {}", show(tick.is_none(), memory)),
            Column::Transfer => format!(
                "Đọc/ghi (ổ bận {})",
                show(
                    tick.is_none_or(|tick| tick.is_disk_loading),
                    tick.and_then(|tick| tick.disk)
                )
            ),
            Column::Network => "Mạng".to_owned(),
            Column::Gpu => "Card đồ họa".to_owned(),
        };
        let heads: Vec<(Column, String)> = state
            .columns
            .iter()
            .map(|column| (*column, text(*column)))
            .collect();
        (
            state.controls.list,
            heads,
            state.view.sort,
            state.view.descending,
        )
    }) else {
        return;
    };
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _);
    for (index, (column, text)) in heads.into_iter().enumerate() {
        let arrow = match (column == sort, descending) {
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

pub fn set_status(text: String) {
    with_state(|state| state.summary = text);
    show_status();
}

/// Dòng trạng thái đang là một kết luận chẩn đoán.
pub fn has_summary() -> bool {
    with_state(|state| state.note.is_none() && state.line_of_finding().is_some()) == Some(true)
}

/// `None` thì hiện lại dòng trạng thái thường.
pub fn set_note(note: Option<String>) {
    with_state(|state| state.note = note);
    show_status();
}

fn show_status() {
    let Some(text) = with_state(|state| {
        let line = state.note.as_ref().or_else(|| state.line_of_finding());
        line.unwrap_or(&state.summary).clone()
    }) else {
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
                let text = with_state(|state| {
                    let cells = state.cells(usize::try_from(item.iItem).ok()?)?;
                    cells.texts.into_iter().nth(item.iSubItem as usize)
                });
                rows::write_text(item, &text.flatten().unwrap_or_default());
            }
            LVN_COLUMNCLICK => {
                let index = (*(lparam.0 as *const NMLISTVIEW)).iSubItem as usize;
                let column = with_state(|state| state.columns.get(index).copied());
                if let Some(column) = column.flatten() {
                    sort_by(column);
                }
            }
            LVN_ITEMCHANGED => {
                let row = rows::selected(list);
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
                    let left = rows::row_area(list, row).map_or(0, |area| area.left);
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
                if let (Some(wanted), Some(row)) = (wanted, rows::selected(list)) {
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
            let Some(area) = rows::row_area(list, row) else {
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
