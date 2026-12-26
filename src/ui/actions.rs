//! Nút Đóng app, thực đơn chuột phải và các lệnh ở thực đơn Tệp. Việc phải chờ chạy ở luồng riêng.

use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use super::processes::{self, Selection};
use super::{Controls, WM_ACTION, dialogs};
use crate::act::close::{self, Outcome};
use crate::act::{Refusal, check, explorer, run};
use crate::win::{self, elevation};

const ID_CLOSE: usize = 1;
const ID_FORCE: usize = 2;
const ID_RESTART: usize = 3;
const ID_FOLDER: usize = 4;
const ID_PROPERTIES: usize = 5;
const ID_COPY: usize = 6;

/// Kết quả của một việc chạy ở luồng riêng.
enum Done {
    Ask(Selection, Result<Outcome, Refusal>),
    Force(Selection, Result<Outcome, Refusal>),
    Explorer(Result<(), explorer::Failure>),
    Run(Result<(), run::Failure>),
    /// Mở lại app với quyền quản trị.
    Elevate(Result<(), run::Failure>),
}

static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

thread_local! {
    /// Đang đóng app hoặc khởi động lại Explorer; mỗi lúc chỉ làm một việc.
    static IS_BUSY: Cell<bool> = const { Cell::new(false) };
    static VERDICT: RefCell<Option<Result<(), Refusal>>> = const { RefCell::new(None) };
}

fn spawn(window: HWND, work: impl FnOnce() -> Done + Send + 'static) {
    let window = window.0 as isize;
    thread::spawn(move || {
        let done = work();
        DONE.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(done);
        // SAFETY: lệnh gửi không kèm con trỏ; cửa sổ đã đóng thì lệnh gửi chỉ báo lỗi.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(window as *mut _)),
                WM_ACTION,
                WPARAM(0),
                LPARAM(0),
            )
        };
    });
}

/// Người dùng chọn dòng khác, hoặc dòng đang chọn đã mất.
pub fn on_selection() {
    let Some(controls) = processes::controls() else {
        return;
    };
    let verdict = processes::selection().map(|selection| check(&selection.targets));
    let note = match &verdict {
        Some(Err(refusal @ (Refusal::Locked | Refusal::Own | Refusal::NeedsAdmin))) => {
            Some(reason(*refusal))
        }
        _ => None,
    };
    VERDICT.set(verdict);
    processes::set_note(note.map(str::to_owned));
    update_button(controls);
}

fn update_button(controls: Controls) {
    let verdict = VERDICT.with_borrow(|verdict| *verdict);
    let is_shell = verdict == Some(Err(Refusal::Shell));
    let is_enabled = !IS_BUSY.get() && (verdict == Some(Ok(())) || is_shell);
    let text = if is_shell {
        w!("Khởi động lại")
    } else {
        w!("Đóng app")
    };
    // SAFETY: nút còn sống; chữ là chuỗi tĩnh.
    unsafe {
        let _ = SetWindowTextW(controls.button, text);
        let _ = EnableWindow(controls.button, is_enabled);
    }
}

fn reason(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Locked => "Windows cần tiến trình này nên không đóng được.",
        Refusal::Own => "Đây là QCTaskManager. Bấm X để đóng.",
        Refusal::Shell => "Đây là thanh tác vụ và màn hình nền, chỉ có thể khởi động lại.",
        Refusal::NeedsAdmin => "Cần quyền quản trị để đóng. Chọn Tệp > Mở lại với quyền quản trị.",
        Refusal::Gone => "App này đã tự đóng.",
    }
}

fn set_busy(controls: Controls, is_busy: bool) {
    IS_BUSY.set(is_busy);
    update_button(controls);
}

/// Nút ở góc phải dưới và phím Delete.
pub fn close_selected(controls: Controls) {
    if IS_BUSY.get() {
        return;
    }
    let Some(selection) = processes::selection() else {
        return;
    };
    match check(&selection.targets) {
        Err(Refusal::Shell) => return restart_explorer(controls),
        Err(refusal) => {
            processes::set_note(Some(reason(refusal).to_owned()));
            return;
        }
        Ok(()) => {}
    }
    set_busy(controls, true);
    processes::set_note(Some(format!("Đang đợi {} đóng...", selection.name)));
    spawn(controls.window, move || {
        let result = close::ask(&selection.targets);
        Done::Ask(selection, result)
    });
}

