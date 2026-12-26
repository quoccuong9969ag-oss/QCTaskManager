//! Số liệu cho tab Hiệu năng. Chỉ sống khi tab này đang mở; bỏ đi là đóng hết bộ đếm.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformation, GetTickCount64, RelationCache, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
};
use windows::core::{PCWSTR, w};

use super::counters::{Counter, Query, disk_name};
use super::system;
use crate::model::performance::{Cpu, Disk, Facts, Gpu, Network, Sample, engines};

/// Hai lần đọc gần nhau hơn thế này cho số rất nhiễu nên dùng lại số cũ.
const SHORTEST: Duration = Duration::from_millis(200);

/// Mục đang mở. RAM và card đồ họa có phần chỉ đọc khi được mở.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Other,
    Memory,
    Gpu,
}

struct Counters {
    query: Query,
    utility: Option<Counter>,
    performance: Option<Counter>,
    idle: Option<Counter>,
    delay: Option<Counter>,
    read: Option<Counter>,
    written: Option<Counter>,
}

struct MemoryCounters {
    query: Query,
    /// Các phần cộng lại thành bộ nhớ chờ dùng lại.
    standby: Vec<Counter>,
    modified: Counter,
}

struct GpuCounters {
    query: Query,
    engines: Option<Counter>,
    dedicated: Option<Counter>,
    shared: Option<Counter>,
    /// Số lần đã đọc; hai lần mới có %.
    reads: u32,
}

pub struct Reader {
    started: Instant,
    facts: Arc<Facts>,
    counters: Option<Counters>,
    has_opened: bool,
    memory: Option<MemoryCounters>,
    gpu: Option<GpuCounters>,
    focus: Focus,
    /// Số byte nhận và gửi ở lần đọc trước, theo card mạng.
    network: HashMap<u64, (u64, u64)>,
    network_at: Option<Instant>,
    is_spinning: HashMap<u32, Option<bool>>,
    last: Option<(Instant, Sample)>,
}

impl Reader {
    /// `started` là mốc của trục thời gian, giữ nguyên giữa các lần mở tab.
    pub fn new(started: Instant, facts: Arc<Facts>) -> Self {
        Self {
            started,
            facts,
            counters: None,
            has_opened: false,
            memory: None,
            gpu: None,
            focus: Focus::Other,
            network: HashMap::new(),
            network_at: None,
            is_spinning: HashMap::new(),
            last: None,
        }
    }

    /// Mở bộ đếm có thể mất vài trăm mili giây, nên gọi sau khi đã báo kết quả lần đọc đầu.
    /// Trả về `true` nếu vừa mở.
    pub fn open(&mut self) -> bool {
        let is_due = !self.has_opened;
        if is_due {
            self.has_opened = true;
            self.counters = Counters::new();
        }
        is_due
    }

    /// Đổi mục đang mở: đóng bộ đếm của mục cũ, mở bộ đếm của mục mới.
    pub fn focus(&mut self, focus: Focus) {
        if self.focus != focus {
            self.focus = focus;
            self.memory = (focus == Focus::Memory).then(MemoryCounters::new).flatten();
            self.gpu = (focus == Focus::Gpu).then(GpuCounters::new).flatten();
        }
    }

