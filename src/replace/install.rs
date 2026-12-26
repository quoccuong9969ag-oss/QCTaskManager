//! Cài app vào Program Files, đăng ký để gỡ được trong Settings, và gỡ.

use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_ProgramFiles, IShellLinkW, ShellLink,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result as WindowsResult};

use super::{Failure, SELF_CHECK, UNINSTALL};
use crate::act::registry;
use crate::win::com::Com;
use crate::win::registry::{Hive, Key, View};
use crate::win::{file_info, link};

/// Khoá để Settings của Windows hiện app và gỡ được:
/// <https://learn.microsoft.com/windows/win32/msi/uninstall-registry-key>
const REGISTRY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\QCTaskManager";
const TEXTS: [&str; 6] = [
    "DisplayVersion",
    "Publisher",
    "DisplayIcon",
    "InstallLocation",
    "UninstallString",
    "DisplayName",
];
const NUMBERS: [&str; 3] = ["EstimatedSize", "NoModify", "NoRepair"];

const EXE: &str = "QCTaskManager.exe";
/// Bản mới chép vào đây và phải tự kiểm tra đạt mới được đổi tên thành `EXE`.
const NEW: &str = "QCTaskManager-moi.exe";
/// Bản cũ còn đang chạy nên chưa xoá được.
const OLD_PREFIX: &str = "QCTaskManager-cu-";
const RESCUE: &str = "Khoi-phuc-Task-Manager.bat";
const RESCUE_TEXT: &str = include_str!("../../data/Khoi-phuc-Task-Manager.bat");

/// Chỉ người quản trị ghi được vào Program Files, nên không ai tráo được bản mà Windows chạy.
pub fn folder() -> Option<PathBuf> {
    Some(Path::new(&link::known_folder(&FOLDERID_ProgramFiles)?).join("QCTaskManager"))
}

pub fn exe() -> Option<PathBuf> {
    Some(folder()?.join(EXE))
}

/// Trong Start Menu của mọi tài khoản.
fn shortcut() -> Option<PathBuf> {
    Some(Path::new(&link::known_folder(&FOLDERID_CommonPrograms)?).join("QCTaskManager.lnk"))
}

pub fn is_installed() -> bool {
    Key::open(Hive::LocalMachine, REGISTRY, View::Bits64).is_some()
        && exe().is_some_and(|exe| exe.exists())
}

/// Bản đang chạy khác và không cũ hơn bản đã cài.
pub fn is_outdated() -> bool {
    let compare = || {
        let (installed, own) = (exe()?, std::env::current_exe().ok()?);
        let version = |path: &Path| file_info::version(&path.to_string_lossy());
        let is_same = fs::read(&installed).ok()? == fs::read(&own).ok()?;
        Some(version(&own)? >= version(&installed)? && !is_same)
    };
    compare().unwrap_or(false)
}

/// Đặt bản đang chạy vào Program Files và đăng ký với Windows. Chạy lại thì cập nhật.
pub fn place() -> Result<PathBuf, Failure> {
    let folder = folder().ok_or(Failure::NotCopied)?;
    let target = folder.join(EXE);
    let own = std::env::current_exe().map_err(|_| Failure::NotCopied)?;
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    if lower(&own) != lower(&target) {
        let version = |path: &Path| file_info::version(&path.to_string_lossy());
        if version(&target) > version(&own) {
            return Err(Failure::Newer);
        }
        copy(&own, &folder)?;
    }
    fs::write(folder.join(RESCUE), RESCUE_TEXT).map_err(|_| Failure::NotCopied)?;
    let _com = Com::start();
    create_shortcut(&target)
        .and_then(|()| register(&target))
        .map_err(|_| Failure::NotSaved)?;
    Ok(target)
}

fn copy(own: &Path, folder: &Path) -> Result<(), Failure> {
    let failed = |_: io::Error| Failure::NotCopied;
    fs::create_dir_all(folder).map_err(failed)?;
    let info = fs::symlink_metadata(folder).map_err(failed)?;
    if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(Failure::NotCopied); // Thư mục là liên kết tới nơi khác.
    }
    let (new, target) = (folder.join(NEW), folder.join(EXE));
    fs::copy(own, &new).map_err(failed)?;
    let is_same = fs::read(&new).map_err(failed)? == fs::read(own).map_err(failed)?;
    let check = || Command::new(&new).arg(SELF_CHECK).status();
    if !is_same || !check().is_ok_and(|status| status.success()) {
        let _ = fs::remove_file(&new);
        return Err(Failure::NotWorking);
    }
    // Bản cũ có thể đang chạy: không ghi đè được nhưng đổi tên được.
    let old = move_away(&target).map_err(failed)?;
    if fs::rename(&new, &target).is_err() {
        if let Some(old) = old {
            let _ = fs::rename(old, &target);
        }
        let _ = fs::remove_file(&new);
        return Err(Failure::NotCopied);
    }
    if let Some(old) = old {
        remove_now_or_later(&old);
    }
    Ok(())
}

