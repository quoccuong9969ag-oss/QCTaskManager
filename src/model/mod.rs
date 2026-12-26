//! Tính toán trên số liệu đã đọc. Không gọi Windows nên thử được ở mọi hệ điều hành.

pub mod details;
pub mod diagnose;
pub mod explain;
pub mod group;
pub mod list;
pub mod performance;
pub mod rules;
pub mod text;
pub mod tree;
pub mod tweak;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Một giây tính bằng đơn vị 100 nano giây mà Windows dùng.
const TICKS_PER_SECOND: f64 = 10_000_000.0;

/// Windows dùng lại PID, nên một tiến trình được nhận ra bằng PID và giờ tạo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub pid: u32,
    pub created: u64,
}

#[derive(Clone, Debug)]
pub struct Process {
    pub key: Key,
    pub parent: u32,
    pub session: u32,
    pub threads: u32,
    pub name: Arc<str>,
    /// Kernel + user từ lúc tiến trình được tạo, đơn vị 100 nano giây.
    pub cpu_time: u64,
    /// RAM riêng, tính bằng byte.
    pub private: u64,
    /// Bộ nhớ cam kết, tính bằng byte.
    pub commit: u64,
    /// Số byte đã đọc và ghi, gồm cả bộ nhớ đệm và thiết bị khác ổ đĩa.
    pub read: u64,
    pub written: u64,
    /// Mọi luồng đang bị Windows tạm dừng, thường là app Store chạy nền.
    pub is_suspended: bool,
}

/// Một lần đọc danh sách. `at` là thời điểm trên đồng hồ chỉ chạy tới.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub at: Duration,
    pub processes: Vec<Process>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rates {
    /// % của toàn máy.
    pub cpu: f64,
    /// Byte mỗi giây.
    pub read: f64,
    pub written: f64,
}

/// Tốc độ của từng tiến trình trong `after`, đúng thứ tự. `None` là chưa đủ hai lần đọc.
///
/// Khoảng cách dài gấp nhiều lần `interval` là do máy vừa ngủ dậy: bỏ cả nhịp đó.
pub fn rates(
    before: &Snapshot,
    after: &Snapshot,
    interval: Duration,
    threads: u32,
) -> Vec<Option<Rates>> {
    let elapsed = after.at.saturating_sub(before.at);
    let is_usable =
        !elapsed.is_zero() && elapsed <= interval * 3 + Duration::from_secs(2) && threads > 0;
    if !is_usable {
        return vec![None; after.processes.len()];
    }
    let seconds = elapsed.as_secs_f64();
    let capacity = seconds * TICKS_PER_SECOND * f64::from(threads);
    let old: HashMap<Key, &Process> = before.processes.iter().map(|p| (p.key, p)).collect();
    let mut result: Vec<Option<Rates>> = after
        .processes
        .iter()
        .map(|new| {
            let old = old.get(&new.key)?;
            let change = |new: u64, old: u64| new.saturating_sub(old) as f64;
            Some(Rates {
                cpu: change(new.cpu_time, old.cpu_time) / capacity * 100.0,
                read: change(new.read, old.read) / seconds,
                written: change(new.written, old.written) / seconds,
            })
        })
        .collect();
    // Đồng hồ CPU của Windows nhảy từng nấc nên tổng có thể nhỉnh hơn 100%.
    let total: f64 = result.iter().flatten().map(|r| r.cpu).sum();
    if total > 100.0 {
        for rate in result.iter_mut().flatten() {
            rate.cpu *= 100.0 / total;
        }
    }
    result
}

/// Thời gian CPU của cả máy, đơn vị 100 nano giây. Windows đã tính `idle` vào trong `kernel`.
#[derive(Clone, Copy, Debug)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// % CPU toàn máy giữa hai lần đọc.
pub fn total_cpu(before: CpuTimes, after: CpuTimes) -> Option<f64> {
    let change = |new: u64, old: u64| new.checked_sub(old);
    let all = change(after.kernel, before.kernel)? + change(after.user, before.user)?;
    let idle = change(after.idle, before.idle)?;
    (all > 0).then(|| (all.saturating_sub(idle) as f64 / all as f64 * 100.0).clamp(0.0, 100.0))
}

/// Đường dẫn exe trong dòng lệnh của một dịch vụ.
pub fn service_exe(command: &str, windows: &str) -> Option<String> {
    let command = command.trim();
    let path = if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        // Không có ngoặc kép: lấy tới hết ".exe" đầu tiên, vì đường dẫn có thể có dấu cách.
        let end = command.to_ascii_lowercase().find(".exe")? + ".exe".len();
        command.get(..end)?
    };
    let path = path.strip_prefix(r"\??\").unwrap_or(path);
    let lower = path.to_ascii_lowercase();
    for prefix in [r"\systemroot\", r"%systemroot%\", r"%windir%\"] {
        if lower.starts_with(prefix) {
            return Some(format!(r"{windows}\{}", &path[prefix.len()..]));
        }
    }
    (!path.is_empty()).then(|| path.to_owned())
}

