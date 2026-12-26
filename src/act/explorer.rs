//! Khởi động lại Explorer khi thanh tác vụ hoặc màn hình nền bị đơ.

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::{PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetShellWindow};
use windows::core::w;

use super::guard::{open_shell, shell};
use super::run;
use crate::win::{self, elevation};

const END_MS: u32 = 10_000;
/// Windows thường tự mở lại Explorer; chờ một lúc trước khi tự mở.
const GRACE: Duration = Duration::from_secs(2);
const RETURN: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// App đang có quyền quản trị nên Explorer do nó mở cũng sẽ có quyền đó.
    Elevated,
    /// Không đóng được Explorer cũ.
    NotClosed,
    /// Thanh tác vụ chưa trở lại.
    NotBack,
}

/// Hàm này có thể chờ gần 30 giây nên không được gọi trên luồng giao diện.
pub fn restart() -> Result<(), Failure> {
    // Không biết chắc quyền của mình thì cũng không làm.
    if elevation::is_elevated().unwrap_or(true) {
        return Err(Failure::Elevated);
    }
    restart_any()
}

fn restart_any() -> Result<(), Failure> {
    let folder = win::windows_folder().ok_or(Failure::NotBack)?;
    let explorer = Path::new(&folder).join("explorer.exe");
    let explorer = explorer.to_string_lossy();
    // Không có Explorer nào giữ thanh tác vụ thì chỉ cần mở.
    if let Some(pid) = shell() {
        let process = open_shell(pid, &explorer, PROCESS_TERMINATE).ok_or(Failure::NotClosed)?;
        // SAFETY: handle còn mở, có quyền đóng, và đã kiểm tra đúng là Explorer của Windows.
        let ended = unsafe { TerminateProcess(process.process.get(), 1) };
        if ended.is_err() || !process.has_ended(END_MS) {
            return Err(Failure::NotClosed);
        }
    }
    if wait(GRACE) {
        return Ok(());
    }
    run::open(&explorer, "", false).map_err(|_| Failure::NotBack)?;
    match wait(RETURN) {
        true => Ok(()),
        false => Err(Failure::NotBack),
    }
}

/// Chờ tới khi có lại cả màn hình nền và thanh tác vụ.
fn wait(time: Duration) -> bool {
    let started = Instant::now();
    loop {
        // SAFETY: các hàm chỉ hỏi thông tin; tên lớp là chuỗi tĩnh.
        let is_back = unsafe {
            GetShellWindow() != HWND::default() && FindWindowW(w!("Shell_TrayWnd"), None).is_ok()
        };
        if is_back || started.elapsed() >= time {
            return is_back;
        }
        sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Đóng Explorer thật nên chỉ chạy khi gọi đích danh, trên máy ảo của GitHub.
    #[test]
    #[ignore = "đóng Explorer thật, chỉ chạy trên máy ảo"]
    fn khoi_dong_lai_that() {
        let old = shell();
        assert_eq!(restart_any(), Ok(()));
        let new = shell();
        println!("Explorer: {old:?} thành {new:?}");
        assert!(new.is_some() && new != old);
    }
}
