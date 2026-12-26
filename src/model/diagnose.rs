//! Vì sao máy chậm: đổi số đã đọc thành kết luận. Không gọi Windows nên thử được ở mọi hệ điều hành.
//!
//! Ngưỡng là kinh nghiệm, không phải chuẩn của Microsoft. Chỉnh ở nhóm hằng số ngay dưới đây.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use super::explain::Explanation;
use super::performance::Memory;
use super::text;

/// Một nhịp chẩn đoán, không phụ thuộc tốc độ làm mới.
pub const TICK: Duration = Duration::from_secs(2);
/// Đúng liền từng này nhịp mới hiện, sai liền từng này nhịp mới tắt.
const TO_SHOW: u32 = 5;
const TO_HIDE: u32 = 3;
/// Windows đã tự chờ 5 giây trước khi báo cửa sổ treo.
const TO_SHOW_HUNG: u32 = 2;
const MAX_FINDINGS: usize = 4;
const MAX_CULPRITS: usize = 3;

const LOW_MEMORY_FREE: f64 = 10.0;
const LOW_MEMORY_PAGES: f64 = 200.0;
const HIGH_MEMORY_USED: f64 = 80.0;
/// % của một luồng CPU.
const ONE_APP_THREAD: f64 = 80.0;
/// Phần của CPU đang dùng mà một app phải chiếm để khỏi nói thêm "CPU đầy".
const ONE_APP_SHARE: f64 = 0.5;
const FULL_CPU: f64 = 90.0;
const BUSY_DISK: f64 = 90.0;
const SLOW_DISK_MS: f64 = 50.0;
const SLOW_DISK_BUSY: f64 = 50.0;
const DRIVERS_CPU: f64 = 5.0;
const LOW_DRIVE_FREE: f64 = 10.0;
const HIGH_COMMIT: f64 = 90.0;
const LONG_UPTIME: Duration = Duration::from_secs(7 * 24 * 3600);

/// Một app, gồm mọi tiến trình của nó.
#[derive(Clone, Debug, Default)]
pub struct App {
    /// Khoá của nhóm ở tab Tiến trình.
    pub key: Arc<str>,
    pub name: Arc<str>,
    /// Tên dịch vụ bên trong, khi đây là tiến trình chứa dịch vụ.
    pub services: Option<Arc<str>>,
    /// % của toàn máy.
    pub cpu: Option<f64>,
    /// Byte đọc và ghi mỗi giây.
    pub transfer: Option<f64>,
    pub private: u64,
    pub commit: u64,
    pub is_hung: bool,
    pub explanation: Option<Explanation>,
}

#[derive(Clone, Debug, Default)]
pub struct Disk {
    /// Chữ ổ, như `C: D:`. Có thể rỗng.
    pub letters: String,
    pub busy: f64,
    pub delay_ms: Option<f64>,
    /// `true` là HDD, `false` là SSD.
    pub is_spinning: Option<bool>,
}

/// Số đo của một nhịp. Số không đọc được là `None`.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    /// Từ nhịp trước tới nhịp này.
    pub elapsed: Duration,
    pub threads: u32,
    pub cpu: Option<f64>,
    pub memory: Option<Memory>,
    pub pages_input: Option<f64>,
    pub drivers: Option<f64>,
    pub disks: Option<Vec<Disk>>,
    /// Tổng và phần còn trống của ổ chứa Windows.
    pub drive: Option<(u64, u64)>,
    pub uptime: Duration,
    pub apps: Vec<App>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub title: String,
    pub culprit: String,
    pub advice: String,
    /// Khoá của app để mở ở tab Tiến trình.
    pub app: Option<Arc<str>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Người dùng đã tạm dừng làm mới, nên không kết luận.
    pub is_paused: bool,
    /// Chưa đủ số nhịp để nói là máy không sao.
    pub is_measuring: bool,
    pub findings: Vec<Finding>,
    /// Không phải nguyên nhân làm chậm máy.
    pub reminders: Vec<String>,
    /// Phần không đọc được ở nhịp này, nên không kết luận.
    pub unread: Vec<&'static str>,
    pub uptime: Duration,
}

