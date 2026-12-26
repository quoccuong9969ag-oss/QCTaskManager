//! Luồng đọc: đọc theo nhịp rồi báo cho cửa sổ. Luồng giao diện không bao giờ tự đọc số liệu.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::IsProcessCritical;
use windows::core::{BOOL, Result};

use super::counters::{Counter, Counters, Query};
use super::diagnose::{Known, Watcher};
use super::network::{self, Network};
use super::path::{Finder, Found, Source};
use super::performance::{self, Focus};
use super::process::Reader;
use super::session::{self, Session};
use super::system;
use super::user::Users;
use super::{service, startup, window};
use crate::model::details::{self, Status};
use crate::model::diagnose::Report;
use crate::model::list::{Item, Member, Meter, Numbers, Section};
use crate::model::performance::{Facts, Memory, Sample, gpu_by_process};
use crate::model::{self, CpuTimes, Key, Process, Snapshot, group};
use crate::win::com::Com;
use crate::win::elevation;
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
    Startup,
    Users,
    Details,
    Services,
    /// Vì sao chậm.
    Slow,
    /// Tăng tốc.
    Boost,
}

/// Theo thứ tự hiện của các tab.
pub const VIEWS: [View; 8] = [
    View::Processes,
    View::Performance,
    View::Startup,
    View::Users,
    View::Details,
    View::Services,
    View::Slow,
    View::Boost,
];
const FOCUSES: [Focus; 3] = [Focus::Other, Focus::Memory, Focus::Gpu];

impl View {
    /// Tab có số tính từ hai lần đọc danh sách tiến trình.
    fn has_processes(self) -> bool {
        matches!(self, View::Processes | View::Users | View::Details)
    }

    /// Thứ ít đổi thì không cần đọc theo tốc độ làm mới.
    fn slowest_need(self) -> Duration {
        Duration::from_secs(match self {
            View::Startup => 10,
            View::Services => 2,
            // Hai tab này không lấy gì thêm từ luồng đọc.
            View::Slow | View::Boost => 3600,
            _ => 0,
        })
    }
}

/// Phần thêm của tab Tiến trình. Không bật thì không đọc.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// Ít chi tiết hơn: không cần số của ổ đĩa.
    pub is_compact: bool,
    pub network: bool,
    pub gpu: bool,
}

impl Extras {
    fn pack(self) -> u8 {
        u8::from(self.is_compact) | u8::from(self.network) << 1 | u8::from(self.gpu) << 2
    }

    fn unpack(bits: u8) -> Self {
        Self {
            is_compact: bits & 1 != 0,
            network: bits & 2 != 0,
            gpu: bits & 4 != 0,
        }
    }
}

/// Một người đang đăng nhập và phần máy mà app của họ đang dùng.
#[derive(Clone, Debug)]
pub struct User {
    pub session: Session,
    pub processes: usize,
    pub private: u64,
    pub rates: Option<model::Rates>,
}

/// Kết quả của một nhịp, theo tab đang mở lúc đọc.
pub enum Data {
    Processes(Tick),
    Performance(Box<Sample>),
    Details(Details),
    Startup(Vec<startup::Entry>),
    Users(Vec<User>),
    Services(Vec<service::Service>),
    /// Tab chỉ dùng kết quả chẩn đoán.
    Nothing,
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
    extras: AtomicU8,
    /// Kết quả mới nhất chưa được lấy. Cửa sổ bận thì bản cũ bị thay, không dồn lại.
    latest: Mutex<Option<std::result::Result<Data, String>>>,
    /// Kết quả chẩn đoán mới nhất chưa được lấy.
    report: Mutex<Option<Report>>,
}

pub struct Worker {
    shared: Arc<Shared>,
    thread: Option<thread::JoinHandle<()>>,
    /// Từng bật cột Mạng.
    has_used_network: Cell<bool>,
}

