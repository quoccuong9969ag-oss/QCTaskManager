//! Số byte mạng của từng tiến trình, lấy từ sự kiện TCP và UDP của nhân Windows (ETW). Cần quyền quản
//! trị, và chỉ chạy khi người dùng bật cột Mạng.
//!
//! Phiên ETW sống ngoài app: app tắt ngang thì phiên còn lại, nên lần mở sau phải dọn (`clean`).

use std::collections::HashMap;
use std::mem::offset_of;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_RECORD, EVENT_TRACE_CONTROL,
    EVENT_TRACE_CONTROL_FLUSH, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_FLAG_NETWORK_TCPIP,
    EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE,
    EVENT_TRACE_SYSTEM_LOGGER_MODE, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD,
    PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE, ProcessTrace, StartTraceW, TcpIpGuid,
    UdpIpGuid, WNODE_FLAG_TRACED_GUID,
};
use windows::core::{GUID, PCWSTR, PWSTR, w};

const NAME: PCWSTR = w!("QCTaskManager-Mang");
/// Tài liệu yêu cầu mỗi phiên có mã riêng, khác `SystemTraceControlGuid`.
const SESSION: GUID = GUID::from_u128(0x6f1d9f0e_52b7_4b0c_9d43_2f0c7f7f5a61);
/// Sự kiện gửi và nhận, theo tài liệu lớp TcpIp và UdpIp: 10, 11 là IPv4; 26, 27 là IPv6.
const TRANSFERS: [u8; 4] = [10, 11, 26, 27];
/// Giá trị OpenTraceW trả về khi lỗi (INVALID_PROCESSTRACE_HANDLE).
const INVALID: u64 = u64::MAX;

type Totals = Mutex<HashMap<u32, u64>>;

/// Windows ghi tên phiên ngay sau phần thuộc tính.
#[repr(C)]
struct Properties {
    base: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

impl Properties {
    fn new() -> Self {
        let mut base = EVENT_TRACE_PROPERTIES::default();
        base.Wnode.BufferSize = size_of::<Self>() as u32;
        base.Wnode.Guid = SESSION;
        base.Wnode.ClientContext = 1; // Đồng hồ QueryPerformanceCounter.
        base.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        base.BufferSize = 64; // KB
        base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_SYSTEM_LOGGER_MODE;
        base.FlushTimer = 1; // Giây
        base.EnableFlags = EVENT_TRACE_FLAG_NETWORK_TCPIP;
        base.LoggerNameOffset = offset_of!(Self, name) as u32;
        Self {
            base,
            name: [0; 64],
        }
    }
}

pub struct Network {
    trace: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
    totals: Arc<Totals>,
    since: Instant,
}

/// Dừng phiên còn sót từ lần chạy trước. Không có phiên nào thì Windows chỉ báo lỗi.
pub fn clean() {
    control(EVENT_TRACE_CONTROL_STOP);
}

fn control(code: EVENT_TRACE_CONTROL) {
    let mut properties = Properties::new();
    // SAFETY: vùng nhớ có đúng kích thước đã khai báo, gồm chỗ cho tên phiên.
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            NAME,
            (&raw mut properties).cast(),
            code,
        );
    }
}

impl Network {
    /// `None` khi không đủ quyền hoặc Windows không mở được phiên.
    pub fn start() -> Option<Self> {
        clean();
        let totals = Arc::<Totals>::default();
        let mut session = CONTROLTRACE_HANDLE::default();
        let mut properties = Properties::new();
        // SAFETY: vùng nhớ có đúng kích thước đã khai báo. `Context` trỏ tới `totals`; luồng đọc sự
        // kiện giữ một bản của `totals` tới khi ProcessTrace xong nên con trỏ luôn còn dùng được.
        let trace = unsafe {
            if StartTraceW(&mut session, NAME, (&raw mut properties).cast()) != ERROR_SUCCESS {
                return None;
            }
            let mut log = EVENT_TRACE_LOGFILEW {
                LoggerName: PWSTR(NAME.0.cast_mut()),
                Context: Arc::as_ptr(&totals).cast_mut().cast(),
                ..Default::default()
            };
            log.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            OpenTraceW(&mut log)
        };
        if trace.Value == INVALID {
            clean();
            return None;
        }
        let kept = totals.clone();
        let thread = thread::spawn(move || {
            // SAFETY: `trace` vừa được mở. Hàm trả về khi phiên bị dừng.
            let _ = unsafe { ProcessTrace(&[trace], None, None) };
            drop(kept);
        });
        Some(Self {
            trace,
            thread: Some(thread),
            totals,
            since: Instant::now(),
        })
    }

