//! `--xuat file.txt`: ghi mọi số đọc được ra file để đối chiếu với Task Manager.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessIoCounters, GetProcessTimes, GetThreadTimes,
    IO_COUNTERS,
};
use windows::Win32::UI::Shell::IsUserAnAdmin;

use crate::model::{self, Process, group};
use crate::read::counters::{Counters, Query};
use crate::read::path::{self, Finder, Source};
use crate::read::process::Reader;
use crate::read::{service, system, window};

const INTERVAL: Duration = Duration::from_secs(2);
const SPEED_RUNS: u32 = 200;
const MB: f64 = 1024.0 * 1024.0;
const UNKNOWN: &str = "Không đọc được";

pub fn run(file: &Path) -> Result<(), String> {
    let text = report()?;
    // Dấu BOM để Notepad và PowerShell cũ đọc đúng tiếng Việt.
    std::fs::write(file, format!("\u{feff}{}", text.replace('\n', "\r\n")))
        .map_err(|error| error.to_string())
}

fn report() -> Result<String, String> {
    let mut reader = Reader::new();
    let opened = Instant::now();
    let counters = Counters::new();
    let counters_ms = opened.elapsed().as_millis();
    let threads = system::threads();
    let cpu_before = system::cpu_times();
    let before = reader.read()?;
    sleep(INTERVAL);
    let after = reader.read()?;
    let cpu_after = system::cpu_times();
    let load = counters.as_ref().map(Counters::read);

    let services = service::running();
    let mut by_pid: HashMap<u32, Vec<&service::Service>> = HashMap::new();
    for service in services.iter().flatten().filter(|s| s.pid != 0) {
        by_pid.entry(service.pid).or_default().push(service);
    }
    let finder = Finder::new();
    let found: Vec<_> = after
        .processes
        .iter()
        .map(|process| {
            let first = by_pid.get(&process.key.pid).and_then(|list| list.first());
            finder.find(process.key.pid, first.map(|s| s.name.as_str()))
        })
        .collect();
    let paths: Vec<Option<&str>> = found
        .iter()
        .map(|f| f.as_ref().map(|(path, _)| &**path))
        .collect();
    let keys: Vec<_> = after
        .processes
        .iter()
        .zip(&paths)
        .map(|(process, path)| group::key(process, *path))
        .collect();
    let rates = model::rates(&before, &after, INTERVAL, threads);

    let mut out = String::new();
    let mut line = |text: String| {
        let _ = writeln!(out, "{text}");
    };
    // SAFETY: hàm không nhận tham số.
    let is_admin = unsafe { IsUserAnAdmin() }.as_bool();
    line(format!(
        "QCTaskManager {}, quyền {}",
        env!("CARGO_PKG_VERSION"),
        if is_admin {
            "quản trị"
        } else {
            "thường"
        }
    ));

    line("\n== Cả máy ==".to_owned());
    let cpu = cpu_before
        .ok()
        .zip(cpu_after.ok())
        .and_then(|(old, new)| model::total_cpu(old, new));
    line(format!("CPU: {} ({threads} luồng)", show(cpu, "%")));
    match system::memory() {
        Ok(memory) => {
            let gb = |bytes: u64| bytes as f64 / MB / 1024.0;
            line(format!(
                "RAM: tổng {:.2} GB, trống {:.2} GB; cam kết {:.2}/{:.2} GB",
                gb(memory.total),
                gb(memory.free),
                gb(memory.commit),
                gb(memory.commit_limit)
            ));
        }
        Err(error) => line(format!("RAM: {UNKNOWN} ({error})")),
    }
    match system::system_drive() {
        Ok((total, free)) => line(format!(
            "Ổ C: trống {:.1}%",
            free as f64 / total.max(1) as f64 * 100.0
        )),
        Err(error) => line(format!("Ổ C: {UNKNOWN} ({error})")),
    }
    match load.as_ref().and_then(|load| load.disks.as_ref()) {
        Some(disks) => {
            for disk in disks {
                let kind = match disk.number.map(system::is_spinning) {
                    Some(Ok(true)) => "HDD",
                    Some(Ok(false)) => "SSD",
                    _ => "Không rõ loại ổ",
                };
                line(format!(
                    "Ổ đĩa {} ({kind}): bận {:.1}%, phản hồi {}",
                    disk.letters,
                    disk.busy,
                    show(disk.delay_ms, " ms")
                ));
            }
        }
        None => line("Không đọc được số ổ đĩa".to_owned()),
    }
    let load = load.as_ref();
    let pages = load.and_then(|load| load.pages_input);
    line(format!("Đọc trang nhớ từ ổ đĩa: {}", show(pages, "/giây")));
    let drivers = load.and_then(|load| load.drivers);
    line(format!("Driver dùng CPU: {}", show(drivers, "%")));

    line("\n== Đối chiếu trên chính app này ==".to_owned());
    for check in checks(&mut reader)? {
        line(format!(
            "{}: {} (cách đọc của app {:.2}, cách chuẩn {:.2})",
            check.name,
            if check.is_ok() { "ĐẠT" } else { "LỆCH" },
            check.ours,
            check.standard
        ));
    }
    let (same, different) = path::compare(after.processes.iter().map(|p| p.key.pid));
    line(format!(
        "Đường dẫn, hai cách đọc: {same} trùng, {different} lệch"
    ));

    line("\n== Tốc độ đọc ==".to_owned());
    line(format!("Mở bộ đếm hiệu năng: {counters_ms} ms"));
    let list = cost(|| reader.read().is_ok());
    line(format!("Một lần đọc danh sách: {list}"));
    if let Some(counters) = &counters {
        let load = cost(|| counters.read().disks.is_some());
        line(format!("Một lần đọc bộ đếm hiệu năng: {load}"));
    }
    let windows = cost(|| window::open().is_ok());
    line(format!("Một lần tìm cửa sổ: {windows}"));

    line("\n== Đường dẫn ==".to_owned());
    let count = |source| found.iter().flatten().filter(|f| f.1 == source).count();
    line(format!(
        "{} tiến trình: {} đọc trực tiếp, {} qua dịch vụ, {} qua hệ thống, {} không đọc được",
        found.len(),
        count(Source::Process),
        count(Source::Service),
        count(Source::System),
        found.iter().filter(|f| f.is_none()).count()
    ));
    let defender = after
        .processes
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case("MsMpEng.exe"));
    line(match defender {
        None => "Windows Defender: không chạy trên máy này".to_owned(),
        Some(index) => match &found[index] {
            Some((path, source)) => format!("Windows Defender: {} ({source:?})", hide_user(path)),
            None => format!("Windows Defender: {UNKNOWN}"),
        },
    });

    let windows = window::open();
    line(match &windows {
        Ok(list) => format!(
            "\n== Cửa sổ: {} đang mở, {} không phản hồi ==",
            list.len(),
            list.iter().filter(|w| w.is_hung).count()
        ),
        Err(error) => format!("\n== Cửa sổ: {UNKNOWN} ({error}) =="),
    });
    for window in windows.iter().flatten() {
        let owner = after.processes.iter().find(|p| p.key.pid == window.pid);
        let name = owner.map_or(UNKNOWN, |p| &*p.name);
        line(format!("{name} (PID {})", window.pid));
    }

    line("\n== Nhóm app, nhiều CPU nhất trước ==".to_owned());
    line("CPU %\tRAM MB\tĐọc/ghi MB/giây\tSố tiến trình\tTên".to_owned());
    let mut groups = group::group(&after.processes, &keys, &rates);
    let cpu = |group: &group::Group| group.rates.map_or(-1.0, |r| r.cpu);
    groups.sort_by(|a, b| {
        cpu(b)
            .total_cmp(&cpu(a))
            .then_with(|| b.private.cmp(&a.private))
    });
    for group in &groups {
        let first = &after.processes[group.members[0]];
        let titles = by_pid
            .get(&first.key.pid)
            .map(|list| list.iter().map(|s| s.title.as_str()).collect::<Vec<_>>())
            .unwrap_or_default();
        let rate = |value: fn(model::Rates) -> f64| {
            group
                .rates
                .map_or("Đang đo".to_owned(), |r| format!("{:.2}", value(r)))
        };
        line(format!(
            "{}\t{:.1}\t{}\t{}\t{}{}",
            rate(|r| r.cpu),
            group.private as f64 / MB,
            rate(|r| (r.read + r.written) / MB),
            group.members.len(),
            first.name,
            if titles.is_empty() {
                String::new()
            } else {
                format!(" [{}]", titles.join(", "))
            }
        ));
    }

    line("\n== Từng tiến trình ==".to_owned());
    line("PID\tCha\tPhiên\tLuồng\tCam kết MB\tTên\tĐường dẫn".to_owned());
    for (process, path) in after.processes.iter().zip(&paths) {
        line(format!(
            "{}\t{}\t{}\t{}\t{:.1}\t{}\t{}",
            process.key.pid,
            process.parent,
            process.session,
            process.threads,
            process.commit as f64 / MB,
            process.name,
            path.map_or("Chưa kiểm tra được vị trí file".to_owned(), hide_user)
        ));
    }
    Ok(out)
}

