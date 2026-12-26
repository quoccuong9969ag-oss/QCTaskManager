//! Gom số của tab đang mở, cộng phần còn thiếu, thành một nhịp chẩn đoán 2 giây.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
};

use super::counters::{Disk, Load};
use super::{system, window};
use crate::model::diagnose::{self, App, Diagnosis, Reading, Report, TICK};
use crate::model::explain::{Folders, explain};
use crate::model::{self, CpuTimes, Snapshot, group};
use crate::win::{link::known_folder, windows_folder};

/// Các nhịp đọc hay lệch vài mili giây; không chờ thêm cả một nhịp vì chuyện đó.
const SLACK: Duration = Duration::from_millis(100);

/// Phần biết thêm về một tiến trình, do luồng đọc giữ.
pub struct Known {
    pub group: Arc<str>,
    pub path: Option<Arc<str>>,
    pub services: Option<Arc<str>>,
}

#[derive(Default)]
pub struct Watcher {
    diagnosis: Diagnosis,
    before: Option<(Instant, Snapshot, Option<CpuTimes>)>,
    /// Số giây và số đo của từng lần đọc bộ đếm từ nhịp trước.
    loads: Vec<(f64, Load)>,
    loaded_at: Option<Instant>,
    folders: Option<Folders>,
    is_spinning: HashMap<u32, Option<bool>>,
}

impl Watcher {
    /// Quên hết để đo lại, giữ phần không đổi của máy.
    pub fn forget(&mut self) {
        self.diagnosis = Diagnosis::default();
        self.before = None;
        self.loads.clear();
        self.loaded_at = None;
    }

    pub fn add_load(&mut self, load: Load) {
        let now = Instant::now();
        // Lần đầu bộ đếm tính cả quãng trước khi theo dõi, nên chỉ lấy làm mốc.
        if let Some(at) = self.loaded_at.replace(now) {
            self.loads
                .push((now.duration_since(at).as_secs_f64(), load));
        }
    }

    /// Lúc cần nhịp kế tiếp, khi các lần đọc cách nhau `interval`.
    pub fn due(&self, interval: Duration) -> Instant {
        match &self.before {
            Some((at, ..)) => *at + interval.max(TICK),
            None => Instant::now(),
        }
    }

    pub fn is_due(&self, interval: Duration) -> bool {
        self.due(interval) <= Instant::now() + SLACK
    }

    /// `known` trả lời theo vị trí trong `snapshot`. `None` là nhịp đầu, chỉ làm mốc.
    pub fn tick(
        &mut self,
        snapshot: &Snapshot,
        threads: u32,
        interval: Duration,
        known: impl Fn(usize) -> Known,
    ) -> Option<Report> {
        let now = Instant::now();
        let times = system::cpu_times().ok();
        let before = self.before.replace((now, snapshot.clone(), times));
        let loads = std::mem::take(&mut self.loads);
        let (at, old, old_times) = before?;
        let elapsed = now.duration_since(at);
        if elapsed > interval.max(TICK) * 3 {
            // Máy vừa ngủ dậy.
            self.diagnosis = Diagnosis::default();
            return None;
        }
        let rates = model::rates(&old, snapshot, interval.max(TICK), threads);
        let load = blend(loads);
        let known: Vec<Known> = (0..snapshot.processes.len()).map(known).collect();
        let keys: Vec<Arc<str>> = known.iter().map(|known| known.group.clone()).collect();
        let hung: Vec<u32> = window::open()
            .unwrap_or_default()
            .iter()
            .filter(|window| window.is_hung)
            .map(|window| window.pid)
            .collect();
        let folders = self.folders.get_or_insert_with(folders);
        let apps = group::group(&snapshot.processes, &keys, &rates)
            .iter()
            .filter_map(|group| {
                let index = *group.members.first()?;
                let (first, known) = (&snapshot.processes[index], &known[index]);
                let members = group
                    .members
                    .iter()
                    .map(|&index| &snapshot.processes[index]);
                Some(App {
                    key: known.group.clone(),
                    name: first.name.clone(),
                    services: known.services.clone(),
                    cpu: group.rates.map(|rates| rates.cpu),
                    transfer: group.rates.map(|rates| rates.read + rates.written),
                    private: group.private,
                    commit: members.clone().map(|process| process.commit).sum(),
                    is_hung: members
                        .clone()
                        .any(|process| hung.contains(&process.key.pid)),
                    explanation: explain(
                        &first.name,
                        known.path.as_deref(),
                        first.key.pid,
                        first.parent,
                        folders,
                    ),
                })
            })
            .collect();
        let disks = load.disks.map(|disks| {
            disks
                .into_iter()
                .map(|disk| diagnose::Disk {
                    is_spinning: disk.number.and_then(|number| {
                        *self
                            .is_spinning
                            .entry(number)
                            .or_insert_with(|| system::is_spinning(number).ok())
                    }),
                    letters: disk.letters,
                    busy: disk.busy,
                    delay_ms: disk.delay_ms,
                })
                .collect()
        });
        Some(
            self.diagnosis.add(&Reading {
                elapsed,
                threads,
                cpu: old_times
                    .zip(times)
                    .and_then(|(old, new)| model::total_cpu(old, new)),
                memory: system::memory().ok(),
                pages_input: load.pages_input,
                drivers: load.drivers,
                disks,
                drive: system::system_drive().ok(),
                // SAFETY: hàm không nhận tham số.
                uptime: Duration::from_millis(unsafe { GetTickCount64() }),
                apps,
            }),
        )
    }
}