    /// Mục card đồ họa vừa mở, cần đọc thêm một lần sớm.
    pub fn is_waiting(&self) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.reads < 2)
    }

    pub fn read(&mut self) -> Sample {
        let is_too_soon = |(at, _): &&(Instant, Sample)| at.elapsed() < SHORTEST;
        let mut sample = match self.last.as_ref().filter(is_too_soon) {
            Some((_, sample)) => sample.clone(),
            None => {
                let sample = self.read_all();
                self.last = Some((Instant::now(), sample.clone()));
                sample
            }
        };
        sample.has_memory_details = self.focus == Focus::Memory;
        if let (Some(memory), Some(counters)) = (&mut sample.memory, &self.memory) {
            (memory.cached, memory.modified) = counters.read();
        }
        sample.gpu = match (&mut self.gpu, self.focus) {
            (Some(counters), _) => Some(counters.read()),
            // Đang mở mục này mà không mở được bộ đếm.
            (None, Focus::Gpu) => Some(Gpu::default()),
            (None, _) => None,
        };
        sample
    }

    fn read_all(&mut self) -> Sample {
        let memory = system::memory().ok();
        let load = self.counters.as_ref().filter(|c| c.query.collect());
        let value = |counter: Option<Counter>| load?.query.value(counter?);
        let count = |pick: fn(&crate::model::performance::Memory) -> u32| memory.as_ref().map(pick);
        let cpu = Cpu {
            // Bộ đếm này vượt 100% khi CPU chạy nhanh hơn xung cơ bản.
            usage: value(load.and_then(|c| c.utility)).map(|value| value.clamp(0.0, 100.0)),
            performance: value(load.and_then(|c| c.performance)),
            processes: count(|memory| memory.processes),
            threads: count(|memory| memory.threads),
            handles: count(|memory| memory.handles),
            // SAFETY: hàm không nhận gì, chỉ trả về một số.
            uptime: Duration::from_millis(unsafe { GetTickCount64() }),
        };
        let mut disks = load.and_then(Counters::disks);
        for disk in disks.iter_mut().flatten() {
            disk.is_spinning = disk.number.and_then(|number| {
                let known = self.is_spinning.entry(number);
                *known.or_insert_with(|| system::is_spinning(number).ok())
            });
        }
        Sample {
            facts: self.facts.clone(),
            at: self.started.elapsed().as_secs_f64(),
            is_first: !self.has_opened,
            cpu,
            memory,
            disks,
            networks: self.networks(),
            ..Default::default()
        }
    }

    fn networks(&mut self) -> Option<Vec<Network>> {
        let cards = cards()?;
        let elapsed = self.network_at.map(|at| at.elapsed().as_secs_f64());
        self.network_at = Some(Instant::now());
        let old = std::mem::take(&mut self.network);
        let found = cards.iter().map(|card| {
            // SAFETY: cả hai trường của union này là cùng một số 64 bit.
            let id = unsafe { card.InterfaceLuid.Value };
            let before = old
                .get(&id)
                .copied()
                .zip(elapsed.filter(|&time| time > 0.0));
            let rate = |new: u64, pick: fn((u64, u64)) -> u64| {
                let (before, time) = before?;
                // Số đếm về 0 khi card được bật lại.
                Some(new.checked_sub(pick(before))? as f64 / time)
            };
            let network = Network {
                id,
                alias: text(&card.Alias),
                name: text(&card.Description),
                link: card.TransmitLinkSpeed,
                sent: rate(card.OutOctets, |(_, sent)| sent),
                received: rate(card.InOctets, |(received, _)| received),
            };
            self.network.insert(id, (card.InOctets, card.OutOctets));
            network
        });
        Some(found.collect())
    }
}

impl Counters {
    fn new() -> Option<Self> {
        let query = Query::new()?;
        let counters = Self {
            utility: query.add(r"\Processor Information(_Total)\% Processor Utility"),
            performance: query.add(r"\Processor Information(_Total)\% Processor Performance"),
            idle: query.add(r"\PhysicalDisk(*)\% Idle Time"),
            delay: query.add(r"\PhysicalDisk(*)\Avg. Disk sec/Transfer"),
            read: query.add(r"\PhysicalDisk(*)\Disk Read Bytes/sec"),
            written: query.add(r"\PhysicalDisk(*)\Disk Write Bytes/sec"),
            query,
        };
        counters.query.collect();
        Some(counters)
    }

    fn disks(&self) -> Option<Vec<Disk>> {
        let values = |counter: Option<Counter>| self.query.values(counter?);
        let [delay, read, written] = [self.delay, self.read, self.written].map(values);
        let find = |list: &Option<Vec<(String, f64)>>, name: &str| {
            let mut list = list.iter().flatten();
            list.find(|(other, _)| other == name)
                .map(|(_, value)| *value)
        };
        let mut disks: Vec<Disk> = values(self.idle)?
            .into_iter()
            .filter(|(name, _)| name != "_Total")
            .map(|(name, idle)| {
                let (number, letters) = disk_name(&name);
                Disk {
                    number,
                    letters,
                    busy: (100.0 - idle).clamp(0.0, 100.0),
                    delay_ms: find(&delay, &name).map(|seconds| seconds * 1000.0),
                    read: find(&read, &name),
                    written: find(&written, &name),
                    is_spinning: None,
                }
            })
            .collect();
        disks.sort_by_key(|disk| disk.number);
        Some(disks)
    }
}