/// Tên chưa từng dùng.
pub fn unique(prefix: &str) -> String {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    format!("{prefix}{}", time.unwrap_or_default().as_millis())
}

/// Đổi tên bản đã cài để lấy chỗ. `None` khi chưa có bản nào.
fn move_away(target: &Path) -> io::Result<Option<PathBuf>> {
    let old = target.with_file_name(format!("{}.exe", unique(OLD_PREFIX)));
    match fs::rename(target, &old) {
        Ok(()) => Ok(Some(old)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// File đang chạy thì Windows xoá ở lần khởi động sau. Tên file không bao giờ được dùng lại, nên cài lại
/// trước lúc đó cũng không bị xoá nhầm.
fn remove_now_or_later(path: &Path) {
    if fs::remove_file(path).is_err() {
        later(path);
    }
}

/// Nhờ Windows xoá ở lần khởi động sau.
pub fn later(path: &Path) {
    // SAFETY: chuỗi sống tới hết câu lệnh; đích rỗng nghĩa là xoá.
    let _ = unsafe {
        MoveFileExW(
            &HSTRING::from(path),
            PCWSTR::null(),
            MOVEFILE_DELAY_UNTIL_REBOOT,
        )
    };
}

fn create_shortcut(exe: &Path) -> WindowsResult<()> {
    let path = shortcut().ok_or_else(windows::core::Error::empty)?;
    // SAFETY: COM đã bật trên luồng này; các chuỗi sống tới hết câu lệnh.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe))?;
        link.SetDescription(&HSTRING::from("Xem và đóng app đang chạy"))?;
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(path.as_path()), true)
    }
}

fn register(exe: &Path) -> WindowsResult<()> {
    let folder = exe.parent().unwrap_or(exe).display().to_string();
    let size = fs::metadata(exe).map_or(0, |info| info.len().div_ceil(1024)) as u32;
    let exe = exe.display();
    for (name, number) in NUMBERS.into_iter().zip([size, 1, 1]) {
        registry::write_number(Hive::LocalMachine, REGISTRY, name, number)?;
    }
    // Tên app ghi sau cùng: thiếu tên thì Windows không hiện app, nên không có mục dở dang.
    let texts = [
        env!("CARGO_PKG_VERSION").to_owned(),
        env!("CARGO_PKG_AUTHORS").to_owned(),
        format!("{exe},0"),
        folder,
        format!("\"{exe}\" {UNINSTALL}"),
        "QCTaskManager".to_owned(),
    ];
    for (name, text) in TEXTS.into_iter().zip(texts) {
        registry::write_text(Hive::LocalMachine, REGISTRY, name, &text)?;
    }
    Ok(())
}

/// Chỉ xoá những gì app đã tạo. Phải bỏ chuyển hướng trước khi gọi.
pub fn remove() -> Result<(), Failure> {
    let folder = folder().ok_or(Failure::NotRemoved)?;
    let is_gone = |result: io::Result<()>| match result {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    };
    let mut is_done = shortcut().is_some_and(|path| is_gone(fs::remove_file(path)));
    match move_away(&folder.join(EXE)) {
        Ok(Some(old)) => remove_now_or_later(&old),
        Ok(None) => {}
        Err(_) => is_done = false,
    }
    is_done &= is_gone(fs::remove_file(folder.join(RESCUE)));
    // Các bản cũ từ những lần cập nhật khi app đang chạy.
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(OLD_PREFIX) {
            remove_now_or_later(&entry.path());
        }
    }
    // Thư mục chỉ xoá được khi trống. Còn bản cũ đang chạy thì để Windows xoá sau nó.
    if folder.exists() && fs::remove_dir(&folder).is_err() {
        later(&folder);
    }
    for name in TEXTS.iter().rev().chain(&NUMBERS) {
        is_done &= registry::remove_value(Hive::LocalMachine, REGISTRY, name).is_ok();
    }
    is_done &= registry::remove_empty_key(Hive::LocalMachine, REGISTRY).is_ok();
    match is_done {
        true => Ok(()),
        false => Err(Failure::NotRemoved),
    }
}
