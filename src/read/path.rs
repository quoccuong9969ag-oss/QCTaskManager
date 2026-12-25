//! Đường dẫn exe của một tiến trình, kể cả tiến trình hệ thống khi app không có quyền quản trị.

use std::ffi::c_void;
use std::sync::Arc;

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS};
use windows::Win32::Foundation::{HANDLE, UNICODE_STRING};
use windows::Win32::Storage::FileSystem::{GetLogicalDrives, QueryDosDeviceW};
use windows::Win32::System::Threading::{PROCESS_NAME_WIN32, QueryFullProcessImageNameW};
use windows::core::{HSTRING, PWSTR};

use super::service;
use crate::model::{drive_path, service_exe};
use crate::win::handle::Handle;

/// Độ dài lớn nhất của một đường dẫn Windows.
const MAX_PATH_LENGTH: usize = 32_768;

/// `SystemProcessIdInformation`. Không có trong tài liệu Microsoft; bài thử đối chiếu kết quả với
/// `QueryFullProcessImageNameW`.
const BY_PID: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(88);

#[repr(C)]
struct ByPid {
    pid: HANDLE,
    name: UNICODE_STRING,
}

/// Cách đã tìm ra đường dẫn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Process,
    Service,
    System,
}

pub type Found = Option<(Arc<str>, Source)>;

/// Tìm đường dẫn. Mỗi lần tìm tốn thời gian nên bên gọi phải nhớ kết quả.
pub struct Finder {
    drives: Vec<(String, String)>,
    windows: String,
}

impl Finder {
    pub fn new() -> Self {
        Self {
            drives: drives(),
            windows: crate::win::windows_folder().unwrap_or_else(|| r"C:\Windows".to_owned()),
        }
    }

    /// File có nằm trong thư mục Windows không.
    pub fn is_in_windows(&self, path: &str) -> bool {
        let folder = self.windows.len();
        path.get(..folder)
            .is_some_and(|start| start.eq_ignore_ascii_case(&self.windows))
            && path[folder..].starts_with('\\')
    }

    /// `service` là tên một dịch vụ chạy trong tiến trình này.
    pub fn find(&self, pid: u32, service: Option<&str>) -> Found {
        let (path, source) = from_process(pid)
            .map(|path| (path, Source::Process))
            .or_else(|| {
                let command = service::command(service?).ok()?;
                Some((service_exe(&command, &self.windows)?, Source::Service))
            })
            .or_else(|| Some((from_system(pid, &self.drives)?, Source::System)))?;
        Some((path.into(), source))
    }
}

fn from_process(pid: u32) -> Option<String> {
    let process = Handle::of_process(pid).ok()?;
    let mut buffer = vec![0u16; MAX_PATH_LENGTH];
    let mut length = buffer.len() as u32;
    let target = PWSTR(buffer.as_mut_ptr());
    // SAFETY: vùng nhớ còn sống và dài đúng `length` ký tự.
    unsafe {
        QueryFullProcessImageNameW(process.get(), PROCESS_NAME_WIN32, target, &mut length).ok()?;
    }
    let path = buffer.get(..length as usize)?;
    (!path.is_empty()).then(|| String::from_utf16_lossy(path))
}

fn from_system(pid: u32, drives: &[(String, String)]) -> Option<String> {
    let mut buffer = vec![0u16; MAX_PATH_LENGTH - 1];
    let mut query = ByPid {
        pid: HANDLE(pid as usize as *mut c_void),
        name: UNICODE_STRING {
            Length: 0,
            MaximumLength: (buffer.len() * 2) as u16,
            Buffer: PWSTR(buffer.as_mut_ptr()),
        },
    };
    // SAFETY: `query` có đúng cấu trúc Windows chờ và trỏ tới vùng nhớ còn sống, kèm kích thước.
    let status = unsafe {
        NtQuerySystemInformation(
            BY_PID,
            (&raw mut query).cast(),
            size_of::<ByPid>() as u32,
            std::ptr::null_mut(),
        )
    };
    status.ok().ok()?;
    let path = buffer.get(..usize::from(query.name.Length) / 2)?;
    drive_path(&String::from_utf16_lossy(path), drives)
}

/// Chữ ổ và tên thiết bị, như `C:` và `\Device\HarddiskVolume3`.
fn drives() -> Vec<(String, String)> {
    // SAFETY: hàm không nhận tham số.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|index| mask & (1 << index) != 0)
        .filter_map(|index| {
            let letter = format!("{}:", char::from(b'A' + index));
            let mut buffer = [0u16; 1024];
            // SAFETY: chuỗi và vùng nhớ còn sống trong lúc gọi.
            let length =
                unsafe { QueryDosDeviceW(&HSTRING::from(&letter), Some(&mut buffer)) } as usize;
            // Kết quả là danh sách chuỗi; chuỗi đầu là tên đang dùng.
            let device = buffer.get(..length)?.split(|&unit| unit == 0).next()?;
            Some((letter, String::from_utf16_lossy(device)))
        })
        .collect()
}

/// So hai cách trên các tiến trình đọc được bằng cách 1: số trùng nhau và số lệch.
pub fn compare(pids: impl Iterator<Item = u32>) -> (usize, usize) {
    let drives = drives();
    let (mut same, mut different) = (0, 0);
    for pid in pids {
        // Ổ mạng không có chữ ổ trong `drives`, nên chỉ tính khi cả hai cách đều có kết quả.
        if let Some((first, second)) = from_process(pid).zip(from_system(pid, &drives)) {
            if first.eq_ignore_ascii_case(&second) {
                same += 1;
            } else {
                different += 1;
            }
        }
    }
    (same, different)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::process::Reader;

    #[test]
    fn hai_cach_cho_cung_ket_qua() {
        let list = Reader::new().read().unwrap().processes;
        let (same, different) = compare(list.iter().map(|p| p.key.pid));
        assert!(same >= 10, "chỉ so được {same}");
        assert_eq!(different, 0);
    }

    #[test]
    fn duong_dan_cua_chinh_minh() {
        let list = Reader::new().read().unwrap().processes;
        let me = list
            .iter()
            .find(|p| p.key.pid == std::process::id())
            .unwrap();
        let (path, source) = Finder::new().find(me.key.pid, None).unwrap();
        assert_eq!(source, Source::Process);
        assert_eq!(
            path.to_lowercase(),
            std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .to_lowercase()
        );
    }
}
