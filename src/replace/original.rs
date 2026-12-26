//! Thay hẳn file `taskmgr.exe` của Windows (lớp 2, mục B8a của PLAN.md) và lấy lại bằng `sfc`.
//!
//! Chỉ động tới hai file dưới đây. Không đổi chủ hay quyền của file gốc: file đó và bản trong kho
//! `WinSxS` là một (hard link), nên đổi quyền ở đây là đổi cả trong kho. App dùng quyền "Restore files"
//! của người quản trị để đổi tên và xoá:
//! <https://learn.microsoft.com/windows/win32/secauthz/privilege-constants>

use std::fs;
use std::mem::offset_of;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Foundation::{GetLastError, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_RESTORE_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_INFO_BY_HANDLE_CLASS, FILE_RENAME_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileDispositionInfo, FileRenameInfo, FindClose, FindFirstFileNameW,
    FindNextFileNameW, OPEN_EXISTING, SetFileInformationByHandle,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{Error, HSTRING, PWSTR, Result as WindowsResult};

use super::{Failure, SELF_CHECK, install};
use crate::act::registry;
use crate::win::handle::Handle;
use crate::win::registry::{Hive, Key, View};
use crate::win::{self, file_info};

/// Nhớ rằng người dùng đã muốn thay file, để báo khi Windows đưa bản gốc trở lại.
const MEMORY: &str = r"SOFTWARE\QCTaskManager";
const REPLACED: &str = "DaThayTaskManager";

const NEW: &str = "taskmgr.exe.qctm-moi";
/// File vừa bị thay, chờ xoá.
const OLD_PREFIX: &str = "taskmgr.exe.qctm-goc-";

/// Bản 64-bit và bản 32-bit, nếu máy có.
fn files() -> Vec<PathBuf> {
    let Some(windows) = win::windows_folder() else {
        return Vec::new();
    };
    ["System32", "SysWOW64"]
        .iter()
        .map(|folder| Path::new(&windows).join(folder).join("taskmgr.exe"))
        .filter(|file| file.exists())
        .collect()
}

/// File ở đó là app này, không phải của Windows.
fn is_own(file: &Path) -> bool {
    file_info::description(&file.to_string_lossy()).as_deref() == Some("QCTaskManager")
}

pub fn is_replaced() -> bool {
    files().iter().any(|file| is_own(file))
}

/// Đã từng thay, nhưng Windows (thường là một bản cập nhật) đã đưa bản gốc trở lại.
pub fn has_returned() -> bool {
    let is_wanted = Key::open(Hive::LocalMachine, MEMORY, View::Bits64)
        .is_some_and(|key| key.number(REPLACED) == Some(1));
    is_wanted && files().iter().any(|file| !is_own(file))
}

/// Kho của Windows còn bản gốc để `sfc` lấy lại được. Bản đã thay thì không cần xét.
pub fn has_store() -> bool {
    files()
        .iter()
        .filter(|file| !is_own(file))
        .all(|file| links(file).iter().any(|link| is_in_store(link)))
}

fn is_in_store(link: &str) -> bool {
    link.to_lowercase().starts_with(r"\windows\winsxs\")
}

/// Mọi tên của cùng một file trên ổ đĩa, không kèm tên ổ.
fn links(file: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    // SAFETY: `length` luôn là số ký tự `buffer` chứa được trước mỗi lần gọi; handle đóng đúng một lần.
    unsafe {
        let name = HSTRING::from(file);
        let Ok(search) = FindFirstFileNameW(&name, 0, &mut length, PWSTR(buffer.as_mut_ptr()))
        else {
            return found;
        };
        loop {
            let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(0);
            found.push(String::from_utf16_lossy(&buffer[..end]));
            length = buffer.len() as u32;
            if FindNextFileNameW(search, &mut length, PWSTR(buffer.as_mut_ptr())).is_err() {
                break;
            }
        }
        let _ = FindClose(search);
    }
    found
}

/// Đặt app vào chỗ của Task Manager. Phải bỏ chuyển hướng trước, để bước thử gọi đúng file vừa đặt.
pub fn replace(exe: &Path) -> Result<(), Failure> {
    enable_restore().map_err(|_| Failure::NotReplaced)?;
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut result = Ok(());
    for file in files() {
        match swap(exe, &file) {
            Ok(old) => done.push((file, old)),
            Err(_) => {
                result = Err(Failure::NotReplaced);
                break;
            }
        }
    }
    let is_working = || {
        done.iter().all(|(file, _)| {
            let run = Command::new(file).arg(SELF_CHECK).status();
            run.is_ok_and(|status| status.success())
        })
    };
    if result.is_ok() && (done.is_empty() || !is_working()) {
        result = Err(Failure::NotReplaced);
    }
    if result.is_err() {
        for (file, old) in done.iter().rev() {
            let _ = remove(file);
            let _ = rename(old, file);
        }
        return result;
    }
    // Từ đây app đã chạy được ở chỗ mới. Bản gốc còn trong kho của Windows.
    for (_, old) in done {
        if remove(&old).is_err() {
            install::later(&old);
        }
    }
    registry::write_number(Hive::LocalMachine, MEMORY, REPLACED, 1).map_err(|_| Failure::NotSaved)
}

/// Đổi tên file đang ở đó rồi đặt app vào. Trả về tên mới của file cũ. Lỗi thì trả lại như trước.
fn swap(exe: &Path, file: &Path) -> WindowsResult<PathBuf> {
    let new = file.with_file_name(NEW);
    let old = file.with_file_name(install::unique(OLD_PREFIX));
    // File mới nhận quyền của thư mục: chỉ người quản trị và Windows ghi được.
    fs::copy(exe, &new)?;
    if fs::read(&new)? != fs::read(exe)? {
        let _ = fs::remove_file(&new);
        return Err(Error::empty());
    }
    let moved = rename(file, &old).and_then(|()| {
        rename(&new, file).inspect_err(|_| {
            let _ = rename(&old, file);
        })
    });
    if moved.is_err() {
        let _ = fs::remove_file(&new);
    }
    moved.map(|()| old)
}

/// Nhờ Windows lấy lại bản gốc từ kho, rồi kiểm tra đúng là bản trong kho.
pub fn restore() -> Result<(), Failure> {
    let _ = registry::remove_value(Hive::LocalMachine, MEMORY, REPLACED);
    let _ = registry::remove_empty_key(Hive::LocalMachine, MEMORY);
    let windows = win::windows_folder().ok_or(Failure::NotRestored)?;
    let sfc = Path::new(&windows).join(r"System32\sfc.exe");
    enable_restore().map_err(|_| Failure::NotRestored)?;
    for file in files().iter().filter(|file| is_own(file)) {
        // Đổi tên trước, vì `sfc` không thay được file đang chạy.
        let own = file.with_file_name(install::unique(OLD_PREFIX));
        rename(file, &own).map_err(|_| Failure::NotRestored)?;
        let argument = format!("/scanfile={}", file.display());
        let _ = Command::new(&sfc).arg(argument).status();
        let is_back = !is_own(file) && links(file).iter().any(|link| is_in_store(link));
        if !is_back {
            // Thà còn app này còn hơn không có Task Manager nào.
            let _ = rename(&own, file);
            return Err(Failure::NotRestored);
        }
        if remove(&own).is_err() {
            install::later(&own);
        }
    }
    Ok(())
}

/// Bật quyền "Restore files" mà người quản trị có sẵn, chỉ cho tiến trình này.
fn enable_restore() -> WindowsResult<()> {
    let mut token = HANDLE::default();
    let mut id = LUID::default();
    // SAFETY: các biến là biến cục bộ; `privileges` khai báo đúng một quyền.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token)?;
        let token = Handle::new(token);
        LookupPrivilegeValueW(None, SE_RESTORE_NAME, &mut id)?;
        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: id,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        AdjustTokenPrivileges(token.get(), false, Some(&privileges), 0, None, None)?;
        // Hàm trên báo thành công cả khi không bật được; lý do nằm ở GetLastError.
        GetLastError().ok()
    }
}

fn rename(from: &Path, to: &Path) -> WindowsResult<()> {
    let name: Vec<u16> = HSTRING::from(to).to_vec();
    let start = offset_of!(FILE_RENAME_INFO, FileName);
    let size = start + (name.len() + 1) * 2;
    // Mảng u64 để căn lề đúng cho cấu trúc; phần còn lại là 0: không ghi đè, không có thư mục gốc.
    let mut buffer = vec![0u64; size.div_ceil(8)];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: `buffer` đủ chỗ cho phần đầu của cấu trúc, tên và ký tự kết thúc.
    unsafe {
        (*info).FileNameLength = (name.len() * 2) as u32;
        let place = (&raw mut (*info).FileName).cast::<u16>();
        place.copy_from_nonoverlapping(name.as_ptr(), name.len());
        change(from, FileRenameInfo, info.cast(), size)
    }
}

fn remove(file: &Path) -> WindowsResult<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    // SAFETY: `info` là biến cục bộ, truyền kèm đúng kích thước.
    unsafe {
        change(
            file,
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of_val(&info),
        )
    }
}

