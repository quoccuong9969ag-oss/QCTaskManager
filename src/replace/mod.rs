//! Thay Task Manager của Windows bằng app này (mục B8a của PLAN.md): chuyển hướng `taskmgr.exe` bằng
//! giá trị `Debugger`, cài và gỡ app. Mọi vị trí đều viết cứng.

mod install;
mod original;

use std::path::{Path, PathBuf};

use crate::act::{registry, run};
use crate::tweak;
use crate::win::elevation;
use crate::win::registry::{Hive, Key, View};

pub use install::{exe, folder, is_installed, is_outdated};
pub use original::{has_returned, has_store, is_replaced};

/// Windows chạy chương trình ghi ở đây thay cho `taskmgr.exe`, kèm đường dẫn cũ làm tham số:
/// <https://learn.microsoft.com/windows/win32/services/debugging-a-service>
const REDIRECT: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";
const VALUE: &str = "Debugger";

/// Tham số cho bản chạy với quyền quản trị. Chỉ nhận các việc trong `Action`.
pub const COMMAND: &str = "--thay";
/// Tham số trong mục gỡ cài đặt của Windows.
pub const UNINSTALL: &str = "--go-cai-dat";
/// Mở cửa sổ thật, chờ danh sách có dữ liệu rồi tự đóng.
pub const SELF_CHECK: &str = "--tu-kiem-tra";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// App khác đang thay Task Manager. Kèm lệnh của nó.
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Enable,
    Disable,
    Update,
    Uninstall,
    /// Hoàn tác các mục Tăng tốc của máy rồi gỡ.
    UndoAndUninstall,
    /// Thay hẳn file của Windows.
    ReplaceFile,
    RestoreFile,
}

const ACTIONS: [(Action, &str); 7] = [
    (Action::Enable, "bat"),
    (Action::Disable, "tat"),
    (Action::Update, "cap-nhat"),
    (Action::Uninstall, "go"),
    (Action::UndoAndUninstall, "hoan-tac-go"),
    (Action::ReplaceFile, "xoa-goc"),
    (Action::RestoreFile, "tra-goc"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Người dùng bấm Không ở câu hỏi quyền quản trị.
    Cancelled,
    /// App khác đang thay Task Manager.
    Other,
    /// Không chép được vào Program Files.
    NotCopied,
    /// Bản trong Program Files mới hơn.
    Newer,
    /// Bản vừa chép không tự kiểm tra được.
    NotWorking,
    /// Windows không lưu thay đổi.
    NotSaved,
    /// Gỡ xong phần thay Task Manager nhưng còn sót file hoặc khoá.
    NotRemoved,
    /// Không đặt được app vào chỗ của `taskmgr.exe`.
    NotReplaced,
    /// Windows không lấy lại được `taskmgr.exe` gốc.
    NotRestored,
    /// Chưa hoàn tác được các mục Tăng tốc nên chưa gỡ.
    NotUndone,
    /// Không mở được bản có quyền quản trị, hoặc nó dừng giữa chừng.
    Unknown,
}

/// Mã thoát bắt đầu từ đây, để không lẫn với mã lỗi chung.
const FIRST_CODE: u8 = 10;
const FAILURES: [Failure; 10] = [
    Failure::Other,
    Failure::NotCopied,
    Failure::Newer,
    Failure::NotWorking,
    Failure::NotSaved,
    Failure::NotRemoved,
    Failure::NotReplaced,
    Failure::NotRestored,
    Failure::NotUndone,
    Failure::Unknown,
];

impl Failure {
    pub fn text(self) -> &'static str {
        match self {
            Self::Cancelled => "",
            Self::Other => {
                "Một app khác đang thay Task Manager, nên QCTaskManager không ghi đè. Hãy tắt phần này \
                 trong app đó trước."
            }
            Self::NotCopied => "Không chép được app vào Program Files, nên chưa thay đổi gì.",
            Self::Newer => {
                "Máy đã có bản QCTaskManager mới hơn trong Program Files. Hãy dùng bản đó."
            }
            Self::NotWorking => {
                "Bản vừa chép không mở được cửa sổ khi tự kiểm tra, nên chưa thay Task Manager."
            }
            Self::NotSaved => "Windows không lưu thay đổi này.",
            Self::NotRemoved => {
                "Task Manager của Windows đã trở lại, nhưng chưa xoá hết file của QCTaskManager."
            }
            Self::NotReplaced => {
                "Không thay được Task Manager của Windows, nên đã để lại như cũ. Hãy đóng Task Manager \
                 rồi thử lại."
            }
            Self::NotRestored => {
                "Windows chưa lấy lại được Task Manager gốc, nên QCTaskManager vẫn ở lại để bạn dùng. \
                 Hãy khởi động lại máy rồi thử lại."
            }
            Self::NotUndone => {
                "Chưa hoàn tác được các mục Tăng tốc, nên chưa gỡ app. Hãy mở tab Tăng tốc để xem."
            }
            Self::Unknown => "Không làm xong được. Hãy thử lại.",
        }
    }
}

pub fn state() -> State {
    let own = exe();
    let found =
        Key::open(Hive::LocalMachine, REDIRECT, View::Bits64).and_then(|key| key.text(VALUE));
    match (found, own) {
        (None, _) => State::Off,
        (Some(found), Some(own)) if is_same(&found, &own) => State::On,
        (Some(found), _) => State::Other(found),
    }
}

fn is_same(command: &str, exe: &Path) -> bool {
    let exe = exe.to_string_lossy().to_lowercase();
    command.trim().trim_matches('"').to_lowercase() == exe
}

