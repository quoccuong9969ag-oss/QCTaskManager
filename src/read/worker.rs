//! Luồng đọc: đọc theo nhịp rồi báo cho cửa sổ. Luồng giao diện không bao giờ tự đọc số liệu.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::IsProcessCritical;
use windows::core::{BOOL, Result};

use super::counters::Counters;
use super::path::{Finder, Found, Source};
use super::performance::{self, Focus};
use super::process::Reader;
use super::system;
use super::user::Users;
use super::{service, window};
use crate::model::details::{self, Status};
use crate::model::list::{Item, Member, Section};
use crate::model::performance::{Facts, Memory, Sample};
use crate::model::{self, CpuTimes, Key, Process, Snapshot, group};
use crate::win::event::Event;
use crate::win::handle::Handle;

/// Lần đọc thứ hai đến sớm để có số CPU ngay sau khi mở.
const SECOND_READ: Duration = Duration::from_millis(300);
const SERVICES_EVERY: Duration = Duration::from_secs(10);
/// PID của tiến trình System; các phần của nhân Windows là con của nó.
const SYSTEM_PID: u32 = 4;

/// Tab đang mở. Mỗi tab chỉ đọc thứ nó cần.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum View {
    Processes,
    Performance,
    Details,
}

const VIEWS: [View; 3] = [View::Processes, View::Performance, View::Details];
const FOCUSES: [Focus; 3] = [Focus::Other, Focus::Memory, Focus::Gpu];

/// Kết quả của một nhịp, theo tab đang mở lúc đọc.
pub enum Data {
    Processes(Tick),
    Performance(Box<Sample>),
    Details(Details),
}

/// Một nhịp của tab Chi tiết.
pub struct Details {
    pub rows: Vec<details::Row>,
    pub memory: Option<Memory>,
}

/// Một nhịp của tab Tiến trình. Số không đọc được là `None`.
pub struct Tick {
    pub items: Vec<Item>,
    pub processes: usize,
    pub cpu: Option<f64>,
    pub memory: Option<Memory>,
    /// % bận của ổ bận nhất.
    pub disk: Option<f64>,
    /// Bộ đếm ổ đĩa chưa mở xong.
    pub is_disk_loading: bool,
}

/// Phần dùng chung giữa luồng đọc và cửa sổ.
struct Shared {
    event: Event,
    /// Mili giây giữa hai lần đọc; 0 là tạm dừng.
    interval: AtomicU32,
    /// Cửa sổ đang thu nhỏ.
    is_hidden: AtomicBool,
    is_closing: AtomicBool,
    /// Vị trí trong `VIEWS` và `FOCUSES`.
    view: AtomicU8,
    focus: AtomicU8,
    /// Kết quả mới nhất chưa được lấy. Cửa sổ bận thì bản cũ bị thay, không dồn lại.
    latest: Mutex<Option<std::result::Result<Data, String>>>,
}

pub struct Worker(Arc<Shared>);

impl Worker {
    /// `notify` được gọi trên luồng đọc mỗi khi có kết quả mới.
    pub fn start(interval: u32, notify: impl Fn() + Send + 'static) -> Result<Self> {
        let shared = Arc::new(Shared {
            event: Event::new()?,
            interval: AtomicU32::new(interval),
            is_hidden: AtomicBool::new(false),
            is_closing: AtomicBool::new(false),
            view: AtomicU8::new(View::Processes as u8),
            focus: AtomicU8::new(Focus::Other as u8),
            latest: Mutex::new(None),
        });
        let for_thread = shared.clone();
        thread::spawn(move || run(&for_thread, notify));
        Ok(Self(shared))
    }

