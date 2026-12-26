//! Số liệu của tab Hiệu năng và cách biến chúng thành các mục, biểu đồ và dòng chữ.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use super::text::{self, UNKNOWN, WAITING};

/// Biểu đồ hiện từng này giây gần nhất.
pub const WINDOW: f64 = 60.0;
/// Hai lần đọc cách nhau lâu hơn thế này là do đã rời tab hoặc thu nhỏ: để trống, không nối liền.
const GAP: f64 = 10.0;

/// Phần không đổi của máy, đọc một lần.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub cpu_name: Option<String>,
    pub base_mhz: Option<u32>,
    pub cores: Option<usize>,
    pub threads: u32,
    /// Bộ nhớ đệm L1, L2, L3 của CPU, tính bằng byte.
    pub caches: Option<[u64; 3]>,
    pub gpu_names: Vec<String>,
}

/// Số không đọc được là `None`, không bao giờ là 0.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub facts: Arc<Facts>,
    /// Giây trên đồng hồ chỉ chạy tới.
    pub at: f64,
    /// Lần đọc đầu chưa có các số tính trên hai lần đọc.
    pub is_first: bool,
    pub cpu: Cpu,
    pub memory: Option<Memory>,
    pub disks: Option<Vec<Disk>>,
    pub networks: Option<Vec<Network>>,
    /// Mục RAM đang mở nên có thêm phần chỉ đọc cho mục đó.
    pub has_memory_details: bool,
    /// `None` khi mục này không mở.
    pub gpu: Option<Gpu>,
}

#[derive(Clone, Debug, Default)]
pub struct Cpu {
    pub usage: Option<f64>,
    /// So với xung cơ bản, 100 là bằng.
    pub performance: Option<f64>,
    pub processes: Option<u32>,
    pub threads: Option<u32>,
    pub handles: Option<u32>,
    pub uptime: Duration,
}

/// Tính bằng byte.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    pub total: u64,
    pub free: u64,
    pub commit: u64,
    pub commit_limit: u64,
    pub paged_pool: u64,
    pub nonpaged_pool: u64,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Chỉ đọc khi mục RAM đang mở.
    pub cached: Option<u64>,
    pub modified: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    /// Số N trong `PhysicalDriveN`.
    pub number: Option<u32>,
    /// Chữ ổ, như `C: D:`. Rỗng khi ổ chưa gắn chữ.
    pub letters: String,
    pub busy: f64,
    /// Thời gian trung bình cho một lần đọc ghi.
    pub delay_ms: Option<f64>,
    /// Byte mỗi giây.
    pub read: Option<f64>,
    pub written: Option<f64>,
    /// `true` là HDD, `false` là SSD, `None` là ổ không trả lời.
    pub is_spinning: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Network {
    pub id: u64,
    /// Tên Windows đặt, như `Wi-Fi`.
    pub alias: String,
    pub name: String,
    /// Bit mỗi giây.
    pub link: u64,
    /// Byte mỗi giây.
    pub sent: Option<f64>,
    pub received: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub is_loading: bool,
    /// % của từng loại bộ phận, như `3D`, `Copy`, cao nhất đứng trước.
    pub engines: Option<Vec<(String, f64)>>,
    pub dedicated: Option<f64>,
    pub shared: Option<f64>,
}

impl Gpu {
    /// Task Manager cũng lấy bộ phận bận nhất làm số chung.
    pub fn usage(&self) -> Option<f64> {
        self.engines.as_ref()?.first().map(|(_, value)| *value)
    }
}

/// Bộ phận bận nhất của card đồ họa theo từng tiến trình, đọc từ cùng các bộ đếm với `engines`.
pub fn gpu_by_process(counters: &[(String, f64)]) -> HashMap<u32, f64> {
    let mut found: HashMap<u32, f64> = HashMap::new();
    for (name, value) in counters {
        let pid = name
            .strip_prefix("pid_")
            .and_then(|rest| rest.split('_').next()?.parse().ok());
        if let Some(pid) = pid {
            let highest = found.entry(pid).or_default();
            *highest = highest.max(*value);
        }
    }
    found
}