    /// Byte mỗi giây theo PID, tính từ lần gọi trước.
    pub fn take(&mut self) -> HashMap<u32, f64> {
        // Để Windows tự đẩy thì có lúc số liệu đến trễ vài giây. Phần được đẩy ở đây kịp cho nhịp sau.
        control(EVENT_TRACE_CONTROL_FLUSH);
        let totals =
            std::mem::take(&mut *self.totals.lock().unwrap_or_else(PoisonError::into_inner));
        let seconds = self.since.elapsed().as_secs_f64().max(0.001);
        self.since = Instant::now();
        totals
            .into_iter()
            .map(|(pid, bytes)| (pid, bytes as f64 / seconds))
            .collect()
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        clean();
        // SAFETY: `trace` chỉ đóng một lần. Phiên đã dừng nên ProcessTrace sẽ trả về.
        let _ = unsafe { CloseTrace(self.trace) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Windows gọi trên luồng của ProcessTrace, một lần cho mỗi sự kiện.
unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: Windows đưa bản ghi hợp lệ trong lúc gọi; `UserContext` là `Context` ở `start`. Dữ liệu
    // chỉ được đọc trong độ dài Windows báo, và có thể không căn lề.
    unsafe {
        let record = &*record;
        let header = &record.EventHeader;
        let is_transfer = [TcpIpGuid, UdpIpGuid].contains(&header.ProviderId)
            && TRANSFERS.contains(&header.EventDescriptor.Opcode);
        if !is_transfer || record.UserDataLength < 8 {
            return;
        }
        // Hai trường đầu của cả bốn loại sự kiện: PID và số byte.
        let data = record.UserData.cast::<u32>();
        let (pid, size) = (data.read_unaligned(), data.add(1).read_unaligned());
        if let Some(totals) = record.UserContext.cast::<Totals>().as_ref() {
            let mut totals = totals.lock().unwrap_or_else(PoisonError::into_inner);
            *totals.entry(pid).or_default() += u64::from(size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    /// Gửi 8 MB qua TCP trong chính bài thử rồi xem có đếm đúng cho PID này không.
    #[test]
    #[ignore = "phiên ETW dùng chung một tên, phải chạy riêng: bài thử của worker cũng dọn phiên này"]
    fn dem_dung_tien_trinh() {
        if !crate::win::elevation::is_elevated().unwrap_or(false) {
            assert!(Network::start().is_none());
            return;
        }
        const SIZE: usize = 8 << 20;
        let mut network = Network::start().unwrap();
        thread::sleep(Duration::from_millis(500));
        network.take();
        let started = Instant::now();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let sender = thread::spawn(move || {
            let mut stream = TcpStream::connect(address).unwrap();
            stream.write_all(&vec![1u8; SIZE]).unwrap();
        });
        let mut received = Vec::new();
        listener
            .accept()
            .unwrap()
            .0
            .read_to_end(&mut received)
            .unwrap();
        sender.join().unwrap();
        assert_eq!(received.len(), SIZE);
        thread::sleep(Duration::from_millis(2500));
        let speeds = network.take();
        let own = speeds.get(&std::process::id()).copied().unwrap_or(0.0);
        let bytes = own * started.elapsed().as_secs_f64();
        println!("{bytes} byte, {} tiến trình", speeds.len());
        // Cả gửi và nhận đều là của tiến trình này.
        assert!(bytes > SIZE as f64 * 0.9, "{bytes}");
        assert!(bytes < SIZE as f64 * 3.0, "{bytes}");

        // Tải thật từ mạng ngoài bằng một tiến trình khác, nhiều lượt vì số liệu từng có lúc đến trễ.
        for round in 1..=6 {
            let curl = std::process::Command::new("curl.exe")
                .args(["-sfL", "-o", "NUL", "-w", "%{size_download}"])
                .arg("https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe")
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let pid = curl.id();
            let output = curl.wait_with_output().unwrap();
            assert!(output.status.success(), "{output:?}");
            let size: f64 = String::from_utf8(output.stdout).unwrap().parse().unwrap();
            // Đọc theo nhịp nhanh nhất của app tới khi thấy đủ.
            let ended = Instant::now();
            let mut bytes = 0.0;
            while bytes < size * 0.98 && ended.elapsed().as_secs() < 10 {
                let since = network.since;
                bytes += network.take().get(&pid).copied().unwrap_or(0.0)
                    * network.since.duration_since(since).as_secs_f64();
                thread::sleep(Duration::from_millis(500));
            }
            let delay = ended.elapsed().as_secs_f64();
            println!("Lượt {round}: tải {size} byte, đếm được {bytes:.0}, sau {delay:.1} giây");
            // Dữ liệu mã hoá và phần bắt tay làm số đếm lớn hơn file một chút.
            assert!(bytes > size * 0.98 && bytes < size * 1.2, "{bytes}");
            assert!(delay < 2.5, "{delay}");
        }
        drop(network);
        // Dừng xong thì mở lại được, không vướng phiên cũ.
        drop(Network::start().unwrap());
    }
}