/// Đổi `\Device\HarddiskVolume3\...` sang `C:\...`. `drives` gồm chữ ổ và tên thiết bị của nó.
pub fn drive_path(device_path: &str, drives: &[(String, String)]) -> Option<String> {
    drives.iter().find_map(|(letter, device)| {
        let rest = device_path.strip_prefix(device.as_str())?;
        rest.starts_with('\\').then(|| format!("{letter}{rest}"))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn process(pid: u32, created: u64, name: &str, cpu_time: u64) -> Process {
        Process {
            key: Key { pid, created },
            parent: 0,
            session: 1,
            threads: 1,
            name: name.into(),
            cpu_time,
            private: 0,
            commit: 0,
            read: 0,
            written: 0,
            is_suspended: false,
        }
    }

    fn at(seconds: u64, processes: Vec<Process>) -> Snapshot {
        Snapshot {
            at: Duration::from_secs(seconds),
            processes,
        }
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn mot_luong_chay_het_suc() {
        for (threads, expected) in [(2, 50.0), (4, 25.0), (16, 6.25)] {
            let old = at(10, vec![process(8, 1, "a", 0)]);
            let new = at(11, vec![process(8, 1, "a", 10_000_000)]);
            let rate = rates(&old, &new, SECOND, threads)[0].unwrap();
            assert!((rate.cpu - expected).abs() < 1e-9);
        }
    }

    #[test]
    fn doc_ghi_moi_giay() {
        let old = at(10, vec![process(8, 1, "a", 0)]);
        let mut new = at(12, vec![process(8, 1, "a", 0)]);
        (new.processes[0].read, new.processes[0].written) = (4096, 1000);
        let rate = rates(&old, &new, SECOND, 4)[0].unwrap();
        assert_eq!((rate.read, rate.written), (2048.0, 500.0));
    }

    #[test]
    fn pid_dung_lai_khong_lay_so_cu() {
        let old = at(10, vec![process(8, 1, "a", 9)]);
        let new = at(11, vec![process(8, 2, "b", 10_000_000)]);
        assert_eq!(rates(&old, &new, SECOND, 4), [None]);
    }

    #[test]
    fn tien_trinh_bien_mat() {
        let old = at(10, vec![process(8, 1, "a", 0), process(9, 1, "b", 0)]);
        let new = at(11, vec![process(9, 1, "b", 0)]);
        assert_eq!(rates(&old, &new, SECOND, 4), [Some(Rates::default())]);
    }

    #[test]
    fn dong_ho_dung_yen_hoac_may_ngu() {
        let old = at(10, vec![process(8, 1, "a", 0)]);
        for seconds in [9, 10, 4000] {
            let new = at(seconds, vec![process(8, 1, "a", 5)]);
            assert_eq!(rates(&old, &new, SECOND, 4), [None]);
        }
    }

    #[test]
    fn tong_khong_vuot_100() {
        let old = at(10, vec![process(8, 1, "a", 0), process(9, 1, "b", 0)]);
        let new = at(
            11,
            vec![
                process(8, 1, "a", 30_000_000),
                process(9, 1, "b", 20_000_000),
            ],
        );
        let result = rates(&old, &new, SECOND, 4);
        let total: f64 = result.iter().flatten().map(|r| r.cpu).sum();
        assert!((total - 100.0).abs() < 1e-9);
        assert!((result[0].unwrap().cpu - 60.0).abs() < 1e-9);
    }

    #[test]
    fn cpu_toan_may() {
        let times = |idle, kernel, user| CpuTimes { idle, kernel, user };
        assert_eq!(total_cpu(times(0, 0, 0), times(75, 80, 20)), Some(25.0));
        assert_eq!(total_cpu(times(1, 1, 1), times(1, 1, 1)), None);
        assert_eq!(total_cpu(times(5, 5, 5), times(1, 1, 1)), None);
    }

    #[test]
    fn duong_dan_dich_vu() {
        let find = |command| service_exe(command, r"C:\Windows");
        let is = |command, path: &str| assert_eq!(find(command).as_deref(), Some(path));
        is(r#""C:\A b\c.exe" -k x"#, r"C:\A b\c.exe");
        is(r"C:\A b\c.exe -k x", r"C:\A b\c.exe");
        is(
            r"%SystemRoot%\system32\svchost.exe -k netsvcs",
            r"C:\Windows\system32\svchost.exe",
        );
        is(r"\SystemRoot\x.exe", r"C:\Windows\x.exe");
        is(r"\??\C:\x.exe", r"C:\x.exe");
        assert_eq!(find(""), None);
        assert_eq!(find("khong co duoi"), None);
    }

    #[test]
    fn doi_ten_thiet_bi_sang_chu_o() {
        let drives = [
            ("C:".to_owned(), r"\Device\HarddiskVolume3".to_owned()),
            ("D:".to_owned(), r"\Device\HarddiskVolume31".to_owned()),
        ];
        let find = |path| drive_path(path, &drives);
        assert_eq!(find(r"\Device\HarddiskVolume3\a.exe").unwrap(), r"C:\a.exe");
        assert_eq!(
            find(r"\Device\HarddiskVolume31\a.exe").unwrap(),
            r"D:\a.exe"
        );
        assert_eq!(find(r"\Device\Mup\a.exe"), None);
    }
}