impl MemoryCounters {
    fn new() -> Option<Self> {
        let query = Query::new()?;
        let standby = [
            r"\Memory\Standby Cache Normal Priority Bytes",
            r"\Memory\Standby Cache Reserve Bytes",
            r"\Memory\Standby Cache Core Bytes",
        ];
        Some(Self {
            // Thiếu một phần thì tổng sẽ sai, nên coi như không đọc được.
            standby: standby
                .map(|path| query.add(path))
                .into_iter()
                .collect::<Option<_>>()?,
            modified: query.add(r"\Memory\Modified Page List Bytes")?,
            query,
        })
    }

    /// Bộ nhớ đệm và phần đã sửa, tính bằng byte. Task Manager cũng cộng phần đã sửa vào bộ nhớ đệm.
    fn read(&self) -> (Option<u64>, Option<u64>) {
        if !self.query.collect() {
            return (None, None);
        }
        let modified = self.query.value(self.modified);
        let standby: Option<f64> = self.standby.iter().map(|&c| self.query.value(c)).sum();
        let cached = standby.zip(modified).map(|(a, b)| (a + b) as u64);
        (cached, modified.map(|value| value as u64))
    }
}

impl GpuCounters {
    fn new() -> Option<Self> {
        let query = Query::new()?;
        Some(Self {
            engines: query.add(r"\GPU Engine(*)\Utilization Percentage"),
            dedicated: query.add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            shared: query.add(r"\GPU Adapter Memory(*)\Shared Usage"),
            query,
            reads: 0,
        })
    }

    fn read(&mut self) -> Gpu {
        self.reads = self.reads.saturating_add(1);
        let is_collected = self.query.collect();
        if self.reads < 2 {
            return Gpu {
                is_loading: true,
                ..Default::default()
            };
        }
        if !is_collected {
            return Gpu::default();
        }
        let values = |counter: Option<Counter>| self.query.values(counter?);
        let sum = |counter| {
            let values = values(counter).filter(|values| !values.is_empty())?;
            Some(values.iter().map(|(_, value)| value).sum())
        };
        Gpu {
            is_loading: false,
            engines: values(self.engines).map(|values| engines(&values)),
            dedicated: sum(self.dedicated),
            shared: sum(self.shared),
        }
    }
}

/// Các card mạng thật đang nối mạng.
fn cards() -> Option<Vec<MIB_IF_ROW2>> {
    /// Hai cờ đầu của `InterfaceAndOperStatusFlags`: card thật, và lớp lọc nằm trên card thật.
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows cấp phát bảng và ghi số dòng ở đầu; bảng được trả lại đúng một lần sau khi đã
    // chép các dòng cần dùng.
    unsafe {
        if GetIfTable2(&mut table) != ERROR_SUCCESS || table.is_null() {
            return None;
        }
        let first = (&raw const (*table).Table).cast::<MIB_IF_ROW2>();
        let rows = std::slice::from_raw_parts(first, (*table).NumEntries as usize);
        let is_wanted = |row: &&MIB_IF_ROW2| {
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            flags & HARDWARE != 0 && flags & FILTER == 0 && row.OperStatus == IfOperStatusUp
        };
        let cards = rows.iter().filter(is_wanted).copied().collect();
        FreeMibTable(table.cast());
        Some(cards)
    }
}

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

pub fn facts() -> Facts {
    let (cores, caches) = processors().unzip();
    Facts {
        cpu_name: registry_text(w!("ProcessorNameString")),
        base_mhz: registry_number(w!("~MHz")).filter(|&mhz| mhz > 0),
        cores,
        threads: system::threads(),
        caches,
        gpu_names: gpu_names(),
    }
}

