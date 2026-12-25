//! Gộp các tiến trình của cùng một app.

use std::collections::HashMap;

use super::{Process, Rates};

#[derive(Debug, Default)]
pub struct Group {
    /// Vị trí trong danh sách tiến trình.
    pub members: Vec<usize>,
    pub private: u64,
    /// `None` khi chưa tiến trình nào đủ hai lần đọc.
    pub rates: Option<Rates>,
}

/// Gộp theo đường dẫn exe để hai file trùng tên ở hai nơi không bị gộp. Không biết đường dẫn thì
/// theo tên. `svchost.exe` không gộp, vì mỗi tiến trình chứa dịch vụ khác nhau.
pub fn group(
    processes: &[Process],
    paths: &[Option<String>],
    rates: &[Option<Rates>],
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    for (index, process) in processes.iter().enumerate() {
        let path = paths.get(index).and_then(Option::as_deref);
        let key = path.unwrap_or(&process.name).to_lowercase();
        let position = if process.name.eq_ignore_ascii_case("svchost.exe") {
            groups.push(Group::default());
            groups.len() - 1
        } else {
            *known.entry(key).or_insert_with(|| {
                groups.push(Group::default());
                groups.len() - 1
            })
        };
        let group = &mut groups[position];
        group.members.push(index);
        group.private += process.private;
        if let Some(rate) = rates.get(index).copied().flatten() {
            let total = group.rates.get_or_insert_default();
            total.cpu += rate.cpu;
            total.read += rate.read;
            total.written += rate.written;
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::super::tests::process;
    use super::*;

    #[test]
    fn gop_theo_duong_dan() {
        let list = [
            process(1, 1, "a.exe", 0),
            process(2, 1, "A.exe", 0),
            process(3, 1, "a.exe", 0),
            process(4, 1, "a.exe", 0),
        ];
        let path = |text: &str| Some(text.to_owned());
        let paths = [
            path(r"C:\x\a.exe"),
            path(r"c:\X\A.exe"),
            path(r"D:\a.exe"),
            None,
        ];
        let rate = Some(Rates {
            cpu: 2.0,
            read: 1.0,
            written: 0.0,
        });
        let groups = group(&list, &paths, &[rate, rate, None, None]);
        let members: Vec<_> = groups.iter().map(|g| g.members.clone()).collect();
        assert_eq!(members, [vec![0, 1], vec![2], vec![3]]);
        assert_eq!(groups[0].rates.unwrap().cpu, 4.0);
        assert_eq!(groups[1].rates, None);
    }

    #[test]
    fn svchost_khong_gop() {
        let list = [
            process(1, 1, "svchost.exe", 0),
            process(2, 1, "svchost.exe", 0),
        ];
        assert_eq!(group(&list, &[None, None], &[None, None]).len(), 2);
    }
}