/// Hỏi rồi buộc đóng. `why` là lý do mời, để trống khi người dùng tự chọn trong thực đơn.
fn force(controls: Controls, selection: Selection, why: &str) {
    if IS_BUSY.get() {
        return;
    }
    if let Err(refusal) = check(&selection.targets) {
        processes::set_note(Some(reason(refusal).to_owned()));
        return;
    }
    let count = match selection.targets.len() {
        1 => String::new(),
        count => format!(" {count} tiến trình của app sẽ bị đóng cùng lúc."),
    };
    let text = format!("{why}File chưa lưu sẽ mất.{count}");
    let heading = format!("Buộc đóng {}?", selection.name);
    if !dialogs::ask(
        controls.window,
        &heading,
        text.trim(),
        "Buộc đóng",
        "Hủy",
        true,
    ) || IS_BUSY.get()
    {
        return;
    }
    set_busy(controls, true);
    processes::set_note(Some(format!("Đang buộc đóng {}...", selection.name)));
    spawn(controls.window, move || {
        let result = close::force(&selection.targets);
        Done::Force(selection, result)
    });
}

pub fn restart_explorer(controls: Controls) {
    if IS_BUSY.get() {
        return;
    }
    if elevation::is_elevated().unwrap_or(true) {
        return dialogs::error(controls.window, explorer_error(explorer::Failure::Elevated));
    }
    let is_agreed = dialogs::ask(
        controls.window,
        "Khởi động lại Explorer?",
        "Thanh tác vụ và màn hình nền sẽ mất vài giây rồi hiện lại. Các cửa sổ thư mục sẽ đóng, và \
         việc chép file đang chạy sẽ dừng.",
        "Khởi động lại",
        "Hủy",
        true,
    );
    if !is_agreed || IS_BUSY.get() {
        return;
    }
    set_busy(controls, true);
    processes::set_note(Some("Đang khởi động lại Explorer...".to_owned()));
    spawn(controls.window, || Done::Explorer(explorer::restart()));
}

fn explorer_error(failure: explorer::Failure) -> &'static str {
    match failure {
        explorer::Failure::Elevated => {
            "Không khởi động lại Explorer khi QCTaskManager đang có quyền quản trị, vì Explorer mở lên \
             cũng sẽ có quyền đó. Hãy đóng QCTaskManager rồi mở lại như bình thường."
        }
        explorer::Failure::NotClosed => "Không đóng được Explorer cũ, nên chưa thay đổi gì.",
        explorer::Failure::NotBack => {
            "Thanh tác vụ chưa trở lại. Chọn Tệp > Chạy tác vụ mới, gõ explorer rồi bấm Chạy."
        }
    }
}

pub fn run_command(controls: Controls) {
    let is_elevated = elevation::is_elevated().unwrap_or(false);
    if let Some((line, as_admin)) = dialogs::run_command(controls.window, is_elevated) {
        spawn(controls.window, move || {
            Done::Run(run::command(&line, as_admin))
        });
    }
}

pub fn elevate(controls: Controls) {
    spawn(controls.window, || {
        Done::Elevate(match std::env::current_exe() {
            Ok(path) => run::open(&path.to_string_lossy(), super::REOPEN, true),
            Err(error) => Err(run::Failure::Other(error.to_string())),
        })
    });
}

/// Một việc ở luồng riêng đã xong.
pub fn on_done(controls: Controls) {
    let done = std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner));
    for done in done {
        match done {
            Done::Ask(selection, result) => {
                set_busy(controls, false);
                asked(controls, selection, result);
            }
            Done::Force(selection, result) => {
                set_busy(controls, false);
                processes::set_note(Some(match result {
                    Ok(Outcome::Closed) => format!("Đã đóng {}.", selection.name),
                    Ok(_) => format!("Windows không đóng được hết {}.", selection.name),
                    Err(refusal) => reason(refusal).to_owned(),
                }));
                processes::refresh();
            }
            Done::Explorer(result) => {
                set_busy(controls, false);
                match result {
                    Ok(()) => {
                        processes::set_note(Some("Đã khởi động lại Explorer.".to_owned()));
                    }
                    Err(failure) => {
                        processes::set_note(None);
                        dialogs::error(controls.window, explorer_error(failure));
                    }
                }
                processes::refresh();
            }
            Done::Run(Ok(())) | Done::Run(Err(run::Failure::Cancelled)) => {}
            Done::Run(Err(run::Failure::Other(error))) => {
                dialogs::error(
                    controls.window,
                    &format!("Không chạy được lệnh này.\n\n{error}"),
                );
            }
            Done::Elevate(Ok(())) => {
                // SAFETY: cửa sổ của app; hàm này chạy trên luồng tạo ra nó.
                let _ = unsafe { DestroyWindow(controls.window) };
                return;
            }
            Done::Elevate(Err(run::Failure::Cancelled)) => {}
            Done::Elevate(Err(run::Failure::Other(error))) => {
                dialogs::error(
                    controls.window,
                    &format!("Không mở lại được với quyền quản trị.\n\n{error}"),
                );
            }
        }
    }
}

