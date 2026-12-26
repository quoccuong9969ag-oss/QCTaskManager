//! Tab Dịch vụ: xem, chạy, dừng và khởi động lại.

use std::cell::RefCell;
use std::cmp::Ordering;

use windows::Win32::Foundation::POINT;
use windows::core::w;

use super::actions::{self, Button, Choice, Done};
use super::table::{self, Column, Line, Table};
use super::{Controls, dialogs, processes};
use crate::act;
use crate::read::service::{Service, State};
use crate::win::elevation;

pub const HEADS: [Column; 4] = [
    Column::new("Tên", 330, false),
    Column::new("Tên hệ thống", 200, false),
    Column::new("PID", 70, true),
    Column::new("Trạng thái", 160, false),
];

impl Line for Service {
    type Key = String;

    fn key(&self) -> String {
        self.name.clone()
    }

    fn text(&self, column: usize) -> String {
        match column {
            0 => self.title.clone(),
            1 => self.name.clone(),
            2 if self.pid == 0 => String::new(),
            2 => self.pid.to_string(),
            _ => match self.state {
                State::Running => "Đang chạy",
                State::Changing => "Đang chuyển",
                State::Stopped => "Đã dừng",
            }
            .to_owned(),
        }
    }

    fn compare(&self, other: &Self, column: usize) -> Ordering {
        match column {
            2 => self.pid.cmp(&other.pid),
            3 => self.state.cmp(&other.state),
            _ => table::by_text(self, other, column),
        }
    }
}

thread_local! {
    pub static TABLE: RefCell<Option<Table<Service>>> = const { RefCell::new(None) };
}

fn is_elevated() -> bool {
    elevation::is_elevated().unwrap_or(false)
}

pub fn button() -> Button {
    let Some((state, can_stop)) =
        table::selected(&TABLE, |service| (service.state, service.can_stop))
    else {
        return Button::off(w!("Dừng"));
    };
    let is_elevated = is_elevated();
    let is_stopped = state == State::Stopped;
    Button {
        text: if is_stopped {
            w!("Chạy")
        } else {
            w!("Dừng")
        },
        is_enabled: is_elevated && (is_stopped || can_stop),
        note: match (is_stopped || can_stop, is_elevated) {
            (false, _) => Some("Windows không cho dừng dịch vụ này."),
            (true, false) => {
                Some("Đổi dịch vụ cần quyền quản trị. Chọn Tệp > Mở lại với quyền quản trị.")
            }
            (true, true) => None,
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Start,
    Stop,
    Restart,
}

pub fn press(controls: Controls) {
    match table::selected(&TABLE, |service| service.state) {
        Some(State::Stopped) => change(controls, Change::Start),
        Some(_) => change(controls, Change::Stop),
        None => {}
    }
}

/// Hỏi trước, kể tên các dịch vụ sẽ dừng theo, rồi mới làm.
fn change(controls: Controls, change: Change) {
    let Some(service) = table::selected(&TABLE, Service::clone) else {
        return;
    };
    let dependents = match change {
        Change::Start => Vec::new(),
        _ => match act::service::dependents(&service.name) {
            Ok(dependents) => dependents,
            Err(error) => {
                let text = format!("Không đọc được dịch vụ này.\n\n{}", error.message());
                return dialogs::error(controls.window, &text);
            }
        },
    };
    let (action, doing) = match change {
        Change::Start => ("Chạy", "chạy"),
        Change::Stop => ("Dừng", "dừng"),
        Change::Restart => ("Khởi động lại", "khởi động lại"),
    };
    let mut text = String::new();
    if !dependents.is_empty() {
        let names: Vec<&str> = dependents.iter().map(|item| item.title.as_str()).collect();
        let verb = if change == Change::Stop {
            "dừng"
        } else {
            "khởi động lại"
        };
        text = format!(
            "Các dịch vụ sau cần dịch vụ này nên cũng sẽ {verb}: {}.\n\n",
            names.join(", ")
        );
    }
    text += "App không đổi kiểu khởi động của dịch vụ, nên khởi động lại máy là mọi thứ về như cũ.";
    let heading = format!("{action} dịch vụ {}?", service.title);
    let is_dangerous = change != Change::Start;
    if !dialogs::ask(
        controls.window,
        &heading,
        &text,
        action,
        "Hủy",
        is_dangerous,
    ) {
        return;
    }
    let note = format!("Đang {doing} {}...", service.title);
    actions::start(controls, &note, move || {
        let result = match change {
            Change::Start => act::service::start(&service.name),
            Change::Stop => act::service::stop(&service.name, &dependents),
            Change::Restart => act::service::restart(&service.name, &dependents),
        };
        Done::Change(result.map(|()| format!("Đã {doing} {}.", service.title)))
    });
}

pub fn context_menu(controls: Controls, place: POINT) {
    let Some((state, can_stop)) =
        table::selected(&TABLE, |service| (service.state, service.can_stop))
    else {
        return;
    };
    let is_allowed = is_elevated() && !actions::is_busy();
    let chosen = actions::popup(
        controls.window,
        place,
        &[
            Choice::new(1, w!("&Chạy..."), is_allowed && state == State::Stopped),
            Choice::new(2, w!("&Dừng..."), is_allowed && can_stop),
            Choice::new(3, w!("&Khởi động lại..."), is_allowed && can_stop),
            Choice::LINE,
            Choice::new(4, w!("Chép &dòng này"), true),
        ],
    );
    match chosen {
        1 => change(controls, Change::Start),
        2 => change(controls, Change::Stop),
        3 => change(controls, Change::Restart),
        4 => {
            if let Some(line) = table::selected_line(&TABLE) {
                actions::copy(controls.window, &line);
            }
        }
        _ => {}
    }
}

pub fn on_tick(services: Vec<Service>) {
    let running = services
        .iter()
        .filter(|service| service.state == State::Running)
        .count();
    processes::set_status(format!("{} dịch vụ, {running} đang chạy", services.len()));
    table::fill(&TABLE, services);
}
