//! Đo từng khâu lúc mở app, chỉ bật khi chạy với `--do-mo file`.

use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

static MARKS: Mutex<Option<Vec<(String, f64)>>> = Mutex::new(None);

pub fn enable() {
    *MARKS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Vec::new());
}

pub fn is_on() -> bool {
    MARKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
}

/// Ghi lại lúc xong một khâu, tính từ khi Windows tạo tiến trình.
pub fn mark(name: impl Into<String>) {
    if let Some(marks) = MARKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        marks.push((name.into(), age().unwrap_or(f64::NAN)));
    }
}

/// Các khâu đã ghi, và tắt việc đo. `None` nếu không đo.
pub fn take() -> Option<String> {
    let marks = MARKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()?;
    let lines = marks
        .iter()
        .map(|(name, at)| format!("{at:7.1} ms  {name}\r\n"));
    Some(lines.collect())
}

/// Số mili giây từ khi Windows tạo tiến trình này.
fn age() -> Option<f64> {
    let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: các biến nhận kết quả là biến cục bộ; handle của chính tiến trình luôn dùng được.
    let now = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut ended,
            &mut kernel,
            &mut user,
        )
        .ok()?;
        GetSystemTimePreciseAsFileTime()
    };
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // FILETIME đếm theo 100 nano giây.
    Some(ticks(now).saturating_sub(ticks(created)) as f64 / 10_000.0)
}
