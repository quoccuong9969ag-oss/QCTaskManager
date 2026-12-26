//! Cửa sổ chính: thực đơn, thanh tab, ô tìm và dòng trạng thái.

mod actions;
mod boost;
mod details;
mod dialogs;
mod draw;
mod list;
mod page;
mod performance;
mod process_details;
mod processes;
mod replace;
mod services;
mod settings;
mod slow;
mod startup;
mod table;
mod users;

use std::cell::Cell;
use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, CreateFontIndirectW, HBRUSH, HFONT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOTIFY};
use windows::Win32::UI::Controls::{
    EM_SETCUEBANNER, ICC_LISTVIEW_CLASSES, ICC_TAB_CLASSES, INITCOMMONCONTROLSEX,
    InitCommonControlsEx, NMHDR, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCM_SETCURSEL,
    TCN_SELCHANGE, WC_LISTVIEWW, WC_TABCONTROLW,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_F5, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result, w};

pub use replace::uninstall;

use processes::Selection;
use settings::Settings;

use crate::read::worker::{Extras, VIEWS, View, Worker};
use crate::win::{elevation, startup as timing};

const CLASS_NAME: PCWSTR = w!("QCTaskManagerMain");
const TITLE: PCWSTR = w!("QCTaskManager");

/// Kích thước ở 96 DPI.
const MIN_WIDTH: i32 = 520;
const MIN_HEIGHT: i32 = 320;
const MIN_COMPACT: (i32, i32) = (300, 240);
const MARGIN: i32 = 8;
const TAB_HEIGHT: i32 = 26;
const LINE_HEIGHT: i32 = 24;
const SEARCH_WIDTH: i32 = 200;
const BUTTON_WIDTH: i32 = 110;
const MODE_WIDTH: i32 = 130;
const FOOTER_HEIGHT: i32 = 36;
const BASE_DPI: i32 = 96;

const ID_LIST: usize = 101;
const ID_SEARCH: usize = 102;
const ID_STATUS: usize = 103;
const ID_TAB: usize = 104;
/// Mã của cửa sổ con ở các tab sau tab Tiến trình.
const ID_PERFORMANCE: usize = 106;
const ID_DETAILS: usize = 107;
const ID_STARTUP: usize = 108;
const ID_USERS: usize = 109;
const ID_SERVICES: usize = 110;
const ID_MODE: usize = 111;
const ID_SLOW: usize = 112;
const ID_BOOST: usize = 113;
const ID_EXIT: usize = 201;
const ID_TOPMOST: usize = 202;
const ID_REFRESH: usize = 203;
const ID_OPEN_ALL: usize = 204;
const ID_CLOSE_ALL: usize = 205;
const ID_CLOSE: usize = 105;
const ID_RUN: usize = 206;
const ID_ELEVATE: usize = 207;
const ID_EXPLORER: usize = 208;
/// Bốn mục về việc thay Task Manager, theo thứ tự của `replace::ITEMS`.
const ID_REPLACE: usize = 230;
const ID_REPLACE_END: usize = ID_REPLACE + replace::ITEMS.len();
/// Tab dùng lần cuối, rồi tới các tab theo thứ tự.
const ID_START: usize = 240;
const ID_START_END: usize = ID_START + VIEWS.len() + 1;
const ID_SPEED: usize = 210;
const ID_NETWORK: usize = 220;
const ID_GPU: usize = 221;

/// Tốc độ làm mới giống Task Manager, mili giây; 0 là tạm dừng.
const SPEEDS: [(PCWSTR, u32); 4] = [
    (w!("&Nhanh (0,5 giây)"), 500),
    (w!("&Thường (1 giây)"), 1000),
    (w!("&Chậm (4 giây)"), 4000),
    (w!("Tạm &dừng"), 0),
];
const DEFAULT_SPEED: usize = 1;

/// Luồng đọc có kết quả mới.
const WM_TICK: u32 = WM_APP + 1;
/// Luồng đọc tên app và icon có kết quả mới.
const WM_DETAILS: u32 = WM_APP + 2;
/// Việc đóng app, chạy lệnh... ở luồng riêng đã xong.
const WM_ACTION: u32 = WM_APP + 3;
/// Người dùng mở app lần nữa, nên đưa cửa sổ này lên.
const WM_SHOW: u32 = WM_APP + 4;

/// Tham số khi app tự mở lại với quyền quản trị: bản cũ sắp đóng nên không nhường cho nó.
pub const REOPEN: &str = "--mo-lai";

#[derive(Clone, Copy)]
struct Controls {
    window: HWND,
    tab: HWND,
    search: HWND,
    list: HWND,
    status: HWND,
    button: HWND,
    /// Nút đổi giữa đầy đủ và Ít chi tiết hơn.
    mode: HWND,
    /// Cửa sổ con chính của từng tab, theo thứ tự của `VIEWS`. Trừ tab Tiến trình, chúng chỉ được tạo
    /// khi mở tab lần đầu, để app mở nhanh.
    bodies: [HWND; VIEWS.len()],
}