impl Report {
    /// Kết luận nặng nhất, cho dòng cuối cửa sổ.
    pub fn summary(&self) -> Option<String> {
        let first = self.findings.first()?;
        Some(match first.culprit.is_empty() {
            true => format!("(!) {}", first.title),
            false => format!("(!) {}. {}", first.title, first.culprit),
        })
    }
}

/// Đếm số nhịp đúng và sai liền nhau, để kết luận không nhấp nháy.
#[derive(Clone, Copy, Debug, Default)]
struct Streak {
    yes: u32,
    no: u32,
    is_on: bool,
}

impl Streak {
    fn add(&mut self, is_true: Option<bool>, ticks: u32, to_show: u32) -> bool {
        if is_true == Some(true) {
            self.yes = self.yes.saturating_add(ticks);
            self.no = 0;
            self.is_on |= self.yes >= to_show;
        } else {
            // Không đọc được thì cũng đếm lại từ đầu.
            self.yes = 0;
            self.no = self.no.saturating_add(ticks);
            self.is_on &= self.no < TO_HIDE;
        }
        self.is_on
    }
}

#[derive(Default)]
pub struct Diagnosis {
    ticks: u32,
    low_memory: Streak,
    high_memory: Streak,
    full_cpu: Streak,
    busy_disk: Streak,
    slow_disk: Streak,
    drivers: Streak,
    low_drive: Streak,
    high_commit: Streak,
    /// Theo khoá của app.
    hung: HashMap<Arc<str>, Streak>,
    greedy: HashMap<Arc<str>, Streak>,
}

fn share(part: u64, all: u64) -> Option<f64> {
    (all > 0).then(|| part as f64 / all as f64 * 100.0)
}

/// Các app đang đạt điều kiện đủ lâu. App đã đóng thì quên luôn.
fn lasting<'a>(
    streaks: &mut HashMap<Arc<str>, Streak>,
    apps: &'a [App],
    ticks: u32,
    to_show: u32,
    is_true: impl Fn(&App) -> Option<bool>,
) -> Vec<&'a App> {
    let mut old = std::mem::take(streaks);
    let mut found = Vec::new();
    for app in apps {
        let mut streak = old.remove(&app.key).unwrap_or_default();
        let is_true = is_true(app);
        if streak.add(is_true, ticks, to_show) {
            found.push(app);
        }
        if streak.is_on || streak.yes > 0 {
            streaks.insert(app.key.clone(), streak);
        }
    }
    found
}

/// Những app đứng đầu theo một số đo; bỏ app không dùng gì.
fn top(apps: &[App], of: impl Fn(&App) -> f64) -> Vec<&App> {
    let mut apps: Vec<&App> = apps.iter().filter(|app| of(app) > 0.0).collect();
    apps.sort_by(|a, b| of(b).total_cmp(&of(a)));
    apps.truncate(MAX_CULPRITS);
    apps
}

/// Tên app; tiến trình chứa dịch vụ thì ghi tên dịch vụ.
fn name(app: &App) -> String {
    match &app.services {
        Some(services) if app.name.eq_ignore_ascii_case("svchost.exe") => {
            let mut titles = services.split(", ");
            let first = titles.next().unwrap_or_default();
            match titles.count() {
                0 => format!("dịch vụ {first}"),
                more => format!("dịch vụ {first} và {more} dịch vụ khác"),
            }
        }
        _ => {
            let name = &*app.name;
            let is_exe = name.len() > 4 && name.to_lowercase().ends_with(".exe");
            // Bốn byte cuối là chữ ASCII nên cắt được.
            if is_exe {
                &name[..name.len() - 4]
            } else {
                name
            }
            .to_owned()
        }
    }
}

fn names(label: &str, apps: &[&App], value: impl Fn(&App) -> String) -> String {
    if apps.is_empty() {
        return String::new();
    }
    let list: Vec<String> = apps
        .iter()
        .map(|app| format!("{} ({})", name(app), value(app)))
        .collect();
    format!("{label}: {}", list.join(", "))
}

fn percent(value: f64) -> String {
    text::percent(Some(value))
}