/// File để mở lại chính app này. Bản đứng tên `taskmgr.exe` thì dùng bản đã cài, vì Windows có thể
/// chuyển hướng tên đó và làm mất tham số.
pub fn own_exe() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let name = own.file_name()?.to_string_lossy().to_lowercase();
    let installed = exe().filter(|exe| name == "taskmgr.exe" && exe.exists());
    Some(installed.unwrap_or(own))
}

/// Làm một việc, hỏi quyền quản trị nếu chưa có. Có thể lâu nên không gọi trên luồng giao diện.
pub fn request(action: Action) -> Result<(), Failure> {
    if elevation::is_elevated().unwrap_or(false) {
        return perform(action);
    }
    let own = own_exe().ok_or(Failure::Unknown)?;
    let name = ACTIONS
        .iter()
        .find(|(known, _)| *known == action)
        .map_or("", |(_, name)| name);
    match run::wait_as_admin(&own.to_string_lossy(), &format!("{COMMAND} {name}")) {
        Ok(0) => Ok(()),
        Ok(code) => Err(from_code(code)),
        Err(run::Failure::Cancelled) => Err(Failure::Cancelled),
        Err(run::Failure::Other(_)) => Err(Failure::Unknown),
    }
}

/// Phần chạy với quyền quản trị. Trả về mã thoát.
pub fn run_command(name: Option<&str>) -> u8 {
    let action = ACTIONS.iter().find(|(_, known)| Some(*known) == name);
    let result = match action {
        Some((action, _)) => perform(*action),
        None => Err(Failure::Unknown),
    };
    match result {
        Ok(()) => 0,
        Err(failure) => code(failure),
    }
}

fn code(failure: Failure) -> u8 {
    let at = FAILURES.iter().position(|known| *known == failure);
    FIRST_CODE + at.unwrap_or(FAILURES.len() - 1) as u8
}

fn from_code(code: u32) -> Failure {
    let at = code.checked_sub(FIRST_CODE.into());
    at.and_then(|at| FAILURES.get(at as usize))
        .copied()
        .unwrap_or(Failure::Unknown)
}

fn perform(action: Action) -> Result<(), Failure> {
    match action {
        Action::Enable => enable(),
        Action::Disable => disable(),
        Action::Update => {
            let exe = install::place()?;
            match is_replaced() {
                true => without_redirect(|| original::replace(&exe)),
                false => Ok(()),
            }
        }
        Action::Uninstall => {
            // Trả lại Task Manager trước: không để lúc nào nó trỏ vào file đã mất.
            original::restore()?;
            disable()?;
            install::remove()
        }
        Action::UndoAndUninstall => {
            tweak::undo_machine().map_err(|_| Failure::NotUndone)?;
            perform(Action::Uninstall)
        }
        Action::ReplaceFile => {
            if state() != State::On {
                return Err(Failure::NotReplaced);
            }
            let exe = install::place()?;
            without_redirect(|| original::replace(&exe))
        }
        Action::RestoreFile => original::restore(),
    }
}

/// Tạm bỏ chuyển hướng trong lúc thay file, rồi bật lại nếu trước đó đang bật.
fn without_redirect(work: impl FnOnce() -> Result<(), Failure>) -> Result<(), Failure> {
    let was_on = state() == State::On;
    disable()?;
    let result = work();
    if was_on {
        redirect()?;
    }
    result
}

fn enable() -> Result<(), Failure> {
    if matches!(state(), State::Other(_)) {
        return Err(Failure::Other);
    }
    install::place()?;
    redirect()
}

fn redirect() -> Result<(), Failure> {
    let exe = exe().ok_or(Failure::NotSaved)?;
    let command = format!("\"{}\"", exe.display());
    let written = registry::write_text(Hive::LocalMachine, REDIRECT, VALUE, &command);
    if written.is_err() || state() != State::On {
        let _ = disable();
        return Err(Failure::NotSaved);
    }
    Ok(())
}

/// Chỉ xoá giá trị trỏ tới app này; của app khác thì để nguyên.
fn disable() -> Result<(), Failure> {
    if state() != State::On {
        return Ok(());
    }
    let _ = registry::remove_value(Hive::LocalMachine, REDIRECT, VALUE);
    let _ = registry::remove_empty_key(Hive::LocalMachine, REDIRECT);
    match state() {
        State::On => Err(Failure::NotSaved),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nhan_ra_lenh_cua_minh() {
        let exe = Path::new(r"C:\Program Files\QCTaskManager\QCTaskManager.exe");
        assert!(is_same(
            r#""C:\Program Files\QCTaskManager\QCTaskManager.exe""#,
            exe
        ));
        assert!(is_same(
            r"c:\program files\qctaskmanager\qctaskmanager.EXE",
            exe
        ));
        assert!(!is_same(r#""C:\Tools\procexp64.exe""#, exe));
        assert!(!is_same(
            r#""C:\Program Files\QCTaskManager\QCTaskManager.exe" /x"#,
            exe
        ));
    }

    #[test]
    fn ma_thoat_doi_duoc_hai_chieu() {
        for failure in FAILURES {
            assert_eq!(from_code(code(failure).into()), failure);
        }
        for code in [1, 9, 200, u32::MAX] {
            assert_eq!(from_code(code), Failure::Unknown);
        }
    }

    #[test]
    fn viec_la_thi_khong_lam() {
        assert_eq!(run_command(None), code(Failure::Unknown));
        assert_eq!(run_command(Some("xoa-het")), code(Failure::Unknown));
    }
}