    pub fn take(&self) -> Option<std::result::Result<Data, String>> {
        self.0
            .latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// 0 là tạm dừng.
    pub fn set_interval(&self, interval: u32) {
        self.0.interval.store(interval, Ordering::Relaxed);
        self.0.event.wake();
    }

    pub fn set_hidden(&self, is_hidden: bool) {
        if self.0.is_hidden.swap(is_hidden, Ordering::Relaxed) != is_hidden {
            self.0.event.wake();
        }
    }

    pub fn show(&self, view: View) {
        if self.0.view.swap(view as u8, Ordering::Relaxed) != view as u8 {
            self.0.event.wake();
        }
    }

    /// Mục đang mở trong tab Hiệu năng.
    pub fn focus(&self, focus: Focus) {
        if self.0.focus.swap(focus as u8, Ordering::Relaxed) != focus as u8 {
            self.0.event.wake();
        }
    }

    pub fn refresh(&self) {
        self.0.event.wake();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.0.is_closing.store(true, Ordering::Relaxed);
        self.0.event.wake();
    }
}

fn run(shared: &Shared, notify: impl Fn()) {
    let mut source = SourceOfTicks::new();
    let mut expected = SECOND_READ;
    loop {
        if shared.is_closing.load(Ordering::Relaxed) {
            return;
        }
        if shared.is_hidden.load(Ordering::Relaxed) {
            // Dừng đọc hẳn. Khi hiện lại phải đọc từ đầu để không tính cả quãng đã ẩn.
            source.forget();
            shared.event.wait(None);
            continue;
        }
        source.show(
            VIEWS[usize::from(shared.view.load(Ordering::Relaxed)) % VIEWS.len()],
            FOCUSES[usize::from(shared.focus.load(Ordering::Relaxed)) % FOCUSES.len()],
        );
        let started = Instant::now();
        let tick = source.read(expected);
        *shared.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(tick);
        notify();
        let is_opened = source.open_counters();
        let interval = shared.interval.load(Ordering::Relaxed);
        let next = match (source.reads, interval) {
            (1, _) => Some(SECOND_READ),
            _ if source.is_waiting() => Some(SECOND_READ),
            (_, 0) => None,
            (_, interval) => Some(Duration::from_millis(interval.into())),
        };
        expected = next.unwrap_or(SECOND_READ);
        let is_woken = match next {
            Some(next) => {
                let left = next.saturating_sub(started.elapsed());
                // Bộ đếm vừa mở chỉ mới có mốc; đọc lại ngay thì số rất nhiễu.
                let left = if is_opened {
                    left.max(SECOND_READ)
                } else {
                    left
                };
                shared.event.wait(Some(left))
            }
            None => shared.event.wait(None),
        };
        // Bấm làm mới lúc tạm dừng thì số tính trên cả quãng từ lần đọc trước.
        if is_woken && next.is_none() {
            expected = started.elapsed();
        }
    }
}

/// Phần không đổi trong suốt đời một tiến trình.
struct Info {
    path: Option<Arc<str>>,
    group: Arc<str>,
    is_windows: bool,
}

struct SourceOfTicks {
    reader: Reader,
    threads: u32,
    finder: Option<Finder>,
    counters: Option<Counters>,
    has_opened_counters: bool,
    before: Option<(Snapshot, Option<CpuTimes>)>,
    known: HashMap<Key, Info>,
    services: HashMap<u32, Services>,
    services_at: Option<Instant>,
    users: Users,
    user_of: HashMap<Key, Option<Arc<str>>>,
    view: View,
    started: Instant,
    facts: Option<Arc<Facts>>,
    /// Chỉ có khi tab Hiệu năng đang mở.
    performance: Option<performance::Reader>,
    /// Số lần đọc từ khi mở, hiện lại cửa sổ hoặc đổi tab.
    reads: u32,
}

struct Services {
    /// Tên hệ thống của dịch vụ đầu tiên, để hỏi đường dẫn.
    first: String,
    titles: Arc<str>,
}

impl SourceOfTicks {
    fn new() -> Self {
        Self {
            reader: Reader::new(),
            threads: system::threads(),
            finder: None,
            counters: None,
            has_opened_counters: false,
            before: None,
            known: HashMap::new(),
            services: HashMap::new(),
            services_at: None,
            users: Users::default(),
            user_of: HashMap::new(),
            view: View::Processes,
            started: Instant::now(),
            facts: None,
            performance: None,
            reads: 0,
        }
    }