impl Diagnosis {
    pub fn add(&mut self, reading: &Reading) -> Report {
        // Làm mới 4 giây một lần thì một lần đọc tính là 2 nhịp.
        let ticks = (reading.elapsed.as_secs_f64() / TICK.as_secs_f64()).round() as u32;
        let ticks = ticks.max(1);
        self.ticks = self.ticks.saturating_add(ticks);
        let apps = reading.apps.as_slice();
        let threads = f64::from(reading.threads.max(1));
        let memory = reading.memory.as_ref();
        let free = memory.and_then(|m| share(m.free, m.total));
        let commit = memory.and_then(|m| share(m.commit, m.commit_limit));
        let drive_free = reading.drive.and_then(|(all, free)| share(free, all));
        let disk = reading
            .disks
            .iter()
            .flatten()
            .max_by(|a, b| a.busy.total_cmp(&b.busy));
        // Ổ chậm có thể không phải ổ bận nhất.
        let slowest = reading
            .disks
            .iter()
            .flatten()
            .filter(|disk| disk.busy > SLOW_DISK_BUSY)
            .max_by(|a, b| {
                a.delay_ms
                    .unwrap_or(0.0)
                    .total_cmp(&b.delay_ms.unwrap_or(0.0))
            });

        let mut add = |streak: fn(&mut Self) -> &mut Streak, is_true: Option<bool>| {
            streak(self).add(is_true, ticks, TO_SHOW)
        };
        let is_free_low = free.map(|free| free < LOW_MEMORY_FREE);
        let low_memory = add(
            |all| &mut all.low_memory,
            is_free_low
                .zip(reading.pages_input)
                .map(|(is_low, pages)| is_low && pages > LOW_MEMORY_PAGES),
        );
        let high_memory = add(
            |all| &mut all.high_memory,
            free.map(|free| 100.0 - free >= HIGH_MEMORY_USED),
        );
        let high_commit = add(
            |all| &mut all.high_commit,
            commit.map(|commit| commit >= HIGH_COMMIT),
        );
        let full_cpu = add(|all| &mut all.full_cpu, reading.cpu.map(|c| c >= FULL_CPU));
        let has_disks = reading.disks.is_some();
        let busy_disk = add(
            |all| &mut all.busy_disk,
            has_disks.then(|| disk.is_some_and(|disk| disk.busy >= BUSY_DISK)),
        );
        let slow_disk = add(
            |all| &mut all.slow_disk,
            has_disks.then(|| {
                slowest.is_some_and(|disk| disk.delay_ms.is_some_and(|ms| ms > SLOW_DISK_MS))
            }),
        );
        let drivers = add(
            |all| &mut all.drivers,
            reading.drivers.map(|share| share >= DRIVERS_CPU),
        );
        let low_drive = add(
            |all| &mut all.low_drive,
            drive_free.map(|free| free < LOW_DRIVE_FREE),
        );
        let hung = lasting(&mut self.hung, apps, ticks, TO_SHOW_HUNG, |app| {
            Some(app.is_hung)
        });
        let mut greedy = lasting(&mut self.greedy, apps, ticks, TO_SHOW, |app| {
            app.cpu.map(|cpu| cpu * threads >= ONE_APP_THREAD)
        });
        greedy.sort_by(|a, b| b.cpu.unwrap_or(0.0).total_cmp(&a.cpu.unwrap_or(0.0)));
        greedy.truncate(MAX_CULPRITS);

        let by_memory = || {
            names(
                "Dùng nhiều RAM nhất",
                &top(apps, |app| app.private as f64),
                |app| text::memory(app.private),
            )
        };
        let first = |apps: &[&App]| apps.first().map(|app| app.key.clone());
        let mut findings = Vec::new();

        if let Some(app) = hung.first() {
            let others = hung.len() - 1;
            findings.push(Finding {
                title: match others {
                    0 => format!("{} không phản hồi", name(app)),
                    _ => format!("{} và {others} app khác không phản hồi", name(app)),
                },
                culprit: String::new(),
                advice: "Chờ thêm một lúc. Vẫn không được thì đóng app, phần chưa lưu sẽ mất."
                    .to_owned(),
                app: Some(app.key.clone()),
            });
        }
        if low_memory {
            findings.push(Finding {
                title: format!(
                    "Thiếu RAM, máy phải dùng ổ đĩa để bù (còn trống {})",
                    percent(free.unwrap_or(0.0))
                ),
                culprit: by_memory(),
                advice: "Đóng bớt app hoặc tab trình duyệt không cần.".to_owned(),
                app: first(&top(apps, |app| app.private as f64)),
            });
        }
        if high_commit {
            let most = top(apps, |app| app.commit as f64);
            findings.push(Finding {
                title: "Sắp hết bộ nhớ, app có thể bị tắt đột ngột".to_owned(),
                culprit: names("Giữ nhiều bộ nhớ nhất", &most, |app| {
                    text::memory(app.commit)
                }),
                advice: "Lưu file đang làm, rồi đóng bớt app.".to_owned(),
                app: first(&most),
            });
        }
        let used = reading.cpu.unwrap_or(0.0);
        if let Some(app) = greedy.first() {
            let share = |app: &App| percent(app.cpu.unwrap_or(0.0));
            findings.push(Finding {
                title: format!("{} đang chiếm nhiều CPU ({})", name(app), share(app)),
                culprit: names("Cũng dùng nhiều CPU", &greedy[1..], share),
                advice: advice(app),
                app: Some(app.key.clone()),
            });
        }
        let is_one_app = greedy
            .first()
            .is_some_and(|app| app.cpu.unwrap_or(0.0) >= used * ONE_APP_SHARE);
        if full_cpu && !is_one_app {
            let most = top(apps, |app| app.cpu.unwrap_or(0.0));
            findings.push(Finding {
                title: format!("CPU gần như đầy ({})", percent(used)),
                culprit: names("Dùng nhiều CPU nhất", &most, |app| {
                    percent(app.cpu.unwrap_or(0.0))
                }),
                advice: "Chờ việc đang chạy xong, hoặc đóng app không cần.".to_owned(),
                app: first(&most),
            });
        }
        if busy_disk || slow_disk {
            let disk = if busy_disk { disk } else { slowest };
            findings.push(disk_finding(disk, busy_disk, slow_disk, low_memory, apps));
        }
        if drivers {
            findings.push(Finding {
                title: format!(
                    "Driver đang ngốn CPU ({})",
                    percent(reading.drivers.unwrap_or(0.0))
                ),
                culprit: "Không rõ driver nào.".to_owned(),
                advice:
                    "Khởi động lại máy. Vẫn còn thì cập nhật driver Wi-Fi, âm thanh và card đồ \
                         họa."
                        .to_owned(),
                app: None,
            });
        }
        findings.truncate(MAX_FINDINGS);

        let mut reminders = Vec::new();
        if high_memory && !low_memory {
            reminders.push(format!(
                "RAM đang dùng {}, chưa làm chậm máy. {}.",
                percent(100.0 - free.unwrap_or(0.0)),
                by_memory()
            ));
        }
        if low_drive {
            let left = reading.drive.map_or(0, |(_, free)| free);
            reminders.push(format!(
                "Ổ chứa Windows sắp đầy, còn {} GB. Nên xoá bớt file hoặc gỡ app không dùng.",
                text::decimal(left as f64 / 1024.0 / 1024.0 / 1024.0)
            ));
        }
        if reading.uptime > LONG_UPTIME {
            reminders.push(
                "Máy đã chạy hơn 7 ngày, nên khởi động lại. Hãy chọn Khởi động lại (Restart): tắt \
                 máy rồi mở lại có thể không tính, khi Windows bật Khởi động nhanh (Fast Startup)."
                    .to_owned(),
            );
        }
        let unread = [
            ("CPU", reading.cpu.is_none()),
            ("RAM", memory.is_none() || reading.pages_input.is_none()),
            ("ổ đĩa", !has_disks),
            ("driver", reading.drivers.is_none()),
            ("dung lượng ổ chứa Windows", reading.drive.is_none()),
        ];
        Report {
            is_paused: false,
            is_measuring: self.ticks < TO_SHOW,
            findings,
            reminders,
            unread: unread
                .into_iter()
                .filter_map(|(name, is_unread)| is_unread.then_some(name))
                .collect(),
            uptime: reading.uptime,
        }
    }
}