/// Cộng các bộ đếm `pid_…_luid_…_phys_0_eng_3_engtype_3D` của mọi tiến trình theo từng bộ phận, rồi lấy
/// bộ phận bận nhất của mỗi loại.
pub fn engines(counters: &[(String, f64)]) -> Vec<(String, f64)> {
    let mut by_engine: HashMap<&str, f64> = HashMap::new();
    for (name, value) in counters {
        if let Some(at) = name.find("luid_") {
            *by_engine.entry(&name[at..]).or_default() += value;
        }
    }
    let mut by_kind: HashMap<&str, f64> = HashMap::new();
    for (engine, value) in by_engine {
        let kind = engine.split_once("engtype_").map_or("", |(_, kind)| kind);
        let kind = if kind.is_empty() { "Khác" } else { kind };
        let highest = by_kind.entry(kind).or_default();
        *highest = highest.max(value.min(100.0));
    }
    let mut result: Vec<_> = by_kind
        .into_iter()
        .map(|(kind, value)| (kind.to_owned(), value))
        .collect();
    result.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Cpu,
    Memory,
    /// Thứ tự trong danh sách của Windows nếu tên ổ không có số.
    Disk(u32),
    Network(u64),
    Gpu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Percent,
    /// Byte mỗi giây, hiện bằng MB/giây.
    Bytes,
    /// Byte mỗi giây, hiện bằng Mbps như Task Manager.
    Bits,
}

