//! Các mục về việc thay Task Manager trong thực đơn Tùy chọn, và hộp thoại của chúng.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::actions::{self, Done};
use super::{Controls, ID_REPLACE, dialogs, processes, show_error};
use crate::replace::{self, Action, Failure, State};
use crate::tweak;

pub const ITEMS: [PCWSTR; 4] = [
    w!("&Thay Task Manager của Windows..."),
    w!("&Xóa Task Manager của Windows..."),
    w!("Cập &nhật bản đã cài"),
    w!("&Gỡ QCTaskManager khỏi máy..."),
];
const SWITCH: usize = 0;
/// Khi đã xóa, mục này đổi thành lấy lại.
const FILE: usize = 1;
const UPDATE: usize = 2;
const REMOVE: usize = 3;
const RESTORE_TEXT: PCWSTR = w!("&Lấy lại Task Manager của Windows...");

/// Đọc trạng thái từ Windows mỗi lần mở thực đơn, để không tốn gì lúc mở app.
pub fn update_menu(menu: HMENU) {
    let id = |index: usize| (ID_REPLACE + index) as u32;
    // SAFETY: Windows đưa thực đơn sắp mở; mã không có trong đó thì kết quả là -1.
    unsafe {
        if GetMenuState(menu, id(SWITCH), MF_BYCOMMAND) == u32::MAX {
            return;
        }
        let is_on = replace::state() == State::On;
        let is_installed = replace::is_installed();
        let check = if is_on { MF_CHECKED } else { MF_UNCHECKED };
        CheckMenuItem(menu, id(SWITCH), check.0);
        // Windows vừa đưa một bản gốc trở lại thì mục này lại là xóa.
        let is_replaced = replace::is_replaced() && !replace::has_returned();
        let text = if is_replaced {
            RESTORE_TEXT
        } else {
            ITEMS[FILE]
        };
        let _ = ModifyMenuW(menu, id(FILE), MF_BYCOMMAND, id(FILE) as usize, text);
        for (index, is_enabled) in [
            (SWITCH, true),
            (FILE, is_replaced || is_on),
            (UPDATE, is_installed && replace::is_outdated()),
            (REMOVE, is_installed),
        ] {
            let is_enabled = is_enabled && !actions::is_busy();
            let _ = EnableMenuItem(
                menu,
                id(index),
                if is_enabled { MF_ENABLED } else { MF_GRAYED },
            );
        }
    }
}

pub fn choose(controls: Controls, index: usize) {
    let action = match (index, replace::state()) {
        (SWITCH, State::Other(command)) => {
            return dialogs::error(
                controls.window,
                &format!("{}\n\nLệnh đang dùng: {command}", Failure::Other.text()),
            );
        }
        (SWITCH, State::Off) if ask_enable(controls.window) => Action::Enable,
        (SWITCH, State::On) if ask_disable(controls.window) => Action::Disable,
        (FILE, _) if replace::is_replaced() && !replace::has_returned() => {
            match ask_restore(controls.window) {
                true => Action::RestoreFile,
                false => return,
            }
        }
        (FILE, State::On) if ask_replace(controls.window) => Action::ReplaceFile,
        (UPDATE, _) => Action::Update,
        (REMOVE, _) if ask_remove(controls.window) => removal(controls.window),
        _ => return,
    };
    actions::start(controls, "Đang đợi Windows...", move || {
        Done::Replace(action, run(action))
    });
}

fn run(action: Action) -> Result<(), Failure> {
    replace::request(action)?;
    match action {
        // Mục của riêng người dùng phải đổi từ tiến trình này, không phải từ bản có quyền quản trị.
        Action::UndoAndUninstall => tweak::undo_user().map_err(|_| Failure::NotRemoved),
        _ => Ok(()),
    }
}

/// Đang có mục Tăng tốc nào bật thì hỏi có hoàn tác luôn không.
fn removal(window: HWND) -> Action {
    let is_agreed = !tweak::active().is_empty()
        && dialogs::ask(
            window,
            "Hoàn tác luôn các mục Tăng tốc?",
            "Các cài đặt Windows mà bạn đã đổi ở tab Tăng tốc sẽ trở lại như trước. Nếu giữ nguyên, sau \
             khi gỡ app bạn phải tự đổi lại trong Windows.",
            "Hoàn tác",
            "Giữ nguyên",
            false,
        );
    match is_agreed {
        true => Action::UndoAndUninstall,
        false => Action::Uninstall,
    }
}

