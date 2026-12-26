//! Kiểm tra ngay trước khi đóng: đúng tiến trình đã hiện trong danh sách và được phép đóng.

use std::sync::Arc;

use windows::Win32::Foundation::{ERROR_INVALID_PARAMETER, FILETIME, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    GetProcessTimes, IsProcessCritical, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
use windows::core::{BOOL, PWSTR};

use crate::model::{Key, rules};
use crate::read::system;
use crate::win::handle::Handle;

/// PID của "Idle" và của nhân Windows.
const KERNEL: [u32; 2] = [0, 4];

/// Tiến trình người dùng đã chọn, đúng như lúc hiện trong danh sách.
#[derive(Clone, Debug)]
pub struct Target {
    pub key: Key,
    /// Tên file, để nhận ra tiến trình bị khóa cả khi chưa đọc được đường dẫn.
    pub name: Arc<str>,
    pub path: Option<Arc<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Windows cần tiến trình này.
    Locked,
    /// Chính QCTaskManager.
    Own,
    /// Explorer đang giữ thanh tác vụ và màn hình nền: chỉ được khởi động lại.
    Shell,
    NeedsAdmin,
    /// Đã tự đóng; PID có thể đã thuộc về tiến trình khác.
    Gone,
}

/// Tiến trình đã qua kiểm tra. Còn giữ handle thì Windows không cấp PID này cho tiến trình khác.
pub(super) struct Checked {
    pub pid: u32,
    pub process: Handle,
}

impl Checked {
    pub fn has_ended(&self, wait_ms: u32) -> bool {
        // SAFETY: handle còn mở và có quyền SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.process.get(), wait_ms) == WAIT_OBJECT_0 }
    }
}

/// Có được đóng các tiến trình này không. Một tiến trình bị khóa thì khóa cả nhóm; tiến trình đã tự
/// đóng thì bỏ qua, trừ khi cả nhóm đã đóng.
pub fn check(targets: &[Target]) -> Result<(), Refusal> {
    open_all(targets, PROCESS_ACCESS_RIGHTS::default()).map(|_| ())
}

pub(super) fn open_all(
    targets: &[Target],
    access: PROCESS_ACCESS_RIGHTS,
) -> Result<Vec<Checked>, Refusal> {
    let mut found = Vec::with_capacity(targets.len());
    let mut needs_admin = false;
    for target in targets {
        match open(target, access) {
            Ok(process) => found.push(process),
            Err(Refusal::Gone) => {}
            // Xem tiếp, vì trong nhóm có thể còn tiến trình bị khóa hẳn.
            Err(Refusal::NeedsAdmin) => needs_admin = true,
            Err(refusal) => return Err(refusal),
        }
    }
    match found.is_empty() {
        _ if needs_admin => Err(Refusal::NeedsAdmin),
        true => Err(Refusal::Gone),
        false => Ok(found),
    }
}

fn open(target: &Target, access: PROCESS_ACCESS_RIGHTS) -> Result<Checked, Refusal> {
    let pid = target.key.pid;
    if KERNEL.contains(&pid) {
        return Err(Refusal::Locked);
    }
    if pid == std::process::id() {
        return Err(Refusal::Own);
    }
    let path_name = target.path.as_deref().map(rules::file_name);
    if rules::is_locked(&target.name) || path_name.is_some_and(rules::is_locked) {
        return Err(Refusal::Locked);
    }
    if Some(pid) == shell() {
        return Err(Refusal::Shell);
    }
    // Hỏi thông tin trước, quyền đóng sau: tiến trình bị khóa phải được báo là bị khóa.
    let basic = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let process = open_process(pid, basic)?;
    let checked = Checked { pid, process };
    if checked.has_ended(0) || created(&checked.process) != Some(target.key.created) {
        return Err(Refusal::Gone);
    }
    // Không kiểm tra được thì coi như bị khóa.
    let path = path_of(&checked.process).ok_or(Refusal::Locked)?;
    if rules::is_locked(rules::file_name(&path)) || is_critical(&checked.process) {
        return Err(Refusal::Locked);
    }
    if let Some(expected) = &target.path
        && expected.to_lowercase() != path.to_lowercase()
    {
        return Err(Refusal::Gone);
    }
    if access == PROCESS_ACCESS_RIGHTS::default() {
        return Ok(checked);
    }
    // `checked` còn giữ handle nên PID chưa thể thuộc về tiến trình khác.
    let process = open_process(pid, basic | access)?;
    Ok(Checked { pid, process })
}

fn open_process(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<Handle, Refusal> {
    // SAFETY: không truyền con trỏ; handle trả về được `Handle` giữ và đóng.
    match unsafe { OpenProcess(access, false, pid) } {
        Ok(process) => Ok(Handle::new(process)),
        // PID không còn thuộc về tiến trình nào.
        Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => Err(Refusal::Gone),
        Err(_) => Err(Refusal::NeedsAdmin),
    }
}

/// PID của Explorer đang giữ thanh tác vụ và màn hình nền.
pub(super) fn shell() -> Option<u32> {
    let mut pid = 0;
    // SAFETY: `pid` là biến cục bộ; không có Explorer thì `window` rỗng và `pid` vẫn là 0.
    unsafe {
        let window = GetShellWindow();
        if !window.is_invalid() {
            GetWindowThreadProcessId(window, Some(&mut pid));
        }
    }
    (pid != 0).then_some(pid)
}

pub(super) fn created(process: &Handle) -> Option<u64> {
    let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: handle còn mở; bốn biến nhận kết quả là biến cục bộ.
    unsafe {
        GetProcessTimes(
            process.get(),
            &mut created,
            &mut ended,
            &mut kernel,
            &mut user,
        )
    }
    .ok()?;
    Some(system::ticks(created))
}

pub(super) fn path_of(process: &Handle) -> Option<String> {
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    // SAFETY: `length` khai báo đúng số ký tự mà `buffer` chứa được.
    unsafe {
        QueryFullProcessImageNameW(
            process.get(),
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    String::from_utf16(buffer.get(..length as usize)?).ok()
}

/// Windows dừng cả máy nếu tiến trình này bị đóng. Không hỏi được thì coi như đúng.
fn is_critical(process: &Handle) -> bool {
    let mut is_critical = BOOL::default();
    // SAFETY: handle còn mở; biến nhận kết quả là biến cục bộ.
    unsafe { IsProcessCritical(process.get(), &mut is_critical) }.is_err() || is_critical.as_bool()
}

/// Mở Explorer đang giữ thanh tác vụ để khởi động lại nó. `None` nếu đó không phải `explorer.exe` của
/// Windows, vì máy có thể dùng chương trình khác làm giao diện.
pub(super) fn open_shell(
    pid: u32,
    explorer: &str,
    access: PROCESS_ACCESS_RIGHTS,
) -> Option<Checked> {
    let basic = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let process = open_process(pid, basic | access).ok()?;
    let is_right = path_of(&process)?.eq_ignore_ascii_case(explorer)
        && !is_critical(&process)
        && shell() == Some(pid);
    is_right.then_some(Checked { pid, process })
}