pub struct Chart {
    pub title: String,
    pub unit: Unit,
    /// Tên và giá trị mới nhất của từng đường.
    pub lines: Vec<(&'static str, Option<f64>)>,
}

/// Một mục ở cột trái cùng phần chi tiết bên phải.
pub struct Item {
    pub id: Id,
    pub title: String,
    /// Dòng nhỏ dưới tên ở cột trái.
    pub brief: String,
    /// Tên thiết bị, ở góc phải trên.
    pub device: String,
    pub charts: Vec<Chart>,
    pub figures: Vec<(&'static str, String)>,
}

fn gb(bytes: u64) -> String {
    format!("{} GB", text::decimal(bytes as f64 / f64::from(1 << 30)))
}

fn or_unknown<T>(value: Option<T>, show: impl Fn(T) -> String) -> String {
    value.map_or(UNKNOWN.to_owned(), show)
}

pub fn uptime(time: Duration) -> String {
    let seconds = time.as_secs();
    let (days, hours) = (seconds / 86400, seconds / 3600 % 24);
    let clock = format!("{hours:02}:{:02}:{:02}", seconds / 60 % 60, seconds % 60);
    match days {
        0 => clock,
        days => format!("{days} ngày {clock}"),
    }
}

/// Các mục theo thứ tự của Task Manager.
pub fn items(sample: &Sample) -> Vec<Item> {
    let missing = if sample.is_first { WAITING } else { UNKNOWN };
    let show = |value: Option<f64>, show: fn(f64) -> String| value.map_or(missing.to_owned(), show);
    let percent = |value: f64| text::percent(Some(value));
    let mut items = vec![cpu(sample, missing)];
    items.push(memory(sample));
    for (index, disk) in sample.disks.iter().flatten().enumerate() {
        let kind = match disk.is_spinning {
            Some(true) => "HDD",
            Some(false) => "SSD",
            None => "Không rõ loại ổ",
        };
        let name = match (disk.number, disk.letters.is_empty()) {
            (Some(number), false) => format!("Ổ đĩa {number} ({})", disk.letters),
            (Some(number), true) => format!("Ổ đĩa {number}"),
            (None, _) => format!("Ổ đĩa {}", disk.letters),
        };
        let delay = |ms: f64| format!("{} ms", text::decimal(ms));
        items.push(Item {
            id: Id::Disk(disk.number.unwrap_or(1000 + index as u32)),
            title: name,
            brief: format!("{kind}  {}", percent(disk.busy)),
            device: kind.to_owned(),
            charts: vec![
                Chart {
                    title: "Thời gian bận".to_owned(),
                    unit: Unit::Percent,
                    lines: vec![("Bận", Some(disk.busy))],
                },
                Chart {
                    title: "Tốc độ đọc và ghi".to_owned(),
                    unit: Unit::Bytes,
                    lines: vec![("Đọc", disk.read), ("Ghi", disk.written)],
                },
            ],
            figures: vec![
                ("Thời gian bận", percent(disk.busy)),
                ("Phản hồi trung bình", show(disk.delay_ms, delay)),
                ("Tốc độ đọc", show(disk.read, text::speed)),
                ("Tốc độ ghi", show(disk.written, text::speed)),
                ("Loại ổ", kind.to_owned()),
            ],
        });
    }
    if sample.disks.is_none() && !sample.is_first {
        items.push(Item {
            id: Id::Disk(u32::MAX),
            title: "Ổ đĩa".to_owned(),
            brief: UNKNOWN.to_owned(),
            device: String::new(),
            charts: Vec::new(),
            figures: Vec::new(),
        });
    }
    for network in sample.networks.iter().flatten() {
        items.push(Item {
            id: Id::Network(network.id),
            title: network.alias.clone(),
            brief: format!(
                "Gửi {}  Nhận {}",
                show(network.sent, text::bit_rate),
                show(network.received, text::bit_rate)
            ),
            device: network.name.clone(),
            charts: vec![Chart {
                title: "Tốc độ mạng".to_owned(),
                unit: Unit::Bits,
                lines: vec![("Nhận", network.received), ("Gửi", network.sent)],
            }],
            figures: vec![
                ("Gửi", show(network.sent, text::bit_rate)),
                ("Nhận", show(network.received, text::bit_rate)),
                ("Tốc độ kết nối", text::bit_rate(network.link as f64 / 8.0)),
            ],
        });
    }
    if !sample.facts.gpu_names.is_empty() {
        items.push(gpu(sample));
    }
    items
}

fn cpu(sample: &Sample, missing: &str) -> Item {
    let (cpu, facts) = (&sample.cpu, &sample.facts);
    let ghz = |mhz: f64| format!("{} GHz", format!("{:.2}", mhz / 1000.0).replace('.', ","));
    let usage = cpu
        .usage
        .map_or(missing.to_owned(), |value| text::percent(Some(value)));
    let speed = match (facts.base_mhz, cpu.performance) {
        (Some(base), Some(performance)) => ghz(f64::from(base) * performance / 100.0),
        _ => missing.to_owned(),
    };
    let count = |value: Option<u32>| or_unknown(value, |value| text::whole(value.into()));
    let cache = |index: usize| {
        or_unknown(facts.caches, |caches| match caches[index] {
            0 => "Không có".to_owned(),
            bytes if bytes < 1 << 20 => format!("{} KB", bytes >> 10),
            bytes => format!("{} MB", text::decimal(bytes as f64 / f64::from(1 << 20))),
        })
    };
    Item {
        id: Id::Cpu,
        title: "CPU".to_owned(),
        brief: format!("{usage}  {speed}"),
        device: facts.cpu_name.clone().unwrap_or_default(),
        charts: vec![Chart {
            title: "Mức dùng".to_owned(),
            unit: Unit::Percent,
            lines: vec![("CPU", cpu.usage)],
        }],
        figures: vec![
            ("Mức dùng", usage),
            ("Tốc độ", speed),
            ("Tiến trình", count(cpu.processes)),
            ("Luồng", count(cpu.threads)),
            ("Handle", count(cpu.handles)),
            ("Máy đã bật", uptime(cpu.uptime)),
            (
                "Xung cơ bản",
                or_unknown(facts.base_mhz, |mhz| ghz(mhz.into())),
            ),
            (
                "Nhân / luồng CPU",
                format!(
                    "{} / {}",
                    or_unknown(facts.cores, |cores| cores.to_string()),
                    facts.threads
                ),
            ),
            ("Bộ đệm L1", cache(0)),
            ("Bộ đệm L2", cache(1)),
            ("Bộ đệm L3", cache(2)),
        ],
    }
}

fn memory(sample: &Sample) -> Item {
    let Some(memory) = &sample.memory else {
        return Item {
            id: Id::Memory,
            title: "RAM".to_owned(),
            brief: UNKNOWN.to_owned(),
            device: String::new(),
            charts: vec![Chart {
                title: "Mức dùng".to_owned(),
                unit: Unit::Percent,
                lines: vec![("RAM", None)],
            }],
            figures: Vec::new(),
        };
    };
    let used = memory.total.saturating_sub(memory.free);
    let share = used as f64 / memory.total.max(1) as f64 * 100.0;
    let detail = |value: Option<u64>| match sample.has_memory_details {
        true => or_unknown(value, gb),
        false => WAITING.to_owned(),
    };
    Item {
        id: Id::Memory,
        title: "RAM".to_owned(),
        brief: format!(
            "{}/{} ({})",
            gb(used).trim_end_matches(" GB"),
            gb(memory.total),
            text::percent(Some(share))
        ),
        device: gb(memory.total),
        charts: vec![Chart {
            title: "Mức dùng".to_owned(),
            unit: Unit::Percent,
            lines: vec![("RAM", Some(share))],
        }],
        figures: vec![
            ("Đang dùng", gb(used)),
            ("Còn trống", gb(memory.free)),
            (
                "Đã cam kết",
                format!(
                    "{}/{}",
                    gb(memory.commit).trim_end_matches(" GB"),
                    gb(memory.commit_limit)
                ),
            ),
            ("Bộ nhớ đệm", detail(memory.cached)),
            ("Đã sửa, chờ ghi", detail(memory.modified)),
            ("Vùng phân trang", text::memory(memory.paged_pool)),
            ("Vùng không phân trang", text::memory(memory.nonpaged_pool)),
        ],
    }
}

fn gpu(sample: &Sample) -> Item {
    let mut figures = Vec::new();
    let (brief, usage) = match &sample.gpu {
        None => ("Bấm để đo".to_owned(), None),
        Some(gpu) => {
            let missing = if gpu.is_loading { WAITING } else { UNKNOWN };
            let usage = gpu.usage();
            let text = usage.map_or(missing.to_owned(), |value| text::percent(Some(value)));
            let bytes = |value: Option<f64>| {
                value.map_or(missing.to_owned(), |value| text::memory(value as u64))
            };
            figures.push(("Mức dùng", text.clone()));
            figures.push(("Bộ nhớ riêng", bytes(gpu.dedicated)));
            figures.push(("Bộ nhớ dùng chung", bytes(gpu.shared)));
            let engines = gpu
                .engines
                .iter()
                .flatten()
                .filter(|(_, value)| *value > 0.0);
            let engines: Vec<String> = engines
                .take(3)
                .map(|(kind, value)| format!("{kind} {}", text::percent(Some(*value))))
                .collect();
            if !engines.is_empty() {
                figures.push(("Bộ phận bận nhất", engines.join(", ")));
            }
            (text, usage)
        }
    };
    Item {
        id: Id::Gpu,
        title: "Card đồ họa".to_owned(),
        brief,
        device: sample.facts.gpu_names.join(", "),
        charts: vec![Chart {
            title: "Mức dùng".to_owned(),
            unit: Unit::Percent,
            lines: vec![("Card đồ họa", usage)],
        }],
        figures,
    }
}

/// Các giá trị trong một phút gần nhất của từng đường trên từng biểu đồ.
#[derive(Default)]
pub struct History {
    now: f64,
    lines: HashMap<(Id, usize, usize), VecDeque<(f64, f64)>>,
}

impl History {
    pub fn add(&mut self, at: f64, items: &[Item]) {
        self.now = at;
        for item in items {
            for (chart_index, chart) in item.charts.iter().enumerate() {
                for (line_index, (_, value)) in chart.lines.iter().enumerate() {
                    if let Some(value) = value {
                        let line = self.lines.entry((item.id, chart_index, line_index));
                        line.or_default().push_back((at, *value));
                    }
                }
            }
        }
        self.lines.retain(|_, line| {
            // Giữ một điểm nằm ngoài khung để đường vẽ chạm mép trái.
            while line.get(1).is_some_and(|(at, _)| *at <= self.now - WINDOW) {
                line.pop_front();
            }
            line.back().is_some_and(|(at, _)| *at > self.now - WINDOW)
        });
    }