/// Tab là một danh sách, nên có ô tìm và nút ở góc.
fn has_list(view: View) -> bool {
    !matches!(view, View::Performance | View::Slow | View::Boost)
}

fn tab_name(view: View) -> &'static str {
    match view {
        View::Processes => "Tiến trình",
        View::Performance => "Hiệu năng",
        View::Startup => "Khởi động",
        View::Users => "Người dùng",
        View::Details => "Chi tiết",
        View::Services => "Dịch vụ",
        View::Slow => "Vì sao chậm",
        View::Boost => "Tăng tốc",
    }
}

thread_local! {
    static VIEW: Cell<View> = const { Cell::new(View::Processes) };
    /// Cài đặt đang dùng và cài đặt đã lưu.
    static SETTINGS: Cell<(Settings, Settings)> =
        const { Cell::new((Settings::new(), Settings::new())) };
    /// Thanh thực đơn. Ở chế độ Ít chi tiết hơn nó được tháo khỏi cửa sổ nhưng vẫn giữ lại.
    static MENU: Cell<HMENU> = const { Cell::new(HMENU(std::ptr::null_mut())) };
}

fn settings() -> Settings {
    SETTINGS.get().0
}

fn change_settings(change: impl FnOnce(&mut Settings)) {
    let (mut settings, saved) = SETTINGS.get();
    change(&mut settings);
    SETTINGS.set((settings, saved));
}

/// Các phần thêm thật sự được bật: cột Mạng cần quyền quản trị.
fn active_extras() -> Extras {
    let mut extras = settings().extras;
    extras.network &= elevation::is_elevated().unwrap_or(false);
    extras
}

/// Ghi lại cỡ cửa sổ và tab đang mở.
fn save_settings(window: HWND) {
    if timing::is_on() {
        return; // Đang đo lúc mở, không dùng cài đặt thật.
    }
    change_settings(|settings| {
        if let Some(size) = settings::size_of_window(window) {
            *settings.current_size() = size;
        }
        if !settings.extras.is_compact {
            settings.view = view();
        }
    });
    let (settings, saved) = SETTINGS.get();
    settings.save(&saved);
    SETTINGS.set((settings, settings));
}

/// Tab đang mở.
fn view() -> View {
    VIEW.get()
}

fn controls() -> Option<Controls> {
    processes::controls()
}

/// Dòng đang chọn ở tab đang mở.
fn selection() -> Option<Selection> {
    match view() {
        View::Processes => processes::selection(),
        View::Details => process_details::selection(),
        View::Performance
        | View::Startup
        | View::Users
        | View::Services
        | View::Slow
        | View::Boost => None,
    }
}

fn selected_place() -> POINT {
    match view() {
        View::Details => process_details::selected_place(),
        View::Startup => table::selected_place(&startup::TABLE),
        View::Users => table::selected_place(&users::TABLE),
        View::Services => table::selected_place(&services::TABLE),
        View::Processes | View::Performance | View::Slow | View::Boost => {
            processes::selected_place()
        }
    }
}

/// Cửa sổ con chính của một tab.
fn body(controls: Controls, view: View) -> HWND {
    controls.bodies[view as usize]
}

/// Các danh sách đã được tạo.
fn lists(controls: Controls) -> impl Iterator<Item = HWND> {
    VIEWS
        .into_iter()
        .filter(|view| has_list(*view))
        .map(move |view| body(controls, view))
        .filter(|list| !list.is_invalid())
}

fn create_body(window: HWND, view: View, dpi: i32) -> Result<HWND> {
    let list = |name, id| create_child(window, WC_LISTVIEWW, name, list::style(), id);
    match view {
        View::Processes => Err(Error::empty()), // Luôn có sẵn.
        View::Performance => performance::create(window, ID_PERFORMANCE, dpi),
        View::Slow => slow::create(window, ID_SLOW, dpi),
        View::Boost => boost::create(window, ID_BOOST, dpi),
        View::Details => {
            let list = list(w!("Chi tiết"), ID_DETAILS)?;
            process_details::start(list, dpi);
            Ok(list)
        }
        View::Startup => {
            let list = list(w!("Khởi động"), ID_STARTUP)?;
            table::start(&startup::TABLE, list, &startup::HEADS, dpi);
            Ok(list)
        }
        View::Users => {
            let list = list(w!("Người dùng"), ID_USERS)?;
            table::start(&users::TABLE, list, &users::HEADS, dpi);
            Ok(list)
        }
        View::Services => {
            let list = list(w!("Dịch vụ"), ID_SERVICES)?;
            table::start(&services::TABLE, list, &services::HEADS, dpi);
            Ok(list)
        }
    }
}

