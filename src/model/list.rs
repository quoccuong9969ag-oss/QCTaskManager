//! Các dòng của tab Tiến trình: ba nhóm, sắp xếp, mở nhóm, tìm nhanh.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{Key, Rates};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Section {
    App,
    Background,
    Windows,
}

pub const SECTIONS: [(Section, &str); 3] = [
    (Section::App, "Ứng dụng"),
    (Section::Background, "Chạy nền"),
    (Section::Windows, "Tiến trình Windows"),
];

#[derive(Clone, Debug)]
pub struct Member {
    pub key: Key,
    pub numbers: Numbers,
}

/// Số của cột phải bật riêng.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Meter {
    /// Cột vừa bật, chưa đủ hai lần đọc.
    #[default]
    Waiting,
    Unknown,
    Value(f64),
}

impl Meter {
    fn value(self) -> Option<f64> {
        match self {
            Meter::Value(value) => Some(value),
            _ => None,
        }
    }

    pub fn add(self, other: Self) -> Self {
        match (self, other) {
            (Meter::Value(a), Meter::Value(b)) => Meter::Value(a + b),
            (a, _) => a,
        }
    }
}

/// Các cột số của một dòng.
#[derive(Clone, Copy, Debug, Default)]
pub struct Numbers {
    pub private: u64,
    pub rates: Option<Rates>,
    /// Byte mỗi giây.
    pub network: Meter,
    /// % của bộ phận bận nhất trong card đồ họa.
    pub gpu: Meter,
}

/// Một app, gồm một hoặc nhiều tiến trình.
#[derive(Clone, Debug)]
pub struct Item {
    pub key: Arc<str>,
    /// Tên file exe.
    pub name: Arc<str>,
    pub path: Option<Arc<str>>,
    /// Tên các dịch vụ bên trong, khi đây là tiến trình chứa dịch vụ.
    pub services: Option<Arc<str>>,
    pub section: Section,
    pub numbers: Numbers,
    pub members: Vec<Member>,
}

/// Tên hiển thị và bản chữ thường để tìm và sắp xếp.
#[derive(Clone, Debug)]
pub struct Title {
    pub text: Arc<str>,
    pub lower: Arc<str>,
}

impl Title {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            lower: text.to_lowercase().into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Cpu,
    Memory,
    Transfer,
    Network,
    Gpu,
}

/// Các cột đang hiện. Ở chế độ Ít chi tiết hơn chỉ còn tên.
pub fn columns(is_compact: bool, has_network: bool, has_gpu: bool) -> Vec<Column> {
    if is_compact {
        return vec![Column::Name];
    }
    let mut columns = vec![Column::Name, Column::Cpu, Column::Memory, Column::Transfer];
    columns.extend(has_network.then_some(Column::Network));
    columns.extend(has_gpu.then_some(Column::Gpu));
    columns
}

/// Danh tính của một dòng, không đổi khi danh sách được sắp xếp lại.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Header(Section),
    Group(Arc<str>),
    Member(Key),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Header {
        count: usize,
    },
    /// Vị trí trong danh sách app. `open` là `None` khi app chỉ có một tiến trình.
    Group {
        item: usize,
        open: Option<bool>,
    },
    Member {
        item: usize,
        member: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: Id,
    pub kind: Kind,
}

pub struct View {
    pub sort: Column,
    pub descending: bool,
    /// Chữ thường.
    pub search: String,
    pub open: HashSet<Arc<str>>,
    /// Ít chi tiết hơn: chỉ các app có cửa sổ, không chia nhóm, không lọc theo ô tìm vì ô đó bị giấu.
    pub is_compact: bool,
}

