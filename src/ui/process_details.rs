//! Tab Chi tiết: mỗi tiến trình một dòng.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT};
use windows::Win32::UI::Controls::WC_LISTVIEWW;
use windows::core::w;

use super::processes::{self, Selection};
use super::table::{self, Column, Event, Line, Table};
use super::{actions, list};
use crate::act::Target;
use crate::model::details::{self, COLUMNS, Row};
use crate::model::{Key, text, tree};
use crate::read::worker::Details;

const HEADS: [Column; COLUMNS.len()] = [
    column("Tên", 170, false),
    column("PID", 60, true),
    column("Trạng thái", 110, false),
    column("Tên người dùng", 120, false),
    column("CPU", 60, true),
    column("RAM", 80, true),
    column("Mô tả", 250, false),
];

const fn column(title: &'static str, width: i32, is_number: bool) -> Column {
    Column {
        title,
        width,
        is_number,
    }
}

struct Shown {
    row: Row,
    /// Tên app ghi trong file.
    description: Option<Arc<str>>,
}

impl Line for Shown {
    type Key = Key;

    fn key(&self) -> Key {
        self.row.process.key
    }

    fn text(&self, column: usize) -> String {
        let row = &self.row;
        match COLUMNS.get(column) {
            Some(details::Column::Name) => row.process.name.to_string(),
            Some(details::Column::Pid) => row.process.key.pid.to_string(),
            Some(details::Column::Status) => row.status.text().to_owned(),
            Some(details::Column::User) => row.user.as_deref().unwrap_or(text::UNKNOWN).to_owned(),
            Some(details::Column::Cpu) => text::cpu(row.rates),
            Some(details::Column::Memory) => text::memory(row.process.private),
            Some(details::Column::Description) => {
                self.description.as_deref().unwrap_or_default().to_owned()
            }
            None => String::new(),
        }
    }
}

thread_local! {
    static TABLE: RefCell<Option<Table<Shown>>> = const { RefCell::new(None) };
    /// Mọi tiến trình của nhịp gần nhất, kể cả dòng bị ô tìm lọc đi.
    static ALL: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
}

pub fn create(window: HWND, id: usize, dpi: i32) -> windows::core::Result<HWND> {
    let list = super::create_child(window, WC_LISTVIEWW, w!("Chi tiết"), list::style(), id)?;
    table::start(&TABLE, list, &HEADS, dpi);
    Ok(list)
}

pub fn stop() {
    drop(TABLE.take());
    ALL.take();
}

pub fn apply_dpi(dpi: i32) {
    table::apply_dpi(&TABLE, dpi);
}

pub fn on_activate() {
    table::on_activate(&TABLE);
}

pub fn on_tick(tick: Details) {
    ALL.set(tick.rows);
    rebuild();
}

/// Lọc, sắp xếp rồi vẽ phần thay đổi.
pub fn rebuild() {
    let Some((sort, descending, held)) = table::with(&TABLE, |table| {
        let places = table.rows.iter().enumerate();
        let places: HashMap<Key, usize> = places.map(|(at, row)| (row.key(), at)).collect();
        (table.sort, table.descending, places)
    }) else {
        return;
    };
    let is_held = processes::should_hold(is_selected(), super::controls().map(|c| c.details));
    show(sort, descending, is_held.then_some(held));
}

fn is_selected() -> bool {
    table::selected(&TABLE, |_| ()).is_some()
}

fn show(sort: usize, descending: bool, held: Option<HashMap<Key, usize>>) {
    let search = processes::search_text();
    let all = ALL.with_borrow(Vec::clone);
    let descriptions = processes::names(all.iter().map(|row| row.path.as_ref()));
    let mut rows: Vec<Shown> = all
        .into_iter()
        .zip(descriptions)
        .map(|(row, description)| Shown { row, description })
        .filter(|shown| details::matches(&shown.row, shown.description.as_deref(), &search))
        .collect();
    let column = COLUMNS.get(sort).copied().unwrap_or(COLUMNS[0]);
    let described: HashMap<Key, Option<Arc<str>>> = match column {
        details::Column::Description => rows
            .iter()
            .map(|shown| (shown.key(), shown.description.clone()))
            .collect(),
        _ => HashMap::new(),
    };
    rows.sort_by(|a, b| {
        // Đang giữ thứ tự: dòng cũ ở nguyên chỗ, dòng mới xuống cuối.
        if let Some(held) = &held {
            let place = |shown: &Shown| held.get(&shown.key()).copied().unwrap_or(usize::MAX);
            let order = place(a).cmp(&place(b));
            if order.is_ne() {
                return order;
            }
        }
        let find = |row: &Row| described.get(&row.process.key).cloned().flatten();
        let order = details::compare(&a.row, &b.row, column, find);
        if descending { order.reverse() } else { order }
    });
    if table::set_rows(&TABLE, rows) {
        processes::update_actions();
    }
}

/// # Safety
/// `lparam` phải là con trỏ mà danh sách gửi kèm `WM_NOTIFY`.
pub unsafe fn on_notify(lparam: LPARAM) -> LRESULT {
    // SAFETY: cùng điều kiện với hàm này.
    let (result, event) = unsafe { table::on_notify(&TABLE, lparam) };
    match event {
        Event::None => {}
        Event::Selected => actions::on_selection(),
        Event::Sorted => {
            if let Some((sort, descending)) =
                table::with(&TABLE, |table| (table.sort, table.descending))
            {
                show(sort, descending, None);
            }
        }
    }
    result
}

fn target(row: &Row) -> Target {
    Target {
        key: row.process.key,
        name: row.process.name.clone(),
        path: row.path.clone(),
    }
}

pub fn selection() -> Option<Selection> {
    let line = table::selected_line(&TABLE)?;
    table::selected(&TABLE, |shown| Selection {
        name: format!(
            "{} (PID {})",
            shown.row.process.name, shown.row.process.key.pid
        ),
        path: shown.row.path.clone(),
        targets: vec![target(&shown.row)],
        line,
    })
}

/// Tiến trình đang chọn cùng mọi tiến trình do nó mở.
pub fn tree() -> Vec<Target> {
    let Some(root) = table::selected(&TABLE, Line::key) else {
        return Vec::new();
    };
    ALL.with_borrow(|rows| {
        let processes: Vec<_> = rows.iter().map(|row| row.process.clone()).collect();
        tree::of(root, &processes)
            .iter()
            .filter_map(|process| rows.iter().find(|row| row.process.key == process.key))
            .map(target)
            .collect()
    })
}

pub fn selected_place() -> POINT {
    table::selected_place(&TABLE)
}