/// Lọc và sắp xếp lại các dòng đã đọc của một tab.
fn rebuild(view: View) {
    match view {
        View::Details => process_details::rebuild(),
        View::Startup => table::arrange(&startup::TABLE),
        View::Users => table::arrange(&users::TABLE),
        View::Services => table::arrange(&services::TABLE),
        View::Processes | View::Performance | View::Slow | View::Boost => {}
    }
}

/// Mở một tab. Tab cũ bị giấu và luồng đọc thôi đọc phần của nó.
fn show_tab(wanted: View) {
    let Some(mut controls) = controls() else {
        return;
    };
    if body(controls, wanted).is_invalid() {
        let Ok(created) = create_body(controls.window, wanted, processes::dpi()) else {
            return;
        };
        controls.bodies[wanted as usize] = created;
        let list = has_list(wanted).then_some(created);
        processes::set_controls(controls, list);
    }
    let old = VIEW.replace(wanted);
    if old == wanted {
        return;
    }
    let has_list = has_list(wanted);
    processes::show(wanted);
    layout(controls);
    // SAFETY: các control còn sống.
    unsafe {
        let show = |control, is_shown| {
            let _ = ShowWindow(control, if is_shown { SW_SHOWNA } else { SW_HIDE });
        };
        show(body(controls, wanted), true);
        show(body(controls, old), false);
        show(controls.search, has_list);
        show(controls.button, has_list);
        // Đang bấm trên thanh tab thì để phím ở đó, như Task Manager.
        if GetFocus() != controls.tab {
            let _ = SetFocus(Some(body(controls, wanted)));
        }
    }
    match wanted {
        View::Performance => performance::focus(),
        View::Slow => slow::refresh_risk(),
        View::Boost => boost::refresh(),
        _ => {}
    }
    // Vẽ lại những gì đã đổi trong lúc tab này bị giấu.
    processes::on_activate();
    rebuild(wanted);
    actions::on_selection();
}

/// Mở một tab từ nơi khác thanh tab.
fn open_tab(wanted: View) {
    if let Some(controls) = controls() {
        send(controls.tab, TCM_SETCURSEL, wanted as usize, 0);
        show_tab(wanted);
    }
}

/// Đổi giữa đầy đủ và Ít chi tiết hơn.
fn toggle_mode(controls: Controls) {
    change_settings(|settings| {
        if let Some(size) = settings::size_of_window(controls.window) {
            *settings.current_size() = size;
        }
        if !settings.extras.is_compact {
            settings.view = view();
        }
        settings.extras.is_compact = !settings.extras.is_compact;
    });
    let mut settings = settings();
    let is_compact = settings.extras.is_compact;
    let view = if is_compact {
        View::Processes
    } else {
        settings.view
    };
    send(controls.tab, TCM_SETCURSEL, view as usize, 0);
    show_tab(view);
    let Some(controls) = processes::controls() else {
        return;
    };
    processes::set_extras(active_extras());
    show_mode(controls, is_compact);
    // SAFETY: cửa sổ và thực đơn còn sống.
    unsafe {
        let menu = (!is_compact).then(|| MENU.get());
        let _ = SetMenu(controls.window, menu);
        let dpi = GetDpiForWindow(controls.window) as i32;
        let (width, height) = *settings.current_size();
        if IsZoomed(controls.window).as_bool() {
            let _ = ShowWindow(controls.window, SW_RESTORE);
        }
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        let (width, height) = (scale(width, dpi), scale(height, dpi));
        let _ = SetWindowPos(controls.window, None, 0, 0, width, height, flags);
        layout(controls);
        if is_compact || has_list(view) {
            let _ = SetFocus(Some(body(controls, view)));
        }
    }
}

/// Giấu hoặc hiện những phần chỉ có ở chế độ đầy đủ.
fn show_mode(controls: Controls, is_compact: bool) {
    let text = match is_compact {
        true => w!("Nhiều chi tiết hơn"),
        false => w!("Ít chi tiết hơn"),
    };
    let show = |is_shown| if is_shown { SW_SHOWNA } else { SW_HIDE };
    // SAFETY: các control còn sống; chữ là chuỗi tĩnh.
    unsafe {
        let _ = SetWindowTextW(controls.mode, text);
        let _ = ShowWindow(controls.tab, show(!is_compact));
        let has_search = !is_compact && has_list(view());
        let _ = ShowWindow(controls.search, show(has_search));
    }
}

/// Bật hoặc tắt một cột ở tab Tiến trình.
fn toggle_column(controls: Controls, id: usize) {
    let is_elevated = elevation::is_elevated().unwrap_or(false);
    if id == ID_NETWORK && !is_elevated {
        if dialogs::ask(
            controls.window,
            "Cột Mạng cần quyền quản trị",
            "Windows chỉ cho người quản trị xem app nào đang dùng mạng. Mở lại QCTaskManager với quyền \
             quản trị để bật cột này?",
            "Mở lại",
            "Hủy",
            false,
        ) {
            change_settings(|settings| settings.extras.network = true);
            actions::elevate(controls);
        }
        return;
    }
    change_settings(|settings| {
        let extras = &mut settings.extras;
        match id {
            ID_NETWORK => extras.network = !extras.network,
            _ => extras.gpu = !extras.gpu,
        }
    });
    check_columns();
    processes::set_extras(active_extras());
}