    fn forget(&mut self) {
        self.before = None;
        self.performance = None;
        self.reads = 0;
    }

    /// Đổi tab thì đóng bộ đếm của tab cũ.
    fn show(&mut self, view: View, focus: Focus) {
        if self.view != view {
            self.view = view;
            self.counters = None;
            self.has_opened_counters = false;
            self.performance = None;
            self.reads = 0;
            if view == View::Performance {
                // Tab này không đọc tiến trình, nên khi quay lại phải đo từ đầu.
                self.before = None;
            }
        }
        if view == View::Performance {
            let facts = self
                .facts
                .get_or_insert_with(|| Arc::new(performance::facts()));
            let reader = self
                .performance
                .get_or_insert_with(|| performance::Reader::new(self.started, facts.clone()));
            reader.focus(focus);
        }
    }

    fn is_waiting(&self) -> bool {
        self.performance
            .as_ref()
            .is_some_and(performance::Reader::is_waiting)
    }

    /// Gọi sau khi đã báo kết quả, vì mở bộ đếm có thể mất tới một giây.
    /// Trả về `true` nếu vừa mở.
    fn open_counters(&mut self) -> bool {
        if let Some(performance) = &mut self.performance {
            return performance.open();
        }
        let is_due = self.view == View::Processes && self.reads >= 2 && !self.has_opened_counters;
        if is_due {
            self.has_opened_counters = true;
            self.counters = Counters::new();
        }
        is_due
    }

    fn read(&mut self, interval: Duration) -> std::result::Result<Data, String> {
        if let Some(performance) = &mut self.performance {
            self.reads = self.reads.saturating_add(1);
            return Ok(Data::Performance(Box::new(performance.read())));
        }
        let snapshot = self.reader.read()?;
        let times = system::cpu_times().ok();
        self.reads = self.reads.saturating_add(1);
        // Lần đầu chỉ lấy tên và RAM để danh sách hiện ngay; đường dẫn và dịch vụ đọc ở lần sau.
        let is_first = self.finder.is_none() && self.reads == 1;
        if !is_first {
            self.read_services();
            self.learn(&snapshot.processes);
        }
        let rates = match &self.before {
            Some((before, _)) => model::rates(before, &snapshot, interval, self.threads),
            None => vec![None; snapshot.processes.len()],
        };
        if self.view == View::Details {
            let rows = self.rows(&snapshot.processes, &rates);
            self.before = Some((snapshot, times));
            return Ok(Data::Details(Details {
                rows,
                memory: system::memory().ok(),
            }));
        }
        let cpu = self
            .before
            .as_ref()
            .and_then(|(_, before)| model::total_cpu((*before)?, times?));
        // Lần đọc đầu sau khi hiện lại chỉ làm mốc, vì số của nó tính cả quãng đã ẩn.
        let is_disk_loading = !self.has_opened_counters || self.reads == 1;
        let disk = self.counters.as_ref().and_then(|counters| {
            let disks = counters.read().disks?;
            disks.iter().map(|disk| disk.busy).reduce(f64::max)
        });
        let items = self.items(&snapshot.processes, &rates);
        let processes = snapshot.processes.len();
        self.before = Some((snapshot, times));
        Ok(Data::Processes(Tick {
            items,
            processes,
            cpu,
            memory: system::memory().ok(),
            disk: disk.filter(|_| !is_disk_loading),
            is_disk_loading,
        }))
    }

    fn rows(&mut self, processes: &[Process], rates: &[Option<model::Rates>]) -> Vec<details::Row> {
        let mut old = std::mem::take(&mut self.user_of);
        for process in processes {
            let user = old
                .remove(&process.key)
                .unwrap_or_else(|| self.users.of(process.key.pid));
            self.user_of.insert(process.key, user);
        }
        let hung: Vec<u32> = window::open()
            .unwrap_or_default()
            .iter()
            .filter(|window| window.is_hung)
            .map(|window| window.pid)
            .collect();
        processes
            .iter()
            .zip(rates)
            .map(|(process, rates)| details::Row {
                path: self
                    .known
                    .get(&process.key)
                    .and_then(|info| info.path.clone()),
                user: self.user_of.get(&process.key).cloned().flatten(),
                status: match (hung.contains(&process.key.pid), process.is_suspended) {
                    (true, _) => Status::Hung,
                    (false, true) => Status::Suspended,
                    (false, false) => Status::Running,
                },
                rates: *rates,
                process: process.clone(),
            })
            .collect()
    }