fn show(value: Option<f64>, unit: &str) -> String {
    value.map_or(UNKNOWN.to_owned(), |value| format!("{value:.2}{unit}"))
}

/// Không ghi tên người dùng Windows ra file.
fn hide_user(path: &str) -> String {
    let profile = std::env::var("USERPROFILE").unwrap_or_default();
    match path.get(..profile.len()) {
        Some(start) if !profile.is_empty() && start.eq_ignore_ascii_case(&profile) => {
            format!("%USERPROFILE%{}", &path[profile.len()..])
        }
        _ => path.to_owned(),
    }
}

/// Thời gian CPU trung bình của một lần gọi, tính cho luồng này.
fn cost(mut action: impl FnMut() -> bool) -> String {
    let time = || {
        let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: bốn biến cục bộ còn sống trong lúc gọi.
        unsafe { GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut kernel, &mut user) }
            .map(|()| system::ticks(kernel) + system::ticks(user))
    };
    let (start, watch) = (time(), Instant::now());
    let good = (0..SPEED_RUNS).filter(|_| action()).count();
    let wall = watch.elapsed().as_secs_f64() * 1000.0 / f64::from(SPEED_RUNS);
    let cpu = start
        .ok()
        .zip(time().ok())
        .map(|(start, end)| end.saturating_sub(start) as f64 / 10_000.0 / f64::from(SPEED_RUNS));
    format!(
        "{} CPU, {wall:.2} ms chờ, {good}/{SPEED_RUNS} lần đọc được",
        show(cpu, " ms")
    )
}

