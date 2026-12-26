//! Danh sách tiến trình, đọc trong một lần gọi `NtQuerySystemInformation`.
//!
//! Microsoft chỉ ghi một phần cấu trúc này trong tài liệu. Các trường còn lại lấy theo khai báo của
//! crate `ntapi`; vị trí được kiểm tra lúc biên dịch và ý nghĩa được đối chiếu trong bài thử.

use std::collections::HashMap;
use std::mem::offset_of;
use std::sync::Arc;
use std::time::Instant;

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
use windows::Win32::System::WindowsProgramming::SYSTEM_THREAD_INFORMATION;
use windows::core::Error;

use crate::model::{Key, Process, Snapshot};

const MAX_ATTEMPTS: u32 = 5;
const FIRST_SIZE: usize = 512 * 1024;
/// Chừa thêm chỗ cho tiến trình mới mở giữa hai lần gọi.
const SPARE: usize = 64 * 1024;

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    next: u32,
    threads: u32,
    private: i64,
    hard_faults: u32,
    peak_threads: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    name_length: u16,
    name_capacity: u16,
    name: usize,
    priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    peak_virtual: usize,
    virtual_size: usize,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    peak_paged_pool: usize,
    paged_pool: usize,
    peak_nonpaged_pool: usize,
    nonpaged_pool: usize,
    pagefile: usize,
    peak_pagefile: usize,
    commit: usize,
    read_count: i64,
    write_count: i64,
    other_count: i64,
    read: i64,
    written: i64,
    other: i64,
}

const WAITING: u32 = 5;
const SUSPENDED: u32 = 5;

const _: () = {
    assert!(size_of::<SYSTEM_THREAD_INFORMATION>() == 80);
    assert!(size_of::<Entry>() == 256);
    assert!(offset_of!(Entry, private) == 8);
    assert!(offset_of!(Entry, created) == 32);
    assert!(offset_of!(Entry, user) == 40);
    assert!(offset_of!(Entry, kernel) == 48);
    assert!(offset_of!(Entry, name_length) == 56);
    assert!(offset_of!(Entry, name) == 64);
    assert!(offset_of!(Entry, pid) == 80);
    assert!(offset_of!(Entry, parent) == 88);
    assert!(offset_of!(Entry, session) == 100);
    assert!(offset_of!(Entry, commit) == 200);
    assert!(offset_of!(Entry, read) == 232);
    assert!(offset_of!(Entry, written) == 240);
};

pub struct Reader {
    started: Instant,
    /// Dùng lại giữa các lần đọc. Mảng u64 để bảo đảm căn lề.
    buffer: Vec<u64>,
    /// Tên đã đọc, để không tạo lại chuỗi ở mỗi nhịp.
    names: HashMap<Key, Arc<str>>,
}

impl Reader {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            buffer: vec![0; FIRST_SIZE / 8],
            names: HashMap::new(),
        }
    }

    pub fn read(&mut self) -> Result<Snapshot, String> {
        for _ in 0..MAX_ATTEMPTS {
            let size = self.buffer.len() * 8;
            let mut needed = 0u32;
            // SAFETY: vùng nhớ còn sống và đúng `size` byte; `needed` là biến cục bộ.
            let status = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    self.buffer.as_mut_ptr().cast(),
                    size as u32,
                    &mut needed,
                )
            };
            let at = self.started.elapsed();
            if status == STATUS_INFO_LENGTH_MISMATCH {
                let wanted = (needed as usize).max(size) + SPARE;
                self.buffer.resize(wanted.div_ceil(8), 0);
                continue;
            }
            if status.is_err() {
                return Err(Error::from_hresult(status.to_hresult()).to_string());
            }
            let length = (needed as usize).min(size);
            let mut names = HashMap::with_capacity(self.names.len());
            let processes = parse(&self.buffer, length, &self.names, &mut names)?;
            self.names = names;
            return Ok(Snapshot { at, processes });
        }
        Err("Danh sách tiến trình thay đổi quá nhanh".to_owned())
    }
}

/// Đọc từng mục, kiểm tra vị trí nằm trong `length` byte đầu của `buffer`.
fn parse(
    buffer: &[u64],
    length: usize,
    old_names: &HashMap<Key, Arc<str>>,
    names: &mut HashMap<Key, Arc<str>>,
) -> Result<Vec<Process>, String> {
    let length = length.min(buffer.len() * 8);
    let base = buffer.as_ptr().cast::<u8>();
    let mut processes = Vec::with_capacity(old_names.len() + 16);
    let mut offset = 0usize;
    loop {
        if offset
            .checked_add(size_of::<Entry>())
            .is_none_or(|end| end > length)
        {
            return Err("Dữ liệu tiến trình không đúng cấu trúc".to_owned());
        }
        // SAFETY: vừa kiểm tra cả cấu trúc nằm trong vùng nhớ; mọi trường đều là số.
        let entry = unsafe { base.add(offset).cast::<Entry>().read_unaligned() };
        // PID 0 là lúc máy rảnh, không phải tiến trình.
        if entry.pid != 0 {
            let key = Key {
                pid: entry.pid as u32,
                created: entry.created as u64,
            };
            let name = old_names.get(&key).cloned().unwrap_or_else(|| {
                let start = entry.name.wrapping_sub(base as usize);
                read_name(buffer, length, start, entry.name_length.into())
                    .unwrap_or_else(|| "Không đọc được".into())
            });
            names.insert(key, name.clone());
            processes.push(Process {
                key,
                parent: entry.parent as u32,
                session: entry.session,
                threads: entry.threads,
                name,
                cpu_time: (entry.kernel as u64).saturating_add(entry.user as u64),
                private: entry.private as u64,
                commit: entry.commit as u64,
                read: entry.read as u64,
                written: entry.written as u64,
                is_suspended: is_suspended(buffer, length, offset, entry.threads),
            });
        }
        if entry.next == 0 {
            return Ok(processes);
        }
        offset += entry.next as usize;
    }
}