fn check_columns() {
    let extras = active_extras();
    for (id, is_on) in [(ID_NETWORK, extras.network), (ID_GPU, extras.gpu)] {
        let check = if is_on { MF_CHECKED } else { MF_UNCHECKED };
        // SAFETY: thực đơn còn sống.
        unsafe { CheckMenuItem(MENU.get(), id as u32, check.0) };
    }
}

/// Chuyển sang tab kế tiếp hoặc tab trước.
fn step_tab(controls: Controls, is_back: bool) {
    let step = if is_back { VIEWS.len() - 1 } else { 1 };
    let next = (view() as usize + step) % VIEWS.len();
    send(controls.tab, TCM_SETCURSEL, next, 0);
    show_tab(VIEWS[next]);
}

/// Mở cửa sổ chính và chạy tới khi người dùng đóng. App đang mở thì đưa cửa sổ đó lên.
pub fn run(timing: Option<OsString>, is_reopened: bool) -> Result<()> {
    // SAFETY: các con trỏ truyền vào là hằng chuỗi tĩnh hoặc biến cục bộ còn sống khi gọi;
    // `window_proc` có đúng chữ ký mà Windows yêu cầu.
    unsafe {
        if !is_reopened && let Ok(window) = FindWindowW(CLASS_NAME, None) {
            // Bản đang mở tự làm việc này: nó có thể có quyền quản trị, và Windows không cho bản này
            // đổi cửa sổ của nó.
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(window), WM_SHOW, WPARAM(0), LPARAM(0));
            return Ok(());
        }
        // Đo tốc độ mở thì luôn đo ở tab Tiến trình.
        let mut settings = match timing::is_on() {
            true => Settings::new(),
            false => Settings::read(),
        };
        settings.view = settings.start.unwrap_or(settings.view);
        SETTINGS.set((settings, settings));
        let extras = active_extras();
        let first = if extras.is_compact {
            View::Processes
        } else {
            settings.view
        };
        // Luồng đọc chạy trong lúc dựng cửa sổ, để danh sách thường đã có ngay từ lần vẽ đầu.
        let target = Arc::new(AtomicIsize::new(0));
        let notify = |message| {
            let target = target.clone();
            move || {
                let window = HWND(target.load(Ordering::Acquire) as *mut _);
                if !window.is_invalid() {
                    // Cửa sổ đã đóng thì lệnh gửi chỉ báo lỗi.
                    let _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0));
                }
            }
        };
        timing::mark("Đọc cài đặt");
        let is_late = std::env::var_os("QC_LATE").is_some();
        let mut early = None;
        if !is_late {
            early = Some(Worker::start(SPEEDS[DEFAULT_SPEED].1, first, extras, notify(WM_TICK))?);
        }
        timing::mark("Bật luồng đọc");
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: app_icon(instance, SM_CXICON),
            hIconSm: app_icon(instance, SM_CXSMICON),
            // Theo tài liệu của WNDCLASSEXW: màu hệ thống phải cộng thêm 1.
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        timing::mark("Con trỏ, icon");
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let system_dpi = GetDpiForSystem() as i32;
        let size = *settings.current_size();
        MENU.set(create_menu()?);
        check_columns();
        timing::mark("Thực đơn");
        let topmost = match settings.is_topmost {
            true => WS_EX_TOPMOST,
            false => WINDOW_EX_STYLE::default(),
        };
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT | topmost,
            CLASS_NAME,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(size.0, system_dpi),
            scale(size.1, system_dpi),
            None,
            (!extras.is_compact).then(|| MENU.get()),
            Some(instance),
            None,
        )?;
        let _ = ChangeWindowMessageFilterEx(window, WM_SHOW, MSGFLT_ALLOW, None);
        timing::mark("Tạo cửa sổ");
        // Hiện khung ngay rồi mới dựng bên trong. Chưa kích hoạt ở đây, vì lúc đó Windows nạp bộ gõ
        // và việc này lâu hơn cả phần dựng và vẽ danh sách.
        let _ = ShowWindow(window, SW_SHOWNA);
        timing::mark("Hiện khung");
        let worker = match early {
            Some(worker) => worker,
            None => Worker::start(SPEEDS[DEFAULT_SPEED].1, first, extras, notify(WM_TICK))?,
        };
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TAB_CLASSES,
        });
        let controls = create_controls(window, instance)?;
        timing::mark("Tạo tab, danh sách, ô tìm");
        let dpi = GetDpiForWindow(window) as i32;
        processes::start(controls, dpi, worker, extras, notify(WM_DETAILS))?;
        target.store(window.0 as isize, Ordering::Release);
        if dpi != system_dpi {
            let (width, height) = (scale(size.0, dpi), scale(size.1, dpi));
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(window, None, 0, 0, width, height, flags);
        }
        layout(controls);
        timing::mark("Phông, sắp chỗ");
        // Luồng nào xong trước khi có cửa sổ thì không báo được, nên tự lấy ở đây.
        processes::on_tick();
        processes::on_details();
        timing::mark("Lấy danh sách đã đọc");
        // Mở ở tab khác thì danh sách tiến trình không được hiện.
        for (control, is_shown) in [
            (controls.tab, !extras.is_compact),
            (controls.search, !extras.is_compact),
            (controls.list, first == View::Processes),
            (controls.status, true),
            (controls.mode, true),
            (controls.button, true),
        ] {
            if is_shown {
                let _ = ShowWindow(control, SW_SHOWNA);
                let _ = UpdateWindow(control);
            }
        }
        if extras.is_compact {
            show_mode(controls, true);
        }
        if first != View::Processes {
            send(controls.tab, TCM_SETCURSEL, first as usize, 0);
            show_tab(first);
        }
        let _ = UpdateWindow(window);
        timing::mark("Vẽ lần đầu");
        let _ = SetForegroundWindow(window);
        timing::mark("Kích hoạt");
        finish_timing(window);
        let shown = processes::controls().unwrap_or(controls);
        let _ = SetFocus(Some(body(shown, view())));
        if !timing::is_on() {
            replace::check_returned(controls);
        }
        message_loop(controls)?;
    }
    if let (Some(path), Some(report)) = (timing, timing::take()) {
        std::fs::write(path, report).map_err(|_| Error::from_thread())?;
    }
    Ok(())
}