fn asked(controls: Controls, selection: Selection, result: Result<Outcome, Refusal>) {
    let name = selection.name.clone();
    let note = match result {
        Ok(Outcome::Closed) => format!("Đã đóng {name}."),
        Ok(Outcome::InBackground) => format!(
            "{name} đã đóng cửa sổ nhưng còn chạy nền. Muốn tắt hẳn thì bấm Đóng app lần nữa."
        ),
        Ok(Outcome::Waiting(window)) => {
            processes::set_note(None);
            let is_agreed = dialogs::ask(
                controls.window,
                &format!("{name} đang chờ bạn trả lời"),
                "App vẫn hoạt động nhưng chưa đóng. Thường là nó đang hỏi bạn có lưu file không.",
                "Chuyển tới app",
                "Để sau",
                false,
            );
            if is_agreed {
                show(HWND(window as *mut _));
            }
            return;
        }
        Ok(Outcome::Hung) => {
            processes::set_note(None);
            return force(controls, selection, "App không phản hồi. ");
        }
        Ok(Outcome::NoWindow) => {
            processes::set_note(None);
            return force(
                controls,
                selection,
                "App chạy nền, không có cửa sổ để đóng nhẹ. ",
            );
        }
        Ok(Outcome::Failed) => format!("Windows không đóng được {name}."),
        Err(refusal) => reason(refusal).to_owned(),
    };
    processes::set_note(Some(note));
    processes::refresh();
}

fn show(window: HWND) {
    // SAFETY: các hàm chỉ nhận handle; cửa sổ đã đóng thì chúng báo lỗi.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

/// Chuột phải hoặc phím Menu trên danh sách. `place` là `None` khi dùng bàn phím.
pub fn context_menu(controls: Controls, place: Option<POINT>) {
    let Some(selection) = processes::selection() else {
        return;
    };
    let place = place.unwrap_or_else(processes::selected_place);
    let verdict = check(&selection.targets);
    let allow = |is_allowed: bool| if is_allowed { MF_ENABLED } else { MF_GRAYED };
    let can_close = verdict.is_ok() && !IS_BUSY.get();
    // SAFETY: thực đơn do ta tạo và huỷ ở đây; chữ là chuỗi tĩnh.
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let add = |flags: MENU_ITEM_FLAGS, id: usize, text: PCWSTR| {
            let _ = AppendMenuW(menu, flags, id, text);
        };
        if verdict == Err(Refusal::Shell) {
            add(
                allow(!IS_BUSY.get()),
                ID_RESTART,
                w!("&Khởi động lại Explorer"),
            );
        } else {
            add(allow(can_close), ID_CLOSE, w!("&Đóng app\tDelete"));
            add(allow(can_close), ID_FORCE, w!("&Buộc đóng..."));
        }
        add(MF_SEPARATOR, 0, PCWSTR::null());
        add(
            allow(selection.path.is_some()),
            ID_FOLDER,
            w!("&Mở thư mục chứa file"),
        );
        add(
            allow(selection.path.is_some()),
            ID_PROPERTIES,
            w!("&Thuộc tính"),
        );
        add(MF_ENABLED, ID_COPY, w!("&Chép dòng này"));
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, place.x, place.y, None, controls.window, None);
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    };
    match chosen {
        ID_CLOSE => close_selected(controls),
        ID_FORCE => force(controls, selection, ""),
        ID_RESTART => restart_explorer(controls),
        ID_FOLDER => open_folder(controls, selection.path),
        ID_PROPERTIES => properties(controls, selection.path),
        ID_COPY => copy(controls.window, &selection.line),
        _ => {}
    }
}

fn open_folder(controls: Controls, path: Option<Arc<str>>) {
    let (Some(path), Some(windows)) = (path, win::windows_folder()) else {
        return;
    };
    spawn(controls.window, move || {
        let explorer = format!(r"{windows}\explorer.exe");
        Done::Run(run::open(&explorer, &format!("/select,\"{path}\""), false))
    });
}

fn properties(controls: Controls, path: Option<Arc<str>>) {
    let Some(path) = path else {
        return;
    };
    // SAFETY: chuỗi sống tới hết câu lệnh. Bảng thuộc tính cần COM trên luồng có vòng lặp thông điệp;
    // luồng này giữ COM tới khi app đóng, gọi lại nhiều lần thì không sao.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let path = HSTRING::from(&*path);
        if !SHObjectProperties(Some(controls.window), SHOP_FILEPATH, &path, PCWSTR::null())
            .as_bool()
        {
            dialogs::error(
                controls.window,
                "Không mở được bảng thuộc tính của file này.",
            );
        }
    }
}

fn copy(window: HWND, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: vùng nhớ xin đủ cho `units`. Khi SetClipboardData thành công thì vùng nhớ thuộc về
    // Windows; thất bại thì bỏ lại một vùng nhỏ, không dùng tới nữa.
    unsafe {
        if OpenClipboard(Some(window)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(units.as_slice())) {
            let place = GlobalLock(memory).cast::<u16>();
            if !place.is_null() {
                place.copy_from_nonoverlapping(units.as_ptr(), units.len());
                let _ = GlobalUnlock(memory);
                let _ = SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