    fn read_services(&mut self) {
        if self
            .services_at
            .is_some_and(|at| at.elapsed() < SERVICES_EVERY)
        {
            return;
        }
        self.services_at = Some(Instant::now());
        let Ok(list) = service::running() else {
            return;
        };
        let mut by_pid: HashMap<u32, (String, Vec<String>)> = HashMap::new();
        for service in list.into_iter().filter(|service| service.pid != 0) {
            by_pid
                .entry(service.pid)
                .or_insert_with(|| (service.name, Vec::new()))
                .1
                .push(service.title);
        }
        self.services = by_pid
            .into_iter()
            .map(|(pid, (first, titles))| {
                let titles = titles.join(", ").into();
                (pid, Services { first, titles })
            })
            .collect();
    }

    /// Tìm đường dẫn cho tiến trình mới và quên tiến trình đã đóng.
    fn learn(&mut self, processes: &[Process]) {
        let finder = self.finder.get_or_insert_with(Finder::new);
        let mut old = std::mem::take(&mut self.known);
        self.known = processes
            .iter()
            .map(|process| {
                let info = old.remove(&process.key).unwrap_or_else(|| {
                    let service = self.services.get(&process.key.pid);
                    let found = finder.find(process.key.pid, service.map(|s| s.first.as_str()));
                    let path = found.as_ref().map(|(path, _)| path.clone());
                    Info {
                        group: group::key(process, path.as_deref()),
                        is_windows: is_windows(process, &found, finder),
                        path,
                    }
                });
                (process.key, info)
            })
            .collect();
    }