/// `titles` cùng thứ tự với `items`. `held` là vị trí các dòng ở lần trước: có thì giữ nguyên thứ tự
/// đó, dòng mới xếp sau, để người dùng không bấm nhầm khi đang trỏ vào danh sách.
pub fn rows(
    items: &[Item],
    titles: &[Title],
    view: &View,
    held: Option<&HashMap<Id, usize>>,
) -> Vec<Row> {
    let search = view.search.trim();
    let mut order: Vec<usize> = (0..items.len().min(titles.len()))
        .filter(|&index| match view.is_compact {
            true => items[index].section == Section::App,
            false => {
                search.is_empty()
                    || titles[index].lower.contains(search)
                    || items[index].name.to_lowercase().contains(search)
            }
        })
        .collect();
    let place = |id: Id| held.map(|held| held.get(&id).copied().unwrap_or(usize::MAX));
    let places: HashMap<usize, usize> = order
        .iter()
        .filter_map(|&index| Some((index, place(Id::Group(items[index].key.clone()))?)))
        .collect();
    order.sort_by(|&a, &b| {
        let (first, second) = (&items[a], &items[b]);
        let by_name = || {
            titles[a]
                .lower
                .cmp(&titles[b].lower)
                .then_with(|| first.key.cmp(&second.key))
        };
        first
            .section
            .cmp(&second.section)
            .then_with(|| places.get(&a).cmp(&places.get(&b)))
            .then_with(|| match view.sort {
                Column::Name if view.descending => by_name().reverse(),
                Column::Name => by_name(),
                column => compare(column, &first.numbers, &second.numbers, view.descending)
                    .then_with(by_name),
            })
    });

    let mut rows = Vec::with_capacity(order.len() + SECTIONS.len());
    for (section, _) in SECTIONS {
        let inside = order
            .iter()
            .filter(|&&index| items[index].section == section);
        let count = inside.clone().count();
        if count == 0 {
            continue;
        }
        if !view.is_compact {
            rows.push(Row {
                id: Id::Header(section),
                kind: Kind::Header { count },
            });
        }
        for &item in inside {
            let app = &items[item];
            let can_open = app.members.len() > 1 && !view.is_compact;
            let open = can_open.then(|| view.open.contains(&app.key));
            rows.push(Row {
                id: Id::Group(app.key.clone()),
                kind: Kind::Group { item, open },
            });
            if open != Some(true) {
                continue;
            }
            let mut members: Vec<usize> = (0..app.members.len()).collect();
            members.sort_by(|&a, &b| {
                let (a, b) = (&app.members[a], &app.members[b]);
                place(Id::Member(a.key))
                    .cmp(&place(Id::Member(b.key)))
                    .then_with(|| compare(view.sort, &a.numbers, &b.numbers, view.descending))
                    .then_with(|| a.key.pid.cmp(&b.key.pid))
            });
            rows.extend(members.into_iter().map(|member| Row {
                id: Id::Member(app.members[member].key),
                kind: Kind::Member { item, member },
            }));
        }
    }
    rows
}

