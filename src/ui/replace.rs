//! Các mục về việc thay Task Manager trong thực đơn Tùy chọn, và hộp thoại của chúng.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::actions::{self, Done};
use super::{Controls, ID_REPLACE, dialogs, processes, show_error};
use crate::replace::{self, Action, Failure, State};

pub const ITEMS: [PCWSTR; 3] = [
    w!("&Thay Task Manager của Windows..."),
    w!("Cập &nhật bản đã cài"),
    w!("&Gỡ QCTaskManager khỏi máy..."),
];
const SWITCH: usize = 0;
const UPDATE: usize = 1;
const REMOVE: usize = 2;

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
        for (index, is_enabled) in [
            (SWITCH, true),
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
        (UPDATE, _) => Action::Update,
        (REMOVE, _) if ask_remove(controls.window) => Action::Uninstall,
        _ => return,
    };
    actions::start(controls, "Đang đợi Windows...", move || {
        Done::Replace(action, replace::request(action))
    });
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
        Action::Uninstall => "Đã gỡ. Task Manager của Windows đã trở lại; đóng app này là xong.",
    }
}

/// Bấm Gỡ cài đặt trong Settings của Windows.
pub fn uninstall() {
    if !ask_remove(HWND::default()) {
        return;
    }
    match replace::request(Action::Uninstall) {
        Ok(()) => super::show_info("Đã gỡ QCTaskManager. Task Manager của Windows đã trở lại."),
        Err(Failure::Cancelled) => {}
        Err(failure) => show_error(failure.text()),
    }
}