impl Worker {
    /// `notify` được gọi trên luồng đọc mỗi khi có kết quả mới.
    pub fn start(
        interval: u32,
        view: View,
        extras: Extras,
        notify: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Shared {
            event: Event::new()?,
            interval: AtomicU32::new(interval),
            is_hidden: AtomicBool::new(false),
            is_closing: AtomicBool::new(false),
            view: AtomicU8::new(view as u8),
            focus: AtomicU8::new(Focus::Other as u8),
            extras: AtomicU8::new(extras.pack()),
            latest: Mutex::new(None),
            report: Mutex::new(None),
        });
        let for_thread = shared.clone();
        let thread = thread::spawn(move || run(&for_thread, notify));
        Ok(Self {
            shared,
            thread: Some(thread),
            has_used_network: Cell::new(extras.network),
        })
    }

    pub fn take(&self) -> Option<std::result::Result<Data, String>> {
        self.shared
            .latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    pub fn take_report(&self) -> Option<Report> {
        self.shared
            .report
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// 0 là tạm dừng.
    pub fn set_interval(&self, interval: u32) {
        self.shared.interval.store(interval, Ordering::Relaxed);
        self.shared.event.wake();
    }

    pub fn set_hidden(&self, is_hidden: bool) {
        if self.shared.is_hidden.swap(is_hidden, Ordering::Relaxed) != is_hidden {
            self.shared.event.wake();
        }
    }

    pub fn show(&self, view: View) {
        if self.shared.view.swap(view as u8, Ordering::Relaxed) != view as u8 {
            self.shared.event.wake();
        }
    }

    /// Mục đang mở trong tab Hiệu năng.
    pub fn focus(&self, focus: Focus) {
        if self.shared.focus.swap(focus as u8, Ordering::Relaxed) != focus as u8 {
            self.shared.event.wake();
        }
    }

    pub fn set_extras(&self, extras: Extras) {
        if extras.network {
            self.has_used_network.set(true);
        }
        let bits = extras.pack();
        if self.shared.extras.swap(bits, Ordering::Relaxed) != bits {
            self.shared.event.wake();
        }
    }

    pub fn refresh(&self) {
        self.shared.event.wake();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.is_closing.store(true, Ordering::Relaxed);
        self.shared.event.wake();
        // Phiên ETW sống ngoài app, nên phải chờ luồng đọc dừng phiên rồi mới được thoát.
        if self.has_used_network.get()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

fn run(shared: &Shared, notify: impl Fn()) {
    let mut source = SourceOfTicks::new();
    let mut expected = SECOND_READ;
    // Lúc đọc tiếp cho tab. `None` là đang tạm dừng.
    let mut tab_at = Some(Instant::now());
    let mut read_at = Instant::now();
    let mut is_woken = false;
    loop {
        if shared.is_closing.load(Ordering::Relaxed) {
            return;
        }
        if shared.is_hidden.load(Ordering::Relaxed) {
            // Dừng đọc hẳn. Khi hiện lại phải đọc từ đầu để không tính cả quãng đã ẩn.
            source.forget();
            shared.event.wait(None);
            is_woken = true;
            continue;
        }
        source.show(
            VIEWS[usize::from(shared.view.load(Ordering::Relaxed)) % VIEWS.len()],
            FOCUSES[usize::from(shared.focus.load(Ordering::Relaxed)) % FOCUSES.len()],
            Extras::unpack(shared.extras.load(Ordering::Relaxed)),
        );
        let started = Instant::now();
        let is_tab_due = is_woken || tab_at.is_some_and(|at| at <= started);
        if is_tab_due {
            // Bấm làm mới lúc tạm dừng thì số tính trên cả quãng từ lần đọc trước.
            if tab_at.is_none() {
                expected = read_at.elapsed();
            }
            read_at = started;
            let tick = source.read(expected);
            *shared.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(tick);
        }
        let interval = shared.interval.load(Ordering::Relaxed);
        let pace = (interval > 0).then(|| Duration::from_millis(interval.into()));
        let report = source.diagnose(pace, is_tab_due);
        let has_report = report.is_some();
        if has_report {
            *shared.report.lock().unwrap_or_else(PoisonError::into_inner) = report;
        }
        if is_tab_due || has_report {
            notify();
        }
        let is_opened = source.open_counters();
        if is_tab_due {
            let next = match (source.reads, pace) {
                (1, _) if source.view.has_processes() || source.view == View::Performance => {
                    Some(SECOND_READ)
                }
                _ if source.is_waiting() => Some(SECOND_READ),
                (_, None) => None,
                (_, Some(pace)) => Some(pace.max(source.view.slowest_need())),
            };
            expected = next.unwrap_or(SECOND_READ);
            tab_at = next.map(|next| started + next);
        }
        if is_opened {
            // Bộ đếm vừa mở chỉ mới có mốc; đọc lại ngay thì số rất nhiễu.
            tab_at = tab_at.map(|at| at.max(Instant::now() + SECOND_READ));
        }
        let next = [tab_at, source.diagnose_at(pace)];
        let next = next.into_iter().flatten().min();
        is_woken = shared
            .event
            .wait(next.map(|at| at.saturating_duration_since(Instant::now())));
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
    extras: Extras,
    /// `Some(None)` là đã thử mở mà không được.
    network: Option<Option<Network>>,
    gpu: Option<Option<GpuShares>>,
    /// Bật khi mở tab Khởi động lần đầu, giữ tới khi luồng đọc dừng.
    com: Option<Com>,
    is_elevated: bool,
    has_cleaned: bool,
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
    watcher: Watcher,
    /// Đã báo là đang tạm dừng.
    is_paused: bool,
    /// Số lần đọc từ khi mở, hiện lại cửa sổ hoặc đổi tab.
    reads: u32,
}

/// Card đồ họa theo tiến trình. Có rất nhiều bộ đếm con nên chỉ mở khi bật cột.
struct GpuShares {
    query: Query,
    engines: Counter,
    reads: u32,
}

impl GpuShares {
    fn new() -> Option<Self> {
        let query = Query::new()?;
        let engines = query.add(r"\GPU Engine(*)\Utilization Percentage")?;
        query.collect();
        Some(Self {
            query,
            engines,
            reads: 0,
        })
    }

    fn read(&mut self) -> Option<HashMap<u32, f64>> {
        self.reads += 1;
        let values = self
            .query
            .collect()
            .then(|| self.query.values(self.engines))?;
        Some(gpu_by_process(&values?))
    }
}

/// Số của một cột phải bật riêng, cho mọi tiến trình trong một nhịp.
enum Shares {
    Waiting,
    Unknown,
    /// Tiến trình không có ở đây là 0.
    Known(HashMap<u32, f64>),
}

impl Shares {
    fn of(&self, pid: u32) -> Meter {
        match self {
            Shares::Waiting => Meter::Waiting,
            Shares::Unknown => Meter::Unknown,
            Shares::Known(values) => Meter::Value(values.get(&pid).copied().unwrap_or(0.0)),
        }
    }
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
            extras: Extras::default(),
            network: None,
            gpu: None,
            com: None,
            is_elevated: elevation::is_elevated().unwrap_or(false),
            has_cleaned: false,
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
            watcher: Watcher::default(),
            is_paused: false,
            reads: 0,
        }
    }

    fn forget(&mut self) {
        self.before = None;
        self.performance = None;
        self.network = None;
        self.gpu = None;
        self.watcher.forget();
        self.reads = 0;
    }

    /// Đổi tab thì đóng bộ đếm của tab cũ.
    fn show(&mut self, view: View, focus: Focus, extras: Extras) {
        if self.view != view {
            self.view = view;
            self.performance = None;
            self.reads = 0;
            if !view.has_processes() {
                // Tab này không đọc tiến trình, nên khi quay lại phải đo từ đầu.
                self.before = None;
            }
        }
        self.extras = match view {
            View::Processes if extras.is_compact => Extras {
                is_compact: true,
                ..Extras::default()
            },
            View::Processes => extras,
            _ => Extras::default(),
        };
        if self.extras.is_compact {
            self.counters = None;
            self.has_opened_counters = false;
            self.watcher.forget();
        }
        if !self.extras.network {
            self.network = None;
        }
        if !self.extras.gpu {
            self.gpu = None;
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
        if self.performance.as_mut().is_some_and(|tab| tab.open()) {
            return true;
        }
        if self.reads < 2 && self.view.has_processes() {
            return false;
        }
        let mut is_opened = false;
        if !self.extras.is_compact && !self.has_opened_counters {
            self.has_opened_counters = true;
            self.counters = Counters::new();
            is_opened = true;
        }
        if self.view != View::Processes {
            return is_opened;
        }
        if self.is_elevated && !self.has_cleaned {
            // App từng bị tắt ngang khi đang bật cột Mạng thì phiên cũ vẫn còn.
            self.has_cleaned = true;
            network::clean();
        }
        if self.extras.network && self.network.is_none() {
            self.network = Some(Network::start());
            is_opened = true;
        }
        if self.extras.gpu && self.gpu.is_none() {
            self.gpu = Some(GpuShares::new());
            is_opened = true;
        }
        is_opened
    }

    /// Lúc phải tự thức dậy để chẩn đoán. Tab có đọc tiến trình thì chẩn đoán đi cùng nhịp của tab.
    fn diagnose_at(&self, pace: Option<Duration>) -> Option<Instant> {
        let is_alone = !self.view.has_processes() && self.has_opened_counters;
        pace.filter(|_| is_alone).map(|pace| self.watcher.due(pace))
    }

    /// `pace` là khoảng cách giữa hai lần đọc, `None` là đang tạm dừng.
    fn diagnose(&mut self, pace: Option<Duration>, is_tab_read: bool) -> Option<Report> {
        let Some(pace) = pace else {
            self.watcher.forget();
            let is_new = !std::mem::replace(&mut self.is_paused, true);
            return is_new.then(|| Report {
                is_paused: true,
                ..Report::default()
            });
        };
        self.is_paused = false;
        // Bộ đếm mở sau lần đọc đầu, để danh sách hiện nhanh.
        if !self.has_opened_counters || !self.watcher.is_due(pace) {
            return None;
        }
        let own;
        let snapshot = if self.view.has_processes() {
            if !is_tab_read {
                return None;
            }
            self.before.as_ref()?.0.clone()
        } else {
            own = self.reader.read().ok()?;
            own
        };
        if self.view != View::Processes
            && let Some(counters) = &self.counters
        {
            self.watcher.add_load(counters.read());
        }
        self.read_services();
        self.learn(&snapshot.processes);
        let (known, services) = (&self.known, &self.services);
        self.watcher.tick(&snapshot, self.threads, pace, |index| {
            let process = &snapshot.processes[index];
            let info = known.get(&process.key);
            Known {
                group: match info {
                    Some(info) => info.group.clone(),
                    None => group::key(process, None),
                },
                path: info.and_then(|info| info.path.clone()),
                services: services.get(&process.key.pid).map(|s| s.titles.clone()),
            }
        })
    }

    fn read(&mut self, interval: Duration) -> std::result::Result<Data, String> {
        if let Some(performance) = &mut self.performance {
            self.reads = self.reads.saturating_add(1);
            return Ok(Data::Performance(Box::new(performance.read())));
        }
        match self.view {
            View::Startup => {
                self.reads = self.reads.saturating_add(1);
                return Ok(Data::Startup(startup::find(
                    self.com.get_or_insert_with(Com::start),
                )));
            }
            View::Services => {
                self.reads = self.reads.saturating_add(1);
                return match service::all() {
                    Ok(list) => Ok(Data::Services(list)),
                    Err(error) => Err(error.message()),
                };
            }
            View::Slow | View::Boost => {
                self.reads = self.reads.saturating_add(1);
                return Ok(Data::Nothing);
            }
            _ => {}
        }
        let snapshot = self.reader.read()?;
        let times = system::cpu_times().ok();
        self.reads = self.reads.saturating_add(1);
        // Lần đầu chỉ lấy tên và RAM để danh sách hiện ngay; đường dẫn và dịch vụ đọc ở lần sau.
        let is_first = self.finder.is_none() && self.reads == 1;
        if !is_first && self.view != View::Users {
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
        if self.view == View::Users {
            let sessions = session::all().map_err(|error| error.message())?;
            let users = users(sessions, &snapshot.processes, &rates);
            self.before = Some((snapshot, times));
            return Ok(Data::Users(users));
        }
        let cpu = self
            .before
            .as_ref()
            .and_then(|(_, before)| model::total_cpu((*before)?, times?));
        // Lần đọc đầu sau khi hiện lại chỉ làm mốc, vì số của nó tính cả quãng đã ẩn.
        let is_disk_loading = !self.has_opened_counters || self.reads == 1;
        let disk = self.counters.as_ref().and_then(|counters| {
            let load = counters.read();
            let disks = load.disks.iter().flatten();
            let busiest = disks.map(|disk| disk.busy).reduce(f64::max);
            self.watcher.add_load(load);
            busiest
        });
        let network = match &mut self.network {
            None => Shares::Waiting,
            Some(None) => Shares::Unknown,
            Some(Some(network)) => Shares::Known(network.take()),
        };
        let gpu = match &mut self.gpu {
            None => Shares::Waiting,
            Some(None) => Shares::Unknown,
            Some(Some(gpu)) => match gpu.read() {
                Some(values) => Shares::Known(values),
                // Bộ đếm này cần hai lần đọc.
                None if gpu.reads < 2 => Shares::Waiting,
                None => Shares::Unknown,
            },
        };
        let items = self.items(&snapshot.processes, &rates, &network, &gpu);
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

    fn items(
        &self,
        processes: &[Process],
        rates: &[Option<model::Rates>],
        network: &Shares,
        gpu: &Shares,
    ) -> Vec<Item> {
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
                let members: Vec<Member> = group
                    .members
                    .iter()
                    .map(|&index| Member {
                        key: processes[index].key,
                        numbers: Numbers {
                            private: processes[index].private,
                            rates: rates[index],
                            network: network.of(processes[index].key.pid),
                            gpu: gpu.of(processes[index].key.pid),
                        },
                    })
                    .collect();
                let total = |of: fn(&Numbers) -> Meter| {
                    let meters = members.iter().map(|member| of(&member.numbers));
                    meters.reduce(Meter::add).unwrap_or_default()
                };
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
                    numbers: Numbers {
                        private: group.private,
                        rates: group.rates,
                        network: total(|numbers| numbers.network),
                        gpu: total(|numbers| numbers.gpu),
                    },
                    members,
                })
            })
            .collect()
    }
}

/// Cộng phần máy mà các tiến trình trong phiên của từng người đang dùng.
fn users(
    sessions: Vec<Session>,
    processes: &[Process],
    rates: &[Option<model::Rates>],
) -> Vec<User> {
    sessions
        .into_iter()
        .map(|session| {
            let mut user = User {
                processes: 0,
                private: 0,
                rates: None,
                session,
            };
            for (process, rates) in processes.iter().zip(rates) {
                if process.session != user.session.id {
                    continue;
                }
                user.processes += 1;
                user.private += process.private;
                if let Some(rates) = rates {
                    user.rates.get_or_insert_default().cpu += rates.cpu;
                }
            }
            user
        })
        .collect()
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
        loop {
            ready.recv_timeout(Duration::from_secs(20)).unwrap();
            // Có lần báo chỉ mang kết quả chẩn đoán.
            if let Some(data) = worker.take() {
                return data.unwrap();
            }
        }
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
        let worker = Worker::start(500, View::Processes, Extras::default(), move || {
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

        worker.show(View::Users);
        let users = loop {
            if let Data::Users(users) = next(&worker, &ready) {
                break users;
            }
        };
        if session::own().is_some_and(|own| own != 0) {
            assert!(
                users
                    .iter()
                    .any(|user| user.processes > 0 && user.private > 0)
            );
        }
        worker.show(View::Services);
        while !matches!(next(&worker, &ready), Data::Services(list) if list.len() > 50) {}
        worker.show(View::Startup);
        while !matches!(next(&worker, &ready), Data::Startup(_)) {}
    }

    /// Ở tab nào và tốc độ nào thì chẩn đoán cũng phải ra kết quả, và phải thấy một luồng chạy hết sức.
    #[test]
    fn chan_doan_o_moi_tab() {
        use std::sync::atomic::AtomicBool;
        let is_done = Arc::new(AtomicBool::new(false));
        let busy = {
            let is_done = is_done.clone();
            thread::spawn(move || while !is_done.load(Ordering::Relaxed) {})
        };
        for (view, interval) in [
            (View::Processes, 500),
            (View::Slow, 1000),
            (View::Services, 4000),
            (View::Performance, 1000),
        ] {
            let (send, ready) = mpsc::channel();
            let worker = Worker::start(interval, view, Extras::default(), move || {
                let _ = send.send(());
            })
            .unwrap();
            let started = Instant::now();
            let own = std::env::current_exe().unwrap();
            let own = own.to_string_lossy().to_lowercase();
            loop {
                assert!(started.elapsed().as_secs() < 40, "{view:?}");
                let _ = ready.recv_timeout(Duration::from_secs(20));
                let Some(report) = worker.take_report() else {
                    continue;
                };
                assert!(report.unread.is_empty(), "{view:?}: {:?}", report.unread);
                let is_found = report
                    .findings
                    .iter()
                    .any(|finding| finding.app.as_deref() == Some(own.as_str()));
                if is_found {
                    println!("{view:?}: {:?} {:?}", started.elapsed(), report.findings);
                    assert!(started.elapsed().as_secs() >= 8, "{view:?}: quá sớm");
                    break;
                }
            }
            worker.set_interval(0);
            while !worker.take_report().is_some_and(|report| report.is_paused) {
                let _ = ready.recv_timeout(Duration::from_secs(1));
                assert!(started.elapsed().as_secs() < 60);
            }
        }
        is_done.store(true, Ordering::Relaxed);
        busy.join().unwrap();
    }

    #[test]
    fn cot_card_do_hoa_chi_doc_khi_bat() {
        let (send, ready) = mpsc::channel();
        let worker = Worker::start(500, View::Processes, Extras::default(), move || {
            let _ = send.send(());
        })
        .unwrap();
        let gpu = |tick: &Tick| tick.items[0].numbers.gpu;
        for _ in 0..4 {
            assert_eq!(gpu(&wait(&worker, &ready)), Meter::Waiting);
        }
        worker.set_extras(Extras {
            gpu: true,
            ..Extras::default()
        });
        // Máy không có card đồ họa thì báo không đọc được, không báo 0.
        let started = Instant::now();
        while gpu(&wait(&worker, &ready)) == Meter::Waiting {
            assert!(started.elapsed().as_secs() < 20);
        }
        worker.set_extras(Extras {
            is_compact: true,
            ..Extras::default()
        });
        loop {
            let tick = wait(&worker, &ready);
            if tick.is_disk_loading {
                assert_eq!(gpu(&tick), Meter::Waiting);
                break;
            }
        }
    }

    #[test]
    fn hai_nhip_dau_va_thu_nho() {
        let (send, ready) = mpsc::channel();
        let worker = Worker::start(500, View::Processes, Extras::default(), move || {
            let _ = send.send(());
        })
        .unwrap();
        let first = wait(&worker, &ready);
        assert!(first.processes > 10 && first.cpu.is_none());
        assert!(first.items.iter().all(|item| item.numbers.rates.is_none()));
        let second = wait(&worker, &ready);
        assert!(second.cpu.is_some() && second.is_disk_loading);
        assert!(second.items.iter().any(|item| item.numbers.rates.is_some()));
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
        let worker = Worker::start(0, View::Processes, Extras::default(), move || {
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
