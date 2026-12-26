//! Tab Chi tiết: mỗi tiến trình một dòng, không gộp.

use std::cmp::Ordering;
use std::sync::Arc;

use super::{Process, Rates};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Hung,
    Suspended,
    Running,
}

impl Status {
    pub fn text(self) -> &'static str {
        match self {
            Status::Hung => "Không phản hồi",
            Status::Suspended => "Tạm dừng",
            Status::Running => "Đang chạy",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub process: Process,
    pub path: Option<Arc<str>>,
    /// `None` là không đọc được, thường vì tiến trình chạy bằng tài khoản của hệ thống.
    pub user: Option<Arc<str>>,
    pub status: Status,
    pub rates: Option<Rates>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Pid,
    Status,
    User,
    Cpu,
    Memory,
    Description,
}

pub const COLUMNS: [Column; 7] = [
    Column::Name,
    Column::Pid,
    Column::Status,
    Column::User,
    Column::Cpu,
    Column::Memory,
    Column::Description,
];

/// So hai dòng theo một cột, chiều tăng dần. Bằng nhau thì theo tên rồi PID, để thứ tự không nhảy.
/// Dòng không đọc được luôn được coi là nhỏ nhất.
pub fn compare(
    a: &Row,
    b: &Row,
    column: Column,
    description: impl Fn(&Row) -> Option<Arc<str>>,
) -> Ordering {
    let cpu = |row: &Row| row.rates.map_or(-1.0, |rates| rates.cpu);
    let by_name = |a: &Row, b: &Row| {
        let lower = |row: &Row| row.process.name.to_lowercase();
        lower(a).cmp(&lower(b))
    };
    let first = match column {
        Column::Name => Ordering::Equal,
        Column::Pid => a.process.key.pid.cmp(&b.process.key.pid),
        Column::Status => a.status.cmp(&b.status),
        Column::User => a.user.cmp(&b.user),
        Column::Cpu => cpu(a).total_cmp(&cpu(b)),
        Column::Memory => a.process.private.cmp(&b.process.private),
        Column::Description => description(a).cmp(&description(b)),
    };
    first
        .then_with(|| by_name(a, b))
        .then_with(|| a.process.key.pid.cmp(&b.process.key.pid))
}

/// `search` là chữ thường. Tìm theo tên, mô tả và PID.
pub fn matches(row: &Row, description: Option<&str>, search: &str) -> bool {
    search.is_empty()
        || row.process.name.to_lowercase().contains(search)
        || description.is_some_and(|text| text.to_lowercase().contains(search))
        || row.process.key.pid.to_string() == search
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::process;

    fn row(pid: u32, name: &str, cpu: Option<f64>) -> Row {
        Row {
            process: process(pid, 1, name, 0),
            path: None,
            user: None,
            status: Status::Running,
            rates: cpu.map(|cpu| Rates {
                cpu,
                ..Default::default()
            }),
        }
    }

    #[test]
    fn sap_xep() {
        let rows = [
            row(3, "b", Some(5.0)),
            row(20, "A", None),
            row(1, "b", Some(9.0)),
        ];
        let order = |column| {
            let mut rows: Vec<&Row> = rows.iter().collect();
            rows.sort_by(|a, b| compare(a, b, column, |_| None));
            rows.iter()
                .map(|row| row.process.key.pid)
                .collect::<Vec<u32>>()
        };
        assert_eq!(order(Column::Name), [20, 1, 3]);
        assert_eq!(order(Column::Pid), [1, 3, 20]);
        assert_eq!(order(Column::Cpu), [20, 3, 1]);
        assert_eq!(order(Column::Description), [20, 1, 3]);
    }

    #[test]
    fn tim() {
        let row = row(42, "Notepad.exe", None);
        assert!(matches(&row, None, ""));
        assert!(matches(&row, None, "note"));
        assert!(matches(&row, Some("Sổ tay"), "sổ"));
        assert!(matches(&row, None, "42"));
        assert!(!matches(&row, None, "4"));
    }
}