fn ask_enable(window: HWND) -> bool {
    let folder = replace::folder().unwrap_or_default();
    dialogs::ask(
        window,
        "Dùng QCTaskManager thay Task Manager?",
        &format!(
            "Ctrl+Shift+Esc, thanh tác vụ và mọi cách khác để mở Task Manager sẽ mở QCTaskManager. \
             Task Manager của Windows vẫn còn trong máy, và bạn tắt mục này lúc nào cũng được.\n\n\
             App được chép vào {folder}. Windows sẽ hỏi quyền quản trị.\n\n\
             Nếu sau này không mở được Task Manager nào, hãy chạy file Khoi-phuc-Task-Manager.bat \
             trong thư mục đó. Nên chụp lại câu này.",
            folder = folder.display()
        ),
        "Thay Task Manager",
        "Hủy",
        true,
    )
}

fn ask_replace(window: HWND) -> bool {
    let is_agreed = dialogs::ask(
        window,
        "Xóa Task Manager của Windows?",
        "App sẽ đứng vào chỗ của file taskmgr.exe, nên máy không còn Task Manager dự phòng khi \
         QCTaskManager hỏng. Chỉ nên làm sau khi đã dùng QCTaskManager vài ngày.\n\n\
         Muốn lấy lại: chọn Lấy lại Task Manager của Windows trong thực đơn này, hoặc chạy file \
         Khoi-phuc-Task-Manager.bat trong thư mục cài. Bản cập nhật Windows có thể tự đưa Task Manager \
         trở lại.",
        "Xóa",
        "Hủy",
        true,
    );
    is_agreed
        && (replace::has_store()
            || dialogs::ask(
                window,
                "Sẽ không lấy lại được Task Manager",
                "Kho dự phòng của Windows trên máy này không có bản gốc. Xóa rồi thì không cứu lại được \
                 bằng cách thường.",
                "Vẫn xóa",
                "Hủy",
                true,
            ))
}

fn ask_restore(window: HWND) -> bool {
    dialogs::ask(
        window,
        "Lấy lại Task Manager của Windows?",
        "Windows lấy lại file gốc từ kho dự phòng, mất khoảng một phút. Ctrl+Shift+Esc vẫn mở \
         QCTaskManager cho tới khi bạn tắt mục Thay Task Manager.",
        "Lấy lại",
        "Hủy",
        false,
    )
}

/// Báo một dòng khi bản cập nhật Windows đã đưa Task Manager gốc trở lại. Không tự xóa.
pub fn check_returned(controls: Controls) {
    actions::check_quietly(controls, || {
        replace::has_returned().then(|| {
            "Windows đã đưa Task Manager gốc trở lại. Muốn xóa lại: Tùy chọn > Xóa Task Manager."
                .to_owned()
        })
    });
}

fn ask_disable(window: HWND) -> bool {
    dialogs::ask(
        window,
        "Dùng lại Task Manager của Windows?",
        "Ctrl+Shift+Esc sẽ mở Task Manager của Windows như trước. QCTaskManager vẫn ở trong máy.",
        "Dùng lại",
        "Hủy",
        false,
    )
}

fn ask_remove(window: HWND) -> bool {
    dialogs::ask(
        window,
        "Gỡ QCTaskManager khỏi máy?",
        "Task Manager của Windows sẽ trở lại trước, rồi app mới bị xoá khỏi Program Files.",
        "Gỡ",
        "Hủy",
        true,
    )
}

pub fn finish(controls: Controls, action: Action, result: Result<(), Failure>) {
    let note = match result {
        Ok(()) => Some(done(action)),
        Err(Failure::Cancelled) => None,
        Err(failure) => {
            processes::set_note(None);
            return dialogs::error(controls.window, failure.text());
        }
    };
    processes::set_note(note.map(str::to_owned));
}

fn done(action: Action) -> &'static str {
    match action {
        Action::Enable => "Đã thay Task Manager. Bấm Ctrl+Shift+Esc để thử.",
        Action::Disable => "Ctrl+Shift+Esc lại mở Task Manager của Windows.",
        Action::Update => "Đã cập nhật bản đã cài. Lần mở sau sẽ dùng bản mới.",
        Action::ReplaceFile => "Đã xóa Task Manager của Windows. QCTaskManager đứng vào chỗ đó.",
        Action::RestoreFile => "Đã lấy lại file Task Manager của Windows.",
        Action::Uninstall | Action::UndoAndUninstall => {
            "Đã gỡ. Task Manager của Windows đã trở lại; đóng app này là xong."
        }
    }
}

/// Bấm Gỡ cài đặt trong Settings của Windows.
pub fn uninstall() {
    if !ask_remove(HWND::default()) {
        return;
    }
    match run(removal(HWND::default())) {
        Ok(()) => super::show_info("Đã gỡ QCTaskManager. Task Manager của Windows đã trở lại."),
        Err(Failure::Cancelled) => {}
        Err(failure) => show_error(failure.text()),
    }
}