/// Danh sách luồng nằm ngay sau mỗi tiến trình. Trạng thái 5 là đang chờ, lý do 5 là bị tạm dừng
/// (`KWAIT_REASON::Suspended`); Windows ghi hai số này trong tài liệu của SYSTEM_THREAD_INFORMATION.
fn is_suspended(buffer: &[u64], length: usize, process: usize, threads: u32) -> bool {
    const SIZE: usize = size_of::<SYSTEM_THREAD_INFORMATION>();
    let threads = threads as usize;
    let start = process + size_of::<Entry>();
    let fits = threads
        .checked_mul(SIZE)
        .and_then(|bytes| bytes.checked_add(start))
        .is_some_and(|end| end <= length);
    threads > 0
        && fits
        && (0..threads).all(|index| {
            let place = start + index * SIZE;
            // SAFETY: vừa kiểm tra cả danh sách nằm trong vùng nhớ; mọi trường đều là số.
            let thread = unsafe {
                let base = buffer.as_ptr().cast::<u8>();
                base.add(place)
                    .cast::<SYSTEM_THREAD_INFORMATION>()
                    .read_unaligned()
            };
            thread.ThreadState == WAITING && thread.WaitReason == SUSPENDED
        })
}

/// Tên nằm trong chính vùng nhớ đã đọc, bắt đầu ở byte `start`.
fn read_name(buffer: &[u64], length: usize, start: usize, bytes: usize) -> Option<Arc<str>> {
    let end = start.checked_add(bytes)?;
    if bytes == 0 || end > length {
        return None;
    }
    // SAFETY: `length` không vượt quá kích thước `buffer`, và byte nào cũng là u8 hợp lệ.
    let all = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length) };
    let text: Vec<u16> = all[start..end]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    Some(String::from_utf16_lossy(&text).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn du_lieu_hong_thi_bao_loi() {
        let read =
            |buffer: &[u64], length| parse(buffer, length, &HashMap::new(), &mut HashMap::new());
        assert!(read(&[0; 8], 64).is_err());
        let mut buffer = [0u64; 32];
        buffer[0] = 4096; // Mục kế tiếp nằm ngoài vùng nhớ.
        assert!(read(&buffer, 256).is_err());
        buffer[0] = 0;
        assert!(read(&buffer, 256).unwrap().is_empty()); // PID 0 bị bỏ.
        buffer[10] = 7; // PID 7, con trỏ tên hỏng.
        buffer[7] = 20;
        buffer[8] = 1;
        assert_eq!(&*read(&buffer, 256).unwrap()[0].name, "Không đọc được");
    }

    #[test]
    fn thay_chinh_minh_va_khong_co_pid_0() {
        let mut reader = Reader::new();
        let list = reader.read().unwrap().processes;
        assert!(list.iter().all(|p| p.key.pid != 0));
        assert!(list.iter().any(|p| p.key.pid == std::process::id()));
        assert!(list.iter().any(|p| &*p.name == "System" && p.key.pid == 4));
    }

    #[test]
    fn nhan_ra_tien_trinh_bi_tam_dung() {
        use std::os::windows::process::CommandExt;
        const CREATE_SUSPENDED: u32 = 4;
        let start = |flags| {
            std::process::Command::new("ping")
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .creation_flags(flags)
                .spawn()
                .unwrap()
        };
        let mut children = [start(CREATE_SUSPENDED), start(0)];
        std::thread::sleep(Duration::from_secs(1));
        let list = Reader::new().read().unwrap().processes;
        let states = children.each_mut().map(|child| {
            let found = list.iter().find(|p| p.key.pid == child.id());
            let _ = child.kill();
            let _ = child.wait();
            found.map(|process| process.is_suspended)
        });
        assert_eq!(states, [Some(true), Some(false)]);
    }

    #[test]
    fn con_chay_vong_lap() {
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "while ($true) {}"])
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let mut reader = Reader::new();
        let before = reader.read().unwrap();
        let interval = Duration::from_secs(3);
        std::thread::sleep(interval);
        let after = reader.read().unwrap();
        let threads = crate::read::system::threads();
        let rates = crate::model::rates(&before, &after, interval, threads);
        let found = after
            .processes
            .iter()
            .position(|p| p.key.pid == child.id())
            .and_then(|index| rates[index]);
        child.kill().unwrap();
        child.wait().unwrap();
        let expected = 100.0 / f64::from(threads);
        let cpu = found.unwrap().cpu;
        // Máy ảo bận có thể không cho con chạy hết một luồng.
        assert!(
            cpu > expected * 0.6 && cpu < expected * 1.4,
            "{cpu} / {expected}"
        );
    }
}