/// # Safety
/// `data` phải trỏ tới cấu trúc đúng loại `kind`, dài `size` byte.
unsafe fn change(
    file: &Path,
    kind: FILE_INFO_BY_HANDLE_CLASS,
    data: *const std::ffi::c_void,
    size: usize,
) -> WindowsResult<()> {
    let name = HSTRING::from(file);
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: chuỗi sống tới hết câu lệnh; `data` theo điều kiện của hàm này.
    unsafe {
        let handle = CreateFileW(
            &name,
            DELETE.0,
            share,
            None,
            OPEN_EXISTING,
            // Có cờ này thì Windows mới xét quyền "Restore files".
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?;
        let handle = Handle::new(handle);
        SetFileInformationByHandle(handle.get(), kind, data, size as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_manager_goc_con_trong_kho() {
        assert!(!files().is_empty());
        assert!(!is_replaced());
        assert!(has_store());
        assert!(!has_returned());
        assert!(is_in_store(r"\Windows\WinSxS\amd64_x\Taskmgr.exe"));
        assert!(!is_in_store(r"\Users\x\WinSxS\Taskmgr.exe"));
    }

    #[test]
    fn doi_ten_va_xoa_file_cua_bai_thu() {
        let folder = std::env::temp_dir();
        let from = folder.join(format!("qctm đổi tên {}.txt", std::process::id()));
        let to = from.with_extension("moi");
        fs::write(&from, "a").unwrap();
        rename(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(fs::read(&to).unwrap(), b"a");
        // Không ghi đè file đã có.
        fs::write(&from, "b").unwrap();
        assert!(rename(&from, &to).is_err());
        remove(&from).unwrap();
        remove(&to).unwrap();
        assert!(!from.exists() && !to.exists());
        assert!(remove(&to).is_err());
    }
}
