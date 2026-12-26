//! Gộp các tiến trình của cùng một app.

use std::collections::HashMap;
use std::sync::Arc;

use super::{Process, Rates};

#[derive(Debug, Default)]
pub struct Group {
    /// Vị trí trong danh sách tiến trình.
    pub members: Vec<usize>,
    pub private: u64,
    /// `None` khi chưa tiến trình nào đủ hai lần đọc.
    pub rates: Option<Rates>,
}

/// Khóa để gộp. Theo đường dẫn exe để hai file trùng tên ở hai nơi không bị gộp; không biết đường
/// dẫn thì theo tên. `svchost.exe` không gộp, vì mỗi tiến trình chứa dịch vụ khác nhau.
pub fn key(process: &Process, path: Option<&str>) -> Arc<str> {
    if process.name.eq_ignore_ascii_case("svchost.exe") {
        return format!("svchost.exe#{}-{}", process.key.pid, process.key.created).into();
    }
    path.unwrap_or(&process.name).to_lowercase().into()
}

/// `keys` và `rates` cùng thứ tự với `processes`.
pub fn group(processes: &[Process], keys: &[Arc<str>], rates: &[Option<Rates>]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut known: HashMap<&str, usize> = HashMap::new();
    for (index, (process, key)) in processes.iter().zip(keys).enumerate() {
        let position = *known.entry(key).or_insert_with(|| {
            groups.push(Group::default());
            groups.len() - 1
        });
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

    fn grouped(list: &[Process], paths: &[Option<&str>], rates: &[Option<Rates>]) -> Vec<Group> {
        let keys: Vec<_> = list
            .iter()
            .zip(paths)
            .map(|(p, path)| key(p, *path))
            .collect();
        group(list, &keys, rates)
    }

    #[test]
    fn gop_theo_duong_dan() {
        let list = [
            process(1, 1, "a.exe", 0),
            process(2, 1, "A.exe", 0),
            process(3, 1, "a.exe", 0),
            process(4, 1, "a.exe", 0),
        ];
        let paths = [
            Some(r"C:\x\a.exe"),
            Some(r"c:\X\A.exe"),
            Some(r"D:\a.exe"),
            None,
        ];
        let rate = Some(Rates {
            cpu: 2.0,
            read: 1.0,
            written: 0.0,
        });
        let groups = grouped(&list, &paths, &[rate, rate, None, None]);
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
        assert_eq!(grouped(&list, &[None, None], &[None, None]).len(), 2);
    }
}