    fn items(&self, processes: &[Process], rates: &[Option<model::Rates>]) -> Vec<Item> {
        let keys: Vec<Arc<str>> = processes
            .iter()
            .map(|process| match self.known.get(&process.key) {
                Some(info) => info.group.clone(),
                None => group::key(process, None),
            })
            .collect();
        let mut with_window: Vec<u32> = window::open()
            .unwrap_or_default()
            .iter()
            .map(|window| window.pid)
            .collect();
        with_window.sort_unstable();
        group::group(processes, &keys, rates)
            .into_iter()
            .filter_map(|group| {
                let first = &processes[*group.members.first()?];
                let info = self.known.get(&first.key);
                let has_window = group
                    .members
                    .iter()
                    .any(|&index| with_window.binary_search(&processes[index].key.pid).is_ok());
                let is_windows = info.map_or(first.session == 0, |info| info.is_windows);
                Some(Item {
                    key: keys[group.members[0]].clone(),
                    name: first.name.clone(),
                    path: info.and_then(|info| info.path.clone()),
                    services: self
                        .services
                        .get(&first.key.pid)
                        .map(|services| services.titles.clone()),
                    section: match (has_window, is_windows) {
                        (true, _) => Section::App,
                        (false, true) => Section::Windows,
                        (false, false) => Section::Background,
                    },
                    private: group.private,
                    rates: group.rates,
                    members: group
                        .members
                        .iter()
                        .map(|&index| Member {
                            key: processes[index].key,
                            private: processes[index].private,
                            rates: rates[index],
                        })
                        .collect(),
                })
            })
            .collect()
    }
}

/// Tiến trình của Windows: Windows tự nhận là không được đóng, hoặc file nằm trong thư mục Windows và
/// chạy ở phiên hệ thống hay bằng tài khoản mà app không được mở.
fn is_windows(process: &Process, found: &Found, finder: &Finder) -> bool {
    match found {
        None => {
            process.session == 0 || process.key.pid == SYSTEM_PID || process.parent == SYSTEM_PID
        }
        Some((path, source)) => {
            let is_system = process.session == 0 || *source != Source::Process;
            (is_system && finder.is_in_windows(path)) || is_critical(process.key.pid)
        }
    }
}

fn is_critical(pid: u32) -> bool {
    let Ok(process) = Handle::of_process(pid) else {
        return false;
    };
    let mut is_critical = BOOL::default();
    // SAFETY: handle còn mở; biến nhận kết quả là biến cục bộ.
    unsafe { IsProcessCritical(process.get(), &mut is_critical) }.is_ok() && is_critical.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn next(worker: &Worker, ready: &mpsc::Receiver<()>) -> Data {
        ready.recv_timeout(Duration::from_secs(20)).unwrap();
        worker.take().unwrap().unwrap()
    }

    fn wait(worker: &Worker, ready: &mpsc::Receiver<()>) -> Tick {
        match next(worker, ready) {
            Data::Processes(tick) => tick,
            _ => panic!("sai tab"),
        }
    }

    #[test]
    fn moi_tab_doc_thu_cua_no() {
        let (send, ready) = mpsc::channel();
        let worker = Worker::start(500, move || {
            let _ = send.send(());
        })
        .unwrap();
        // Lần đọc đầu chưa có đường dẫn, để danh sách hiện ngay.
        wait(&worker, &ready);
        wait(&worker, &ready);
        worker.show(View::Details);
        // Kết quả của tab cũ có thể còn trong hàng.
        let rows = loop {
            if let Data::Details(tick) = next(&worker, &ready) {
                break tick.rows;
            }
        };
        let own = rows
            .iter()
            .find(|row| row.process.key.pid == std::process::id())
            .unwrap();
        assert!(own.user.is_some() && own.path.is_some());
        assert_eq!(own.status, Status::Running);
        worker.show(View::Performance);
        worker.focus(Focus::Memory);
        let sample = loop {
            if let Data::Performance(sample) = next(&worker, &ready)
                && !sample.is_first
            {
                break sample;
            }
        };
        assert!(sample.cpu.usage.is_some() && sample.has_memory_details);
        worker.show(View::Processes);
        loop {
            if let Data::Processes(tick) = next(&worker, &ready) {
                // Đo lại từ đầu, không tính cả quãng đã ở tab khác.
                assert!(tick.cpu.is_none() && tick.is_disk_loading);
                break;
            }
        }
        assert!(wait(&worker, &ready).cpu.is_some());
    }

    #[test]
    fn hai_nhip_dau_va_thu_nho() {
        let (send, ready) = mpsc::channel();
        let worker = Worker::start(500, move || {
            let _ = send.send(());
        })
        .unwrap();
        let first = wait(&worker, &ready);
        assert!(first.processes > 10 && first.cpu.is_none());
        assert!(first.items.iter().all(|item| item.rates.is_none()));
        let second = wait(&worker, &ready);
        assert!(second.cpu.is_some() && second.is_disk_loading);
        assert!(second.items.iter().any(|item| item.rates.is_some()));
        assert!(second.items.iter().any(|i| i.section == Section::Windows));
        let third = wait(&worker, &ready);
        assert!(!third.is_disk_loading && third.disk.is_some());

        worker.set_hidden(true);
        thread::sleep(Duration::from_millis(1500));
        while ready.try_recv().is_ok() {}
        let _ = worker.take();
        assert!(ready.recv_timeout(Duration::from_secs(2)).is_err());
        worker.set_hidden(false);
        // Hiện lại thì đo từ đầu, không dùng số cũ.
        assert!(wait(&worker, &ready).cpu.is_none());
        assert!(wait(&worker, &ready).cpu.is_some());
    }

    #[test]
    fn tam_dung_va_lam_moi() {
        let (send, ready) = mpsc::channel();
        let worker = Worker::start(0, move || {
            let _ = send.send(());
        })
        .unwrap();
        wait(&worker, &ready);
        wait(&worker, &ready);
        assert!(ready.recv_timeout(Duration::from_secs(2)).is_err());
        worker.refresh();
        assert!(wait(&worker, &ready).cpu.is_some());
    }
}