/// Lời khuyên cho một app chiếm CPU, theo bảng giải thích tiến trình.
fn advice(app: &App) -> String {
    match &app.explanation {
        Some(known) => known.text(),
        None if app.services.is_some() => {
            "Đây là phần chạy nền của Windows hoặc của app khác. Chờ thêm vài phút.".to_owned()
        }
        None => "Chưa rõ tiến trình này là gì. Nếu bạn không cần nó thì đóng app.".to_owned(),
    }
}

fn disk_finding(
    disk: Option<&Disk>,
    is_busy: bool,
    is_slow: bool,
    is_memory_low: bool,
    apps: &[App],
) -> Finding {
    let letters = disk.map_or("", |disk| &disk.letters);
    let place = match letters {
        "" => "Ổ đĩa".to_owned(),
        letters => format!("Ổ đĩa {letters}"),
    };
    let busy = percent(disk.map_or(0.0, |disk| disk.busy));
    let delay = disk.and_then(|disk| disk.delay_ms).unwrap_or(0.0).round();
    let title = match (is_busy, is_slow) {
        (true, true) => format!("{place} bận {busy} và phản hồi chậm ({delay} ms)"),
        (true, false) => format!("{place} bận {busy}"),
        _ => format!("{place} phản hồi chậm ({delay} ms)"),
    };
    let most = top(apps, |app| app.transfer.unwrap_or(0.0));
    let mut advice = Vec::new();
    if is_memory_low {
        advice.push("Có thể do thiếu RAM.");
    }
    if is_busy {
        advice.push("Chờ việc chép file, quét hoặc cập nhật xong.");
    }
    if is_slow {
        advice.push(match disk.and_then(|disk| disk.is_spinning) {
            Some(true) => "Ổ cứng HDD thường như vậy khi có nhiều app cùng đọc ghi.",
            Some(false) => "SSD thường nhanh hơn thế này nhiều, nên kiểm tra sức khỏe ổ.",
            None => "Nếu hay bị, nên kiểm tra sức khỏe ổ.",
        });
    }
    Finding {
        title,
        // Số này gồm cả đọc ghi mạng và bộ nhớ đệm, nên không nói chắc ai làm ổ bận.
        culprit: match is_busy {
            true => names("Đọc ghi nhiều nhất", &most, |app| {
                text::speed(app.transfer.unwrap_or(0.0))
            }),
            false => String::new(),
        },
        advice: advice.join(" "),
        app: most.first().filter(|_| is_busy).map(|app| app.key.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    fn app(name: &str, cpu: f64) -> App {
        App {
            key: name.to_lowercase().into(),
            name: name.into(),
            cpu: Some(cpu),
            transfer: Some(0.0),
            private: GB,
            commit: GB,
            ..App::default()
        }
    }

    /// Máy 4 luồng, 8 GB, không có gì bất thường.
    fn calm() -> Reading {
        Reading {
            elapsed: TICK,
            threads: 4,
            cpu: Some(10.0),
            memory: Some(Memory {
                total: 100,
                free: 50,
                commit: 50,
                commit_limit: 100,
                ..Memory::default()
            }),
            pages_input: Some(0.0),
            drivers: Some(1.0),
            disks: Some(vec![Disk {
                letters: "C:".to_owned(),
                busy: 5.0,
                delay_ms: Some(2.0),
                is_spinning: Some(false),
            }]),
            drive: Some((100, 50)),
            uptime: Duration::from_secs(3600),
            apps: vec![app("a.exe", 5.0), app("b.exe", 5.0)],
        }
    }

    fn with(change: impl Fn(&mut Reading)) -> Reading {
        let mut reading = calm();
        change(&mut reading);
        reading
    }

    fn run(reading: &Reading, times: usize) -> Report {
        let mut diagnosis = Diagnosis::default();
        (0..times)
            .map(|_| diagnosis.add(reading))
            .last()
            .unwrap_or_default()
    }

    fn titles(report: &Report) -> Vec<&str> {
        report.findings.iter().map(|f| f.title.as_str()).collect()
    }

    fn memory(reading: &mut Reading) -> &mut Memory {
        reading.memory.as_mut().unwrap()
    }

    fn disk(reading: &mut Reading) -> &mut Disk {
        &mut reading.disks.as_mut().unwrap()[0]
    }

    type Change = fn(&mut Reading);

    /// Mỗi luật: vừa tới ngưỡng, ngay dưới ngưỡng, và câu phải hiện.
    const RULES: [(Change, Change, &str); 7] = [
        (
            |r| {
                memory(r).free = 9;
                r.pages_input = Some(201.0);
            },
            |r| {
                memory(r).free = 9;
                r.pages_input = Some(200.0);
            },
            "Thiếu RAM",
        ),
        (
            |r| memory(r).commit = 90,
            |r| memory(r).commit = 89,
            "Sắp hết bộ nhớ",
        ),
        (
            |r| r.apps[0].cpu = Some(20.0),
            |r| r.apps[0].cpu = Some(19.9),
            "a đang chiếm nhiều CPU",
        ),
        (
            |r| r.cpu = Some(90.0),
            |r| r.cpu = Some(89.9),
            "CPU gần như đầy",
        ),
        (
            |r| disk(r).busy = 90.0,
            |r| disk(r).busy = 89.9,
            "Ổ đĩa C: bận 90%",
        ),
        (
            |r| (disk(r).busy, disk(r).delay_ms) = (51.0, Some(51.0)),
            |r| (disk(r).busy, disk(r).delay_ms) = (50.0, Some(51.0)),
            "Ổ đĩa C: phản hồi chậm (51 ms)",
        ),
        (
            |r| r.drivers = Some(5.0),
            |r| r.drivers = Some(4.9),
            "Driver đang ngốn CPU",
        ),
    ];

    #[test]
    fn dung_nguong_va_duoi_nguong() {
        for (over, under, title) in RULES {
            let report = run(&with(over), 5);
            assert_eq!(report.findings.len(), 1, "{title}: {report:?}");
            assert!(report.findings[0].title.starts_with(title), "{report:?}");
            assert!(!report.findings[0].advice.is_empty());
            assert!(run(&with(under), 20).findings.is_empty(), "{title}");
        }
    }

    #[test]
    fn chi_dung_4_nhip_thi_khong_hien() {
        for (over, _, title) in RULES {
            let report = run(&with(over), 4);
            assert!(report.findings.is_empty() && report.is_measuring, "{title}");
        }
    }

    #[test]
    fn sai_3_nhip_moi_tat() {
        for (over, _, title) in RULES {
            let mut diagnosis = Diagnosis::default();
            for _ in 0..5 {
                diagnosis.add(&with(over));
            }
            for expected in [1, 1, 0] {
                let found = diagnosis.add(&calm()).findings.len();
                assert_eq!(found, expected, "{title}");
            }
        }
    }

    #[test]
    fn mot_nhip_xen_giua_thi_dem_lai() {
        let over = with(RULES[3].0);
        let mut diagnosis = Diagnosis::default();
        for _ in 0..5 {
            for _ in 0..4 {
                assert!(diagnosis.add(&over).findings.is_empty());
            }
            assert!(diagnosis.add(&calm()).findings.is_empty());
        }
    }

    #[test]
    fn khong_doc_duoc_thi_khong_ket_luan() {
        let blind = Reading {
            elapsed: TICK,
            threads: 4,
            ..Reading::default()
        };
        let report = run(&blind, 20);
        assert!(report.findings.is_empty() && report.reminders.is_empty());
        assert_eq!(report.unread.len(), 5);
        // Mất số giữa chừng cũng phải đếm lại từ đầu.
        for (over, _, title) in RULES {
            let mut diagnosis = Diagnosis::default();
            for _ in 0..4 {
                diagnosis.add(&with(over));
            }
            diagnosis.add(&blind);
            assert!(diagnosis.add(&with(over)).findings.is_empty(), "{title}");
        }
    }

    #[test]
    fn lam_moi_4_giay_tinh_2_nhip() {
        for (over, _, title) in RULES {
            let mut slow = with(over);
            slow.elapsed = TICK * 2;
            assert!(run(&slow, 2).findings.is_empty(), "{title}");
            assert_eq!(run(&slow, 3).findings.len(), 1, "{title}");
        }
    }

    #[test]
    fn may_2_4_16_luong() {
        for (threads, enough) in [(2, 40.0), (4, 20.0), (16, 5.0)] {
            let reading = |cpu| {
                with(|r| {
                    r.threads = threads;
                    r.apps = vec![app("a.exe", cpu)];
                })
            };
            assert_eq!(run(&reading(enough), 5).findings.len(), 1, "{threads}");
            assert!(run(&reading(enough - 0.1), 9).findings.is_empty());
        }
    }

    #[test]
    fn app_treo_hien_sau_2_nhip() {
        let hung = with(|r| r.apps[1].is_hung = true);
        assert!(run(&hung, 1).findings.is_empty());
        let report = run(&hung, 2);
        assert_eq!(titles(&report), ["b không phản hồi"]);
        assert_eq!(report.findings[0].app.as_deref(), Some("b.exe"));
    }

    #[test]
    fn mot_app_chiem_nua_cpu_thi_khong_noi_them_cpu_day() {
        let full = |cpu| {
            with(|r| {
                r.cpu = Some(100.0);
                r.apps = vec![app("a.exe", cpu), app("b.exe", 15.0)];
            })
        };
        assert_eq!(
            titles(&run(&full(50.0), 5)),
            ["a đang chiếm nhiều CPU (50%)"]
        );
        assert_eq!(run(&full(49.0), 5).findings.len(), 2);
    }

    #[test]
    fn gop_hai_loi_o_dia_va_nhac_thieu_ram() {
        let reading = with(|r| {
            (disk(r).busy, disk(r).delay_ms) = (97.0, Some(120.0));
            memory(r).free = 5;
            r.pages_input = Some(900.0);
            r.apps[1].transfer = Some(42.0 * 1024.0 * 1024.0);
        });
        let report = run(&reading, 5);
        assert_eq!(report.findings.len(), 2);
        let disk = &report.findings[1];
        assert_eq!(disk.title, "Ổ đĩa C: bận 97% và phản hồi chậm (120 ms)");
        assert_eq!(disk.culprit, "Đọc ghi nhiều nhất: b (42 MB/giây)");
        assert!(disk.advice.starts_with("Có thể do thiếu RAM."));
        assert!(disk.advice.contains("SSD"));
        assert!(report.summary().unwrap().starts_with("(!) Thiếu RAM"));
    }

    #[test]
    fn nhieu_loi_thi_dung_thu_tu_va_toi_da_4() {
        let reading = with(|r| {
            for (over, _, _) in RULES {
                over(r);
            }
            (disk(r).busy, r.cpu) = (95.0, Some(95.0));
            r.apps[0].is_hung = true;
        });
        let report = run(&reading, 5);
        let titles = titles(&report);
        let expected = ["a không", "Thiếu RAM", "Sắp hết", "a đang chiếm"];
        assert_eq!(titles.len(), expected.len());
        for (title, expected) in titles.iter().zip(expected) {
            assert!(title.starts_with(expected), "{titles:?}");
        }
    }

    #[test]
    fn dong_nhac_khong_phai_nguyen_nhan() {
        let reading = with(|r| {
            memory(r).free = 20;
            r.drive = Some((100 * GB, 9 * GB));
            r.uptime = Duration::from_secs(8 * 24 * 3600);
        });
        let report = run(&reading, 5);
        assert!(report.findings.is_empty() && !report.is_measuring);
        assert_eq!(report.reminders.len(), 3, "{:?}", report.reminders);
        assert!(report.reminders[1].contains("còn 9 GB"));
        assert_eq!(report.summary(), None);
        assert!(run(&calm(), 5).reminders.is_empty());
    }

    #[test]
    fn vua_mo_lai_la_dang_do() {
        assert!(run(&calm(), 1).is_measuring && run(&calm(), 4).is_measuring);
        assert!(!run(&calm(), 5).is_measuring);
    }

    #[test]
    fn ten_dich_vu() {
        let mut host = app("svchost.exe", 30.0);
        host.services = Some("Windows Update, BITS, Thời gian".into());
        assert_eq!(name(&host), "dịch vụ Windows Update và 2 dịch vụ khác");
        host.services = Some("Windows Update".into());
        assert_eq!(name(&host), "dịch vụ Windows Update");
        assert_eq!(name(&app("Memory Compression", 0.0)), "Memory Compression");
        assert_eq!(name(&app("Ổ.EXE", 0.0)), "Ổ");
    }
}