/// Đang đo lúc mở mà danh sách đã có dữ liệu thì vẽ nốt, ghi lại rồi đóng.
fn finish_timing(window: HWND) {
    if timing::is_on() && processes::has_rows() {
        // SAFETY: cửa sổ còn sống.
        unsafe {
            let _ = UpdateWindow(window);
            timing::mark("Danh sách có dữ liệu");
            let _ = DestroyWindow(window);
        }
    }
}

pub fn show_error(text: &str) {
    show_message(text, MB_ICONERROR);
}

fn show_info(text: &str) {
    show_message(text, MB_ICONINFORMATION);
}

fn show_message(text: &str, icon: MESSAGEBOX_STYLE) {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | icon);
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

fn message_loop(controls: Controls) -> Result<()> {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` là biến cục bộ hợp lệ trong suốt vòng lặp.
        unsafe {
            match GetMessageW(&mut message, None, 0, 0).0 {
                -1 => return Err(Error::from_thread()),
                0 => return Ok(()),
                _ if message.message == WM_KEYDOWN && shortcut(message.wParam.0) => {}
                // Cho phép di chuyển giữa các control bằng phím Tab.
                _ if IsDialogMessageW(controls.window, &message).as_bool() => {}
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

/// F5 làm mới, Ctrl+F tìm.
fn shortcut(key: usize) -> bool {
    let Some(controls) = processes::controls() else {
        return false;
    };
    let is_full = !settings().extras.is_compact;
    // SAFETY: các hàm chỉ nhận số và handle của cửa sổ này.
    unsafe {
        if key == usize::from(VK_F5.0) {
            processes::refresh();
            return true;
        }
        if is_full && key == usize::from(b'F') && GetKeyState(VK_CONTROL.0.into()) < 0 {
            let _ = SetFocus(Some(controls.search));
            return true;
        }
        if is_full && key == usize::from(VK_TAB.0) && GetKeyState(VK_CONTROL.0.into()) < 0 {
            step_tab(controls, GetKeyState(VK_SHIFT.0.into()) < 0);
            return true;
        }
        let is_list = [View::Processes, View::Details]
            .map(|view| body(controls, view))
            .contains(&GetFocus());
        if key == usize::from(VK_DELETE.0) && is_list {
            actions::close_selected(controls);
            return true;
        }
    }
    false
}

fn create_menu() -> Result<HMENU> {
    // SAFETY: chữ là chuỗi tĩnh; thực đơn con thuộc về thực đơn cha, và thực đơn cha thuộc về cửa sổ.
    unsafe {
        let add = |menu: HMENU, id: usize, text: PCWSTR| AppendMenuW(menu, MF_STRING, id, text);
        let file = CreatePopupMenu()?;
        add(file, ID_RUN, w!("&Chạy tác vụ mới..."))?;
        add(file, ID_EXPLORER, w!("Khởi động lại &Explorer..."))?;
        add(file, ID_ELEVATE, w!("Mở lại với quyền &quản trị"))?;
        if elevation::is_elevated().unwrap_or(false) {
            let _ = EnableMenuItem(file, ID_ELEVATE as u32, MF_GRAYED);
        }
        AppendMenuW(file, MF_SEPARATOR, 0, None)?;
        add(file, ID_EXIT, w!("T&hoát"))?;
        let options = CreatePopupMenu()?;
        add(options, ID_TOPMOST, w!("&Luôn ở trên cùng"))?;
        if settings().is_topmost {
            CheckMenuItem(options, ID_TOPMOST as u32, MF_CHECKED.0);
        }
        let start = CreatePopupMenu()?;
        add(start, ID_START, w!("Tab &dùng lần cuối"))?;
        for (index, view) in VIEWS.into_iter().enumerate() {
            let name = HSTRING::from(tab_name(view));
            add(start, ID_START + 1 + index, PCWSTR(name.as_ptr()))?;
        }
        check_start(start);
        AppendMenuW(options, MF_POPUP, start.0 as usize, w!("Tab khi &mở app"))?;
        AppendMenuW(options, MF_SEPARATOR, 0, None)?;
        for (index, text) in replace::ITEMS.into_iter().enumerate() {
            add(options, ID_REPLACE + index, text)?;
        }
        let speed = CreatePopupMenu()?;
        for (index, (text, _)) in SPEEDS.into_iter().enumerate() {
            add(speed, ID_SPEED + index, text)?;
        }
        check_speed(speed, DEFAULT_SPEED);
        let view = CreatePopupMenu()?;
        add(view, ID_REFRESH, w!("&Làm mới ngay\tF5"))?;
        AppendMenuW(view, MF_POPUP, speed.0 as usize, w!("&Tốc độ làm mới"))?;
        AppendMenuW(view, MF_SEPARATOR, 0, None)?;
        add(view, ID_OPEN_ALL, w!("&Mở rộng tất cả"))?;
        add(view, ID_CLOSE_ALL, w!("Thu &gọn tất cả"))?;
        AppendMenuW(view, MF_SEPARATOR, 0, None)?;
        add(view, ID_NETWORK, w!("Cột &Mạng (cần quyền quản trị)"))?;
        add(view, ID_GPU, w!("Cột &Card đồ họa"))?;
        let bar = CreateMenu()?;
        AppendMenuW(bar, MF_POPUP, file.0 as usize, w!("&Tệp"))?;
        AppendMenuW(bar, MF_POPUP, options.0 as usize, w!("Tùy &chọn"))?;
        AppendMenuW(bar, MF_POPUP, view.0 as usize, w!("&Xem"))?;
        Ok(bar)
    }
}

fn check_start(menu: HMENU) {
    let index = settings().start.map_or(0, |view| view as usize + 1);
    let [first, last, chosen] = [ID_START, ID_START_END - 1, ID_START + index].map(|id| id as u32);
    // SAFETY: thực đơn còn sống; các mã nằm trong nhóm này.
    let _ = unsafe { CheckMenuRadioItem(menu, first, last, chosen, MF_BYCOMMAND.0) };
}

fn check_speed(menu: HMENU, index: usize) {
    let id = |index: usize| (ID_SPEED + index) as u32;
    // SAFETY: thực đơn còn sống; các mã nằm trong nhóm tốc độ.
    let _ =
        unsafe { CheckMenuRadioItem(menu, id(0), id(SPEEDS.len() - 1), id(index), MF_BYCOMMAND.0) };
}

fn create_controls(window: HWND, instance: HINSTANCE) -> Result<Controls> {
    let create = |class: PCWSTR, text: PCWSTR, style: WINDOW_STYLE, border, id: usize| {
        // SAFETY: tên lớp và chữ là chuỗi tĩnh; `window` là cửa sổ cha còn sống.
        unsafe {
            CreateWindowExW(
                border,
                class,
                text,
                // Hiện ra sau khi đã xếp chỗ, để không phải vẽ nhiều lần.
                WS_CHILD | style,
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as *mut _)),
                Some(instance),
                None,
            )
        }
    };
    let flat = WINDOW_EX_STYLE::default();
    let tab = create(WC_TABCONTROLW, w!(""), WS_CLIPSIBLINGS, flat, ID_TAB)?;
    for (index, view) in VIEWS.into_iter().enumerate() {
        let mut name: Vec<u16> = tab_name(view).encode_utf16().chain([0]).collect();
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: PWSTR(name.as_mut_ptr()),
            ..Default::default()
        };
        send(tab, TCM_INSERTITEMW, index, &raw const item as isize);
    }
    let list = create(
        WC_LISTVIEWW,
        w!("Tiến trình"),
        list::style() | WS_TABSTOP,
        flat,
        ID_LIST,
    )?;
    let search = create(
        w!("EDIT"),
        w!(""),
        WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP,
        WS_EX_CLIENTEDGE,
        ID_SEARCH,
    )?;
    let hint = w!("Tìm app (Ctrl+F)");
    send(search, EM_SETCUEBANNER, 1, hint.0 as isize);
    let status = create(
        w!("STATIC"),
        w!("Đang đọc danh sách tiến trình..."),
        // Chữ nằm giữa theo chiều dọc, dài quá thì có dấu ba chấm.
        // Bấm vào kết luận chẩn đoán thì mở tab Vì sao chậm.
        WINDOW_STYLE(SS_CENTERIMAGE.0 | SS_ENDELLIPSIS.0 | SS_NOTIFY.0),
        flat,
        ID_STATUS,
    )?;
    let button = create(
        w!("BUTTON"),
        w!("Đóng app"),
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP | WS_DISABLED,
        flat,
        ID_CLOSE,
    )?;
    let mode = create(
        w!("BUTTON"),
        w!("Ít chi tiết hơn"),
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        flat,
        ID_MODE,
    )?;
    let mut bodies = [HWND::default(); VIEWS.len()];
    bodies[View::Processes as usize] = list;
    Ok(Controls {
        window,
        tab,
        search,
        list,
        status,
        button,
        mode,
        bodies,
    })
}

/// Tạo cửa sổ con của một tab, chưa hiện.
fn create_child(
    window: HWND,
    class: PCWSTR,
    text: PCWSTR,
    style: WINDOW_STYLE,
    id: usize,
) -> Result<HWND> {
    // SAFETY: tên lớp và chữ là chuỗi tĩnh; `window` là cửa sổ cha còn sống.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            text,
            WS_CHILD | WS_TABSTOP | style,
            0,
            0,
            0,
            0,
            Some(window),
            Some(HMENU(id as *mut _)),
            Some(GetModuleHandleW(None)?.into()),
            None,
        )
    }
}

fn layout(controls: Controls) {
    let mut area = RECT::default();
    // SAFETY: các cửa sổ còn sống; `area` là biến cục bộ.
    unsafe {
        let _ = GetClientRect(controls.window, &mut area);
        let dpi = GetDpiForWindow(controls.window) as i32;
        let [margin, tab, line, search, button, mode, footer] = [
            MARGIN,
            TAB_HEIGHT,
            LINE_HEIGHT,
            SEARCH_WIDTH,
            BUTTON_WIDTH,
            MODE_WIDTH,
            FOOTER_HEIGHT,
        ]
        .map(|value| scale(value, dpi));
        let (width, height) = (area.right, area.bottom);
        let is_compact = settings().extras.is_compact;
        // Ít chi tiết hơn: cửa sổ hẹp nên dòng trạng thái nằm riêng, phía trên hai nút.
        let bottom = height - footer - if is_compact { line } else { 0 };
        let search_left = (width - search - margin).max(0);
        let place = |control: HWND, x: i32, y: i32, width: i32, height: i32| {
            let (width, height) = (width.max(0), height.max(0));
            let _ = MoveWindow(control, x, y, width, height, true);
        };
        let top = if is_compact { 0 } else { tab + margin / 2 };
        // Tab không có ô tìm thì đường kẻ dưới hàng tab chạy hết cửa sổ.
        let tab_width = match has_list(view()) {
            true => search_left - margin,
            false => width,
        };
        place(controls.tab, 0, margin / 2, tab_width, tab);
        place(controls.search, search_left, margin / 4, search, line);
        place(body(controls, view()), 0, top, width, bottom - top);
        let button_left = (width - button - margin).max(0);
        let middle = height - footer + (footer - line) / 2;
        place(controls.button, button_left, middle, button, line);
        place(controls.mode, margin, middle, mode, line);
        if is_compact {
            place(controls.status, margin, bottom, width - margin * 2, line);
        } else {
            let left = margin * 2 + mode;
            let room = button_left - margin - left;
            place(controls.status, left, middle, room, line);
        }
    }
    if view() == View::Processes {
        processes::fit_columns();
    }
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: con trỏ trong `lparam` (nếu có) trỏ tới biến còn sống tới khi lệnh gửi xong.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

/// Phông chữ của hộp thoại Windows theo DPI. Bên gọi phải tự huỷ.
fn message_font(dpi: i32) -> HFONT {
    scaled_message_font(dpi, 1.0)
}

fn scaled_message_font(dpi: i32, ratio: f64) -> HFONT {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: `metrics` đã khai báo đúng kích thước.
    unsafe {
        let _ = SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some((&raw mut metrics).cast()),
            0,
            dpi as u32,
        );
        let height = &mut metrics.lfMessageFont.lfHeight;
        *height = (f64::from(*height) * ratio).round() as i32;
        CreateFontIndirectW(&metrics.lfMessageFont)
    }
}

fn command(window: HWND, id: usize) {
    // SAFETY: cửa sổ và thực đơn của nó còn sống.
    unsafe {
        match id {
            ID_EXIT => {
                let _ = DestroyWindow(window);
            }
            ID_TOPMOST => {
                let is_topmost =
                    GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                let (place, check) = match is_topmost {
                    true => (HWND_NOTOPMOST, MF_UNCHECKED),
                    false => (HWND_TOPMOST, MF_CHECKED),
                };
                let _ = SetWindowPos(window, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                CheckMenuItem(MENU.get(), id as u32, check.0);
                change_settings(|settings| settings.is_topmost = !is_topmost);
            }
            ID_CLOSE | ID_RUN | ID_ELEVATE | ID_EXPLORER | ID_MODE | ID_NETWORK | ID_GPU => {
                if let Some(controls) = processes::controls() {
                    match id {
                        ID_CLOSE => actions::press_button(controls),
                        ID_MODE => toggle_mode(controls),
                        ID_NETWORK | ID_GPU => toggle_column(controls, id),
                        ID_RUN => actions::run_command(controls),
                        ID_ELEVATE => actions::elevate(controls),
                        _ => actions::restart_explorer(controls),
                    }
                }
            }
            ID_STATUS => {
                if processes::has_summary() {
                    open_tab(View::Slow);
                }
            }
            ID_REPLACE..ID_REPLACE_END => {
                if let Some(controls) = processes::controls() {
                    replace::choose(controls, id - ID_REPLACE);
                }
            }
            ID_START..ID_START_END => {
                let start = VIEWS.get((id - ID_START).wrapping_sub(1)).copied();
                change_settings(|settings| settings.start = start);
                check_start(MENU.get());
                save_settings(window);
            }
            ID_REFRESH => processes::refresh(),
            ID_OPEN_ALL => processes::open_all(true),
            ID_CLOSE_ALL => processes::open_all(false),
            _ => {
                let index = id.wrapping_sub(ID_SPEED);
                if let Some((_, interval)) = SPEEDS.get(index) {
                    processes::set_interval(*interval);
                    check_speed(MENU.get(), index);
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
            WM_TICK => {
                processes::on_tick();
                finish_timing(window);
                LRESULT(0)
            }
            WM_DETAILS => {
                processes::on_details();
                LRESULT(0)
            }
            WM_ACTION => {
                if let Some(controls) = processes::controls() {
                    actions::on_done(controls);
                }
                LRESULT(0)
            }
            WM_SHOW => {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
                LRESULT(0)
            }
            WM_INITMENUPOPUP => {
                replace::update_menu(HMENU(wparam.0 as *mut _));
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_CONTEXTMENU => {
                match processes::controls() {
                    Some(controls) if lists(controls).any(|list| list.0 as usize == wparam.0) => {
                        // -1 là mở bằng bàn phím; ngược lại là toạ độ màn hình, có thể âm.
                        let place = (lparam.0 != -1).then_some(POINT {
                            x: i32::from(lparam.0 as i16),
                            y: i32::from((lparam.0 >> 16) as i16),
                        });
                        actions::context_menu(controls, place);
                        LRESULT(0)
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_SIZE => {
                let is_minimized = wparam.0 == SIZE_MINIMIZED as usize;
                processes::set_hidden(is_minimized);
                if !is_minimized && let Some(controls) = processes::controls() {
                    layout(controls);
                }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                processes::on_activate();
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_COMMAND => {
                let (id, code) = (wparam.0 & 0xFFFF, (wparam.0 >> 16) as u32);
                match (id, code) {
                    (ID_SEARCH, EN_CHANGE) => processes::search(HWND(lparam.0 as *mut _)),
                    // Bấm trong thực đơn: mã thông báo là 0.
                    (id, 0) => command(window, id),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_LIST => {
                processes::on_notify(lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_DETAILS => {
                process_details::on_notify(lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_STARTUP => {
                table::on_own_notify(&startup::TABLE, lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_USERS => {
                table::on_own_notify(&users::TABLE, lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_SERVICES => {
                table::on_own_notify(&services::TABLE, lparam)
            }
            WM_NOTIFY
                if (*(lparam.0 as *const NMHDR)).idFrom == ID_TAB
                    && (*(lparam.0 as *const NMHDR)).code == TCN_SELCHANGE =>
            {
                let index = send((*(lparam.0 as *const NMHDR)).hwndFrom, TCM_GETCURSEL, 0, 0);
                if let Some(view) = VIEWS.get(index as usize) {
                    show_tab(*view);
                }
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(window) as i32;
                let (width, height) = match settings().extras.is_compact {
                    true => MIN_COMPACT,
                    false => (MIN_WIDTH, MIN_HEIGHT),
                };
                info.ptMinTrackSize.x = scale(width, dpi);
                info.ptMinTrackSize.y = scale(height, dpi);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let area = &*(lparam.0 as *const RECT);
                let dpi = (wparam.0 & 0xFFFF) as i32;
                processes::apply_dpi(dpi);
                process_details::apply_dpi(dpi);
                table::apply_dpi(&startup::TABLE, dpi);
                table::apply_dpi(&users::TABLE, dpi);
                table::apply_dpi(&services::TABLE, dpi);
                performance::apply_dpi(dpi);
                slow::apply_dpi(dpi);
                boost::apply_dpi(dpi);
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
                save_settings(window);
                processes::stop();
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