/// Số nhân và tổng bộ nhớ đệm từng cấp.
fn processors() -> Option<(usize, [u64; 3])> {
    let mut size = 0;
    // SAFETY: lần gọi đầu chỉ hỏi kích thước; lần sau vùng nhớ có đúng `size` byte trở lên. Trường
    // `Cache` chỉ được đọc khi Windows báo dòng đó nói về bộ nhớ đệm.
    unsafe {
        let _ = GetLogicalProcessorInformation(None, &mut size);
        let entry = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        let mut list = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); size as usize / entry];
        size = size_of_val(list.as_slice()) as u32;
        GetLogicalProcessorInformation(Some(list.as_mut_ptr()), &mut size).ok()?;
        let mut cores = 0;
        let mut caches = [0u64; 3];
        for item in list.iter().take(size as usize / entry) {
            if item.Relationship == RelationProcessorCore {
                cores += 1;
            } else if item.Relationship == RelationCache {
                let cache = item.Anonymous.Cache;
                let level = usize::from(cache.Level).checked_sub(1);
                if let Some(total) = level.and_then(|level| caches.get_mut(level)) {
                    *total += u64::from(cache.Size);
                }
            }
        }
        (cores > 0).then_some((cores, caches))
    }
}

const PROCESSOR: PCWSTR = w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");

fn registry(name: PCWSTR, kind: REG_ROUTINE_FLAGS, buffer: &mut [u16]) -> bool {
    let mut size = size_of_val(buffer) as u32;
    // SAFETY: tên là chuỗi tĩnh; vùng nhớ được truyền kèm đúng kích thước. Hàm này chỉ đọc.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PROCESSOR,
            name,
            kind,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS
}

fn registry_text(name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 256];
    let is_read = registry(name, RRF_RT_REG_SZ, &mut buffer);
    is_read.then(|| text(&buffer).trim().to_owned())
}

fn registry_number(name: PCWSTR) -> Option<u32> {
    let mut buffer = [0u16; 2];
    let is_read = registry(name, RRF_RT_REG_DWORD, &mut buffer);
    is_read.then(|| u32::from(buffer[0]) | u32::from(buffer[1]) << 16)
}

fn gpu_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for index in 0.. {
        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: `device` đã khai báo đúng kích thước.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0) }.as_bool() {
            break;
        }
        // Mỗi cổng màn hình của một card là một dòng.
        let name = text(&device.DeviceString);
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_du_cac_muc() {
        let facts = Arc::new(facts());
        println!("{facts:?}");
        assert!(facts.cpu_name.as_ref().is_some_and(|name| !name.is_empty()));
        assert!(
            facts
                .base_mhz
                .is_some_and(|mhz| (500..10_000).contains(&mhz))
        );
        assert!(
            facts
                .cores
                .is_some_and(|cores| cores <= facts.threads as usize)
        );

        let mut reader = Reader::new(Instant::now(), facts);
        let first = reader.read();
        assert!(first.is_first && first.cpu.usage.is_none() && first.memory.is_some());
        reader.open();
        reader.focus(Focus::Memory);
        std::thread::sleep(Duration::from_secs(1));
        let sample = reader.read();
        println!("{sample:?}");
        assert!(!sample.is_first);
        assert!(sample.cpu.usage.is_some_and(|usage| usage <= 100.0));
        assert!(sample.cpu.performance.is_some_and(|value| value > 0.0));
        assert!(sample.cpu.uptime > Duration::from_secs(10));
        let disks = sample.disks.unwrap();
        assert!(!disks.is_empty() && disks.iter().all(|disk| disk.read.is_some()));
        assert!(!sample.networks.unwrap().is_empty());
        let memory = sample.memory.unwrap();
        assert!(memory.cached.is_some_and(|cached| cached < memory.total));
        assert!(memory.modified <= memory.cached);
        // Đọc lại ngay thì dùng số cũ, không chia cho quãng quá ngắn.
        assert_eq!(reader.read().at, sample.at);
    }

    #[test]
    fn card_do_hoa_chi_doc_khi_mo() {
        let mut reader = Reader::new(Instant::now(), Arc::default());
        assert!(reader.read().gpu.is_none() && !reader.is_waiting());
        reader.focus(Focus::Gpu);
        assert!(reader.read().gpu.is_some());
        std::thread::sleep(Duration::from_millis(300));
        // Máy ảo không có card đồ họa: phải là "không đọc được", không phải 0.
        let gpu = reader.read().gpu.unwrap();
        println!("{gpu:?}");
        assert!(!gpu.is_loading && !reader.is_waiting());
        reader.focus(Focus::Other);
        assert!(reader.read().gpu.is_none());
    }
}