    /// Các đoạn liền nhau: `x` từ 0 (60 giây trước) tới 1 (bây giờ), kèm giá trị.
    pub fn segments(&self, id: Id, chart: usize, line: usize) -> Vec<Vec<(f64, f64)>> {
        let mut segments: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut last = f64::NEG_INFINITY;
        for (at, value) in self.lines.get(&(id, chart, line)).into_iter().flatten() {
            if at - last > GAP {
                segments.push(Vec::new());
            }
            last = *at;
            if let Some(segment) = segments.last_mut() {
                segment.push((1.0 - (self.now - at) / WINDOW, *value));
            }
        }
        segments
    }

    /// Mức cao nhất của trục đứng: 100 cho phần trăm, còn lại là số tròn vừa đủ chứa mọi đường.
    pub fn top(&self, id: Id, index: usize, chart: &Chart) -> f64 {
        if chart.unit == Unit::Percent {
            return 100.0;
        }
        let values = (0..chart.lines.len())
            .filter_map(|line| self.lines.get(&(id, index, line)))
            .flatten()
            .map(|(_, value)| *value);
        let highest = values.fold(0.0, f64::max);
        // Trục nhỏ nhất: 100 KB/giây hoặc 100 Kbps.
        let unit = match chart.unit {
            Unit::Bits => 100_000.0 / 8.0,
            _ => 1024.0 * 100.0,
        };
        let mut top = unit;
        loop {
            for step in [1.0, 2.0, 5.0] {
                if top * step >= highest {
                    return top * step;
                }
            }
            top *= 10.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_do_hoa_theo_tien_trinh() {
        let counters = [
            ("pid_42_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 5.0),
            ("pid_42_luid_0x0_0x1_phys_0_eng_3_engtype_VideoDecode", 12.0),
            ("pid_7_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 1.0),
            ("khong ro", 9.0),
        ]
        .map(|(name, value)| (name.to_owned(), value));
        let found = gpu_by_process(&counters);
        assert_eq!((found.len(), found[&42], found[&7]), (2, 12.0, 1.0));
    }

    fn sample(at: f64, usage: Option<f64>) -> Sample {
        Sample {
            at,
            cpu: Cpu {
                usage,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn khong_doc_duoc_thi_khong_hien_0() {
        let items = items(&sample(0.0, None));
        assert_eq!(items.len(), 3);
        assert_eq!(items[2].brief, UNKNOWN);
        assert!(items[0].brief.starts_with(UNKNOWN));
        assert_eq!(items[1].brief, UNKNOWN);
        let first = Sample {
            is_first: true,
            ..Default::default()
        };
        assert!(super::items(&first)[0].brief.starts_with(WAITING));
    }

    #[test]
    fn lich_su_mot_phut_va_cho_trong() {
        let mut history = History::default();
        for second in 0..100 {
            // Rời tab từ giây 60 tới giây 79.
            if !(60..80).contains(&second) {
                let at = f64::from(second);
                history.add(at, &items(&sample(at, Some(at))));
            }
        }
        let segments = history.segments(Id::Cpu, 0, 0);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0][0], (0.0, 39.0));
        assert_eq!(*segments[1].last().unwrap(), (1.0, 99.0));
        history.add(300.0, &items(&sample(300.0, None)));
        assert!(history.segments(Id::Cpu, 0, 0).is_empty());
    }

    #[test]
    fn truc_dung_la_so_tron() {
        let chart = |unit| Chart {
            title: String::new(),
            unit,
            lines: vec![("a", None)],
        };
        let mut history = History::default();
        assert_eq!(history.top(Id::Gpu, 0, &chart(Unit::Percent)), 100.0);
        assert_eq!(history.top(Id::Gpu, 0, &chart(Unit::Bytes)), 102_400.0);
        history
            .lines
            .insert((Id::Gpu, 0, 0), [(0.0, 300_000.0)].into());
        assert_eq!(history.top(Id::Gpu, 0, &chart(Unit::Bytes)), 512_000.0);
    }

    #[test]
    fn cong_card_do_hoa_theo_bo_phan() {
        let counter = |name: &str, value| (name.to_owned(), value);
        let found = engines(&[
            counter("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 10.0),
            counter("pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 15.0),
            counter("pid_2_luid_0x0_0x1_phys_0_eng_1_engtype_3D", 20.0),
            counter("pid_2_luid_0x0_0x1_phys_0_eng_2_engtype_Copy", 130.0),
        ]);
        assert_eq!(found, [counter("Copy", 100.0), counter("3D", 25.0)]);
    }

    #[test]
    fn thoi_gian_bat_may() {
        assert_eq!(uptime(Duration::from_secs(3661)), "01:01:01");
        assert_eq!(uptime(Duration::from_secs(90061)), "1 ngày 01:01:01");
    }
}
