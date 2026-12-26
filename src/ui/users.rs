//! Tab Người dùng: ai đang đăng nhập và app của họ dùng bao nhiêu CPU, RAM.

use std::cell::RefCell;
use std::cmp::Ordering;

use windows::Win32::Foundation::POINT;
use windows::core::w;

use super::actions::{self, Button, Choice, Done};
use super::table::{self, Column, Line, Table};
use super::{Controls, dialogs, processes};
use crate::act;
use crate::model::text;
use crate::read::session;
use crate::read::worker::User;
use crate::win::elevation;

pub const HEADS: [Column; 5] = [
    Column::new("Người dùng", 250, false),
    Column::new("Trạng thái", 160, false),
    Column::new("Tiến trình", 90, true),
    Column::new("CPU", 90, true),
    Column::new("RAM", 110, true),
];

impl Line for User {
    type Key = (u32, String);

    fn key(&self) -> (u32, String) {
        (self.session.id, self.session.user.clone())
    }

    fn text(&self, column: usize) -> String {
        match column {
            0 => self.session.user.clone(),
            1 => match self.session.is_active {
                true => "Đang dùng",
                false => "Đã ngắt kết nối",
            }
            .to_owned(),
            2 => self.processes.to_string(),
            3 => text::cpu(self.rates),
            _ => text::memory(self.private),
        }
    }

    fn compare(&self, other: &Self, column: usize) -> Ordering {
        let cpu = |user: &Self| user.rates.map_or(-1.0, |rates| rates.cpu);
        match column {
            2 => self.processes.cmp(&other.processes),
            3 => cpu(self).total_cmp(&cpu(other)),
            4 => self.private.cmp(&other.private),
            _ => table::by_text(self, other, column),
        }
    }
}

thread_local! {
    pub static TABLE: RefCell<Option<Table<User>>> = const { RefCell::new(None) };
}

/// Phiên của chính mình thì không cần quyền quản trị.
fn is_allowed(user: &User) -> bool {
    session::own() == Some(user.session.id) || elevation::is_elevated().unwrap_or(false)
}

pub fn button() -> Button {
    let text = w!("Ngắt kết nối");
    let Some((is_active, is_allowed)) =
        table::selected(&TABLE, |user| (user.session.is_active, is_allowed(user)))
    else {
        return Button::off(text);
    };
    Button {
        text,
        is_enabled: is_active && is_allowed,
        note: (!is_allowed).then_some(
            "Người dùng khác thì cần quyền quản trị. Chọn Tệp > Mở lại với quyền quản trị.",
        ),
    }
}

pub fn press(controls: Controls) {
    let Some(user) = table::selected(&TABLE, User::clone) else {
        return;
    };
    let name = user.session.user.clone();
    if dialogs::ask(
        controls.window,
        &format!("Ngắt kết nối {name}?"),
        "Màn hình của người này sẽ khóa. App của họ vẫn chạy và họ đăng nhập lại là dùng tiếp được.",
        "Ngắt kết nối",
        "Hủy",
        true,
    ) {
        actions::start(controls, "Đang ngắt kết nối...", move || {
            let result = act::session::disconnect(&user.session);
            Done::Change(result.map(|()| format!("Đã ngắt kết nối {name}.")))
        });
    }
}

fn log_off(controls: Controls) {
    let Some(user) = table::selected(&TABLE, User::clone) else {
        return;
    };
    let name = user.session.user.clone();
    if dialogs::ask(
        controls.window,
        &format!("Đăng xuất {name}?"),
        "Mọi app của người này sẽ đóng. File chưa lưu sẽ mất.",
        "Đăng xuất",
        "Hủy",
        true,
    ) {
        actions::start(controls, "Đang đăng xuất...", move || {
            let result = act::session::log_off(&user.session);
            Done::Change(result.map(|()| format!("Đang đăng xuất {name}.")))
        });
    }
}

pub fn context_menu(controls: Controls, place: POINT) {
    let Some(is_allowed) = table::selected(&TABLE, is_allowed) else {
        return;
    };
    let is_free = !actions::is_busy();
    let chosen = actions::popup(
        controls.window,
        place,
        &[
            Choice::new(1, w!("&Ngắt kết nối..."), is_free && button().is_enabled),
            Choice::new(2, w!("Đăng &xuất..."), is_free && is_allowed),
            Choice::LINE,
            Choice::new(3, w!("&Chép dòng này"), true),
        ],
    );
    match chosen {
        1 => press(controls),
        2 => log_off(controls),
        3 => {
            if let Some(line) = table::selected_line(&TABLE) {
                actions::copy(controls.window, &line);
            }
        }
        _ => {}
    }
}

pub fn on_tick(users: Vec<User>) {
    processes::set_status(format!("{} người đang đăng nhập", users.len()));
    table::fill(&TABLE, users);
}