struct Check {
    name: &'static str,
    ours: f64,
    standard: f64,
    /// Lệch cho phép, tính bằng cùng đơn vị.
    allowed: f64,
}

impl Check {
    fn is_ok(&self) -> bool {
        (self.ours - self.standard).abs() <= self.allowed
    }
}

/// So số của tiến trình này với các hàm có tài liệu của Microsoft.
fn checks(reader: &mut Reader) -> Result<Vec<Check>, String> {
    let list = reader.read()?;
    let me = list
        .processes
        .iter()
        .find(|p| p.key.pid == std::process::id())
        .ok_or("Không thấy chính app trong danh sách")?;
    let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut io = IO_COUNTERS::default();
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: mọi biến là biến cục bộ; cấu trúc bộ nhớ được truyền kèm đúng kích thước.
    unsafe {
        let process = GetCurrentProcess();
        GetProcessTimes(process, &mut created, &mut ended, &mut kernel, &mut user)
            .and_then(|()| GetProcessIoCounters(process, &mut io))
            .and_then(|()| {
                let target = (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>();
                GetProcessMemoryInfo(process, target, size)
            })
            .map_err(|error| error.to_string())?;
    }
    let mb = |bytes: u64| bytes as f64 / MB;
    let cpu = system::ticks(kernel) + system::ticks(user);
    let mut checks = vec![
        Check {
            name: "Giờ tạo (giây)",
            ours: me.key.created as f64 / 1e7,
            standard: system::ticks(created) as f64 / 1e7,
            allowed: 0.0,
        },
        Check {
            name: "Thời gian CPU (ms)",
            ours: me.cpu_time as f64 / 1e4,
            standard: cpu as f64 / 1e4,
            allowed: 50.0,
        },
        Check {
            name: "Đã đọc (MB)",
            ours: mb(me.read),
            standard: mb(io.ReadTransferCount),
            allowed: 0.1,
        },
        Check {
            name: "Đã ghi (MB)",
            ours: mb(me.written),
            standard: mb(io.WriteTransferCount),
            allowed: 0.1,
        },
        Check {
            name: "Bộ nhớ cam kết (MB)",
            ours: mb(me.commit),
            standard: mb(memory.PrivateUsage as u64),
            allowed: 0.5,
        },
    ];
    let (ours, standard) = private_memory(me)?;
    checks.push(Check {
        name: "RAM riêng (MB)",
        ours,
        standard,
        allowed: standard * 0.1,
    });
    Ok(checks)
}

/// RAM riêng của chính app theo danh sách và theo bộ đếm của Windows.
fn private_memory(me: &Process) -> Result<(f64, f64), String> {
    let read = || {
        let query = Query::new()?;
        let ids = query.add(r"\Process(*)\ID Process")?;
        let sizes = query.add(r"\Process(*)\Working Set - Private")?;
        query.collect().then_some(())?;
        // Hai mảng cùng thứ tự vì được đọc trong cùng một lần. Tên có thể trùng nên so theo PID.
        let ids = query.values(ids)?;
        let index = ids
            .iter()
            .position(|(_, pid)| *pid == f64::from(me.key.pid))?;
        let sizes = query.values(sizes)?;
        (sizes.len() == ids.len()).then_some(())?;
        Some(sizes.get(index)?.1)
    };
    let standard = read().ok_or("Không đọc được bộ đếm RAM riêng")?;
    // Đọc lại sau PDH, vì chính việc mở PDH làm RAM của app tăng.
    let now = Reader::new().read()?;
    let ours = now
        .processes
        .iter()
        .find(|p| p.key == me.key)
        .ok_or("Không thấy chính app trong danh sách")?;
    Ok((ours.private as f64 / MB, standard / MB))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doi_chieu_voi_ham_co_tai_lieu() {
        // Các bài thử khác chạy song song trong cùng tiến trình làm RAM đổi giữa hai lần đọc,
        // nên bài này tự chạy lại một mình trong tiến trình con.
        const ALONE: &str = "QCTM_THU_RIENG";
        if std::env::var_os(ALONE).is_none() {
            let name = "export::tests::doi_chieu_voi_ham_co_tai_lieu";
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--nocapture"])
                .env(ALONE, "1")
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            println!("{text}");
            assert!(output.status.success());
            assert!(text.contains("1 passed"), "Bài thử con không chạy");
            return;
        }
        // Đọc ghi thật để hai cột đọc và ghi khác 0.
        let file = std::env::temp_dir().join(format!("qctm-{}.tmp", std::process::id()));
        std::fs::write(&file, vec![1u8; 3 << 20]).unwrap();
        assert_eq!(std::fs::read(&file).unwrap().len(), 3 << 20);
        std::fs::remove_file(&file).unwrap();
        let checks = checks(&mut Reader::new()).unwrap();
        for check in &checks {
            println!("{}: {} / {}", check.name, check.ours, check.standard);
        }
        assert!(checks[2].ours >= 3.0 && checks[3].ours >= 3.0);
        for check in checks {
            assert!(check.is_ok(), "{} lệch", check.name);
        }
    }
}
