//! Tab Khởi động: app tự chạy khi đăng nhập.

use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, POINT};
use windows::core::w;

use super::actions::{self, Button, Choice, Done};
use super::table::{self, Column, Line, Table};
use super::{Controls, processes};
use crate::act;
use crate::model::text::UNKNOWN;
use crate::read::startup::{Entry, Id};
use crate::win::elevation;
use crate::win::registry::Hive;

pub const HEADS: [Column; 5] = [
    Column::new("Tên", 210, false),
    Column::new("Nhà phát hành", 170, false),
    Column::new("Trạng thái", 90, false),
    Column::new("Áp dụng cho", 110, false),
    Column::new("Lệnh chạy", 400, false),
];

impl Line for Entry {
    type Key = Id;

    fn key(&self) -> Id {
        self.id.clone()
    }

    fn text(&self, column: usize) -> String {
        match column {
            0 => self.title.clone(),
            1 => self.company.clone().unwrap_or(UNKNOWN.to_owned()),
            2 => if self.is_on {
                "Đang bật"
            } else {
                "Đang tắt"
            }
            .to_owned(),
            3 => match self.id.hive {
                Hive::CurrentUser => "Tài khoản này",
                Hive::LocalMachine => "Mọi tài khoản",
            }
            .to_owned(),
            _ => self.command.clone(),
        }
    }
}

thread_local! {
    pub static TABLE: RefCell<Option<Table<Entry>>> = const { RefCell::new(None) };
}

/// Mục của mọi tài khoản chỉ người quản trị mới đổi được.
fn needs_admin(entry: &Entry) -> bool {
    entry.id.hive == Hive::LocalMachine && !elevation::is_elevated().unwrap_or(false)
}

pub fn button() -> Button {
    let Some((is_on, needs_admin)) =
        table::selected(&TABLE, |entry| (entry.is_on, needs_admin(entry)))
    else {
        return Button::off(w!("Tắt"));
    };
    Button {
        text: if is_on { w!("Tắt") } else { w!("Bật") },
        is_enabled: !needs_admin,
        note: needs_admin.then_some(
            "Mục của mọi tài khoản cần quyền quản trị. Chọn Tệp > Mở lại với quyền quản trị.",
        ),
    }
}

pub fn press(controls: Controls) {
    let Some(entry) = table::selected(&TABLE, Entry::clone) else {
        return;
    };
    let wanted = !entry.is_on;
    actions::start(controls, "Đang đổi...", move || {
        Done::Change(act::startup::set(&entry.id, wanted).map(|()| match wanted {
            true => format!("Đã bật {}. Có hiệu lực từ lần đăng nhập sau.", entry.title),
            false => format!(
                "Đã tắt {}. Có hiệu lực từ lần đăng nhập sau; app đang chạy thì vẫn chạy.",
                entry.title
            ),
        }))
    });
}

pub fn context_menu(controls: Controls, place: POINT) {
    let Some(entry) = table::selected(&TABLE, Entry::clone) else {
        return;
    };
    let path: Option<Arc<str>> = entry.path.as_deref().map(Arc::from);
    let button = button();
    let chosen = actions::popup(
        controls.window,
        place,
        &[
            Choice::new(1, button.text, button.is_enabled),
            Choice::LINE,
            Choice::new(2, w!("&Mở thư mục chứa file"), path.is_some()),
            Choice::new(3, w!("&Thuộc tính"), path.is_some()),
            Choice::new(4, w!("&Chép dòng này"), true),
        ],
    );
    match chosen {
        1 => press(controls),
        2 => actions::open_folder(controls, path),
        3 => actions::properties(controls, path),
        4 => copy(controls.window),
        _ => {}
    }
}

fn copy(window: HWND) {
    if let Some(line) = table::selected_line(&TABLE) {
        actions::copy(window, &line);
    }
}

pub fn on_tick(entries: Vec<Entry>) {
    let on = entries.iter().filter(|entry| entry.is_on).count();
    processes::set_status(format!(
        "{} app khởi động, {on} đang bật. Chưa gồm app cài từ Microsoft Store.",
        entries.len()
    ));
    table::fill(&TABLE, entries);
}