/// So theo cột số. Dòng chưa có số luôn nằm cuối.
fn compare(column: Column, a: &Numbers, b: &Numbers, descending: bool) -> Ordering {
    let value = |numbers: &Numbers| match column {
        Column::Name => None,
        Column::Memory => Some(numbers.private as f64),
        Column::Cpu => numbers.rates.map(|r| r.cpu),
        Column::Transfer => numbers.rates.map(|r| r.read + r.written),
        Column::Network => numbers.network.value(),
        Column::Gpu => numbers.gpu.value(),
    };
    match (value(a), value(b)) {
        (Some(a), Some(b)) if descending => b.total_cmp(&a),
        (Some(a), Some(b)) => a.total_cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, section: Section, cpu: Option<f64>, members: u32) -> Item {
        let rates = cpu.map(|cpu| Rates {
            cpu,
            ..Rates::default()
        });
        Item {
            key: name.into(),
            name: name.into(),
            path: None,
            services: None,
            section,
            numbers: Numbers {
                rates,
                ..Numbers::default()
            },
            members: (0..members)
                .map(|pid| Member {
                    key: Key { pid, created: 1 },
                    numbers: Numbers {
                        private: u64::from(pid),
                        rates,
                        ..Numbers::default()
                    },
                })
                .collect(),
        }
    }

    fn view(sort: Column, descending: bool) -> View {
        View {
            sort,
            descending,
            search: String::new(),
            open: HashSet::new(),
            is_compact: false,
        }
    }

    #[test]
    fn it_chi_tiet_hon() {
        let items = [
            item("nen", Section::Background, None, 1),
            item("b", Section::App, None, 3),
            item("a", Section::App, None, 1),
        ];
        let mut view = view(Column::Name, false);
        view.is_compact = true;
        view.search = "khong co".to_owned();
        view.open.insert("b".into());
        assert_eq!(names(&items, &view, None), ["a", "b"]);
        assert_eq!(columns(true, true, true), [Column::Name]);
        assert_eq!(columns(false, false, true).len(), 5);
    }

    #[test]
    fn cot_phai_bat_rieng() {
        let [mut low, mut high, unknown] =
            ["a", "b", "c"].map(|name| item(name, Section::App, None, 1));
        low.numbers.network = Meter::Value(1.0);
        high.numbers.network = Meter::Value(2.0).add(Meter::Value(3.0));
        assert_eq!(high.numbers.network, Meter::Value(5.0));
        assert_eq!(Meter::Unknown.add(Meter::Unknown), Meter::Unknown);
        // Dòng chưa có số luôn nằm cuối.
        let rows = names(&[unknown, low, high], &view(Column::Network, true), None);
        assert_eq!(rows, ["[3]", "b", "a", "c"]);
    }

    fn names(items: &[Item], view: &View, held: Option<&HashMap<Id, usize>>) -> Vec<String> {
        let titles: Vec<_> = items.iter().map(|i| Title::new(&i.name)).collect();
        rows(items, &titles, view, held)
            .into_iter()
            .map(|row| match row.kind {
                Kind::Header { count } => format!("[{count}]"),
                Kind::Group { item, .. } => items[item].name.to_string(),
                Kind::Member { member, .. } => format!("-{member}"),
            })
            .collect()
    }

    #[test]
    fn chia_nhom_va_sap_xep() {
        let items = [
            item("b", Section::Windows, Some(9.0), 1),
            item("C", Section::App, Some(1.0), 1),
            item("a", Section::App, Some(5.0), 1),
            item("d", Section::App, None, 1),
        ];
        let by_name = names(&items, &view(Column::Name, false), None);
        assert_eq!(by_name, ["[3]", "a", "C", "d", "[1]", "b"]);
        let by_cpu = names(&items, &view(Column::Cpu, true), None);
        assert_eq!(by_cpu, ["[3]", "a", "C", "d", "[1]", "b"]);
        // Tăng dần thì dòng chưa có số vẫn ở cuối.
        let by_cpu = names(&items, &view(Column::Cpu, false), None);
        assert_eq!(by_cpu, ["[3]", "C", "a", "d", "[1]", "b"]);
    }

    #[test]
    fn mo_nhom() {
        let items = [item("a", Section::App, Some(1.0), 3)];
        let mut view = view(Column::Memory, true);
        assert_eq!(names(&items, &view, None), ["[1]", "a"]);
        view.open.insert("a".into());
        assert_eq!(names(&items, &view, None), ["[1]", "a", "-2", "-1", "-0"]);
    }

    #[test]
    fn tim_nhanh() {
        let items = [
            item("Chrome.exe", Section::App, None, 1),
            item("word.exe", Section::App, None, 1),
        ];
        let mut view = view(Column::Name, false);
        view.search = " chr ".to_owned();
        assert_eq!(names(&items, &view, None), ["[1]", "Chrome.exe"]);
        view.search = "khong co".to_owned();
        assert!(names(&items, &view, None).is_empty());
    }

    #[test]
    fn giu_thu_tu() {
        let items = [
            item("a", Section::App, Some(1.0), 1),
            item("b", Section::App, Some(2.0), 1),
            item("moi", Section::App, Some(99.0), 1),
        ];
        let group = |name: &str| Id::Group(name.into());
        let held = HashMap::from([(group("a"), 1), (group("b"), 2)]);
        let view = view(Column::Cpu, true);
        assert_eq!(names(&items, &view, Some(&held)), ["[3]", "a", "b", "moi"]);
        assert_eq!(names(&items, &view, None), ["[3]", "moi", "b", "a"]);
    }
}