fn folders() -> Folders {
    let clean = |path: Option<String>| {
        let path = path.unwrap_or_default().to_lowercase();
        path.trim_end_matches('\\').to_owned()
    };
    Folders {
        windows: clean(windows_folder()),
        programs: clean(known_folder(&FOLDERID_ProgramFiles)),
        programs_x86: clean(known_folder(&FOLDERID_ProgramFilesX86)),
        data: clean(known_folder(&FOLDERID_ProgramData)),
    }
}

/// Trung bình theo thời gian của các lần đọc trong một nhịp. Có lần không đọc được thì cả nhịp là không
/// đọc được.
fn blend(loads: Vec<(f64, Load)>) -> Load {
    let total: f64 = loads.iter().map(|(seconds, _)| seconds).sum();
    let mean = |of: &dyn Fn(&Load) -> Option<f64>| {
        let sum: Option<f64> = loads
            .iter()
            .map(|(seconds, load)| Some(of(load)? * seconds))
            .sum();
        sum.filter(|_| total > 0.0).map(|sum| sum / total)
    };
    let disks = loads.last().and_then(|(_, load)| {
        // Ổ vừa cắm hay vừa rút giữa nhịp thì bỏ qua ổ đó.
        let same = |load: &Load, wanted: &Disk| -> Option<(f64, Option<f64>)> {
            let disk =
                load.disks.iter().flatten().find(|disk| {
                    (disk.number, &disk.letters) == (wanted.number, &wanted.letters)
                })?;
            Some((disk.busy, disk.delay_ms))
        };
        let is_readable = loads.iter().all(|(_, load)| load.disks.is_some());
        load.disks.as_ref().filter(|_| is_readable).map(|disks| {
            disks
                .iter()
                .filter_map(|disk| {
                    Some(Disk {
                        number: disk.number,
                        letters: disk.letters.clone(),
                        busy: mean(&|load| Some(same(load, disk)?.0))?,
                        delay_ms: mean(&|load| same(load, disk)?.1),
                    })
                })
                .collect()
        })
    });
    Load {
        disks,
        pages_input: mean(&|load| load.pages_input),
        drivers: mean(&|load| load.drivers),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(busy: f64, pages: Option<f64>) -> Load {
        Load {
            disks: Some(vec![Disk {
                number: Some(0),
                letters: "C:".to_owned(),
                busy,
                delay_ms: Some(busy),
            }]),
            pages_input: pages,
            drivers: Some(2.0),
        }
    }

    #[test]
    fn gop_cac_lan_doc_trong_mot_nhip() {
        // Bốn lần đọc 0,5 giây, hai lần 1 giây hay một lần 2 giây ra cùng một số.
        let same = [
            vec![(0.5, 40.0), (0.5, 60.0), (0.5, 80.0), (0.5, 100.0)],
            vec![(1.0, 50.0), (1.0, 90.0)],
            vec![(2.0, 70.0)],
            vec![(1.5, 60.0), (0.5, 100.0)],
        ];
        for reads in same {
            let loads = reads.iter().map(|&(s, busy)| (s, load(busy, Some(busy))));
            let mixed = blend(loads.collect());
            let disk = &mixed.disks.unwrap()[0];
            assert!((disk.busy - 70.0).abs() < 1e-9);
            assert!((disk.delay_ms.unwrap() - 70.0).abs() < 1e-9);
            assert!((mixed.pages_input.unwrap() - 70.0).abs() < 1e-9);
        }
        let mixed = blend(vec![(1.0, load(1.0, None)), (1.0, load(1.0, Some(5.0)))]);
        assert_eq!((mixed.pages_input, mixed.drivers), (None, Some(2.0)));
        let empty = blend(Vec::new());
        assert!(empty.disks.is_none() && empty.drivers.is_none());
    }
}
