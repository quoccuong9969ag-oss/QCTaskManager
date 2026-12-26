//! Mở chương trình khác.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use crate::model::rules;
use crate::win::handle::Handle;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Người dùng bấm Không ở câu hỏi quyền quản trị.
    Cancelled,
    /// Câu báo lỗi của Windows.
    Other(String),
}

/// Chạy một dòng lệnh người dùng gõ, như ô Run của Windows.
pub fn command(line: &str, as_admin: bool) -> Result<(), Failure> {
    let line = expand(line);
    let (program, arguments) = rules::split_command(&line, |path| Path::new(path).exists())
        .ok_or_else(|| Failure::Other("Bạn chưa nhập gì.".to_owned()))?;
    open(&program, &arguments, as_admin)
}

/// Có thể chờ câu hỏi quyền quản trị nên không được gọi trên luồng giao diện.
pub fn open(program: &str, arguments: &str, as_admin: bool) -> Result<(), Failure> {
    execute(program, arguments, as_admin, Default::default()).map(|_| ())
}

/// Chạy với quyền quản trị rồi chờ xong. Trả về mã thoát.
pub fn wait_as_admin(program: &str, arguments: &str) -> Result<u32, Failure> {
    let process = execute(program, arguments, true, SEE_MASK_NOCLOSEPROCESS)?;
    let mut code = u32::MAX;
    if !process.is_invalid() {
        let process = Handle::new(process);
        // SAFETY: handle còn mở; `code` là biến cục bộ.
        unsafe {
            WaitForSingleObject(process.get(), INFINITE);
            let _ = GetExitCodeProcess(process.get(), &mut code);
        }
    }
    Ok(code)
}

/// Handle của chương trình, chỉ có khi `extra` gồm SEE_MASK_NOCLOSEPROCESS.
fn execute(program: &str, arguments: &str, as_admin: bool, extra: u32) -> Result<HANDLE, Failure> {
    let (file, parameters) = (HSTRING::from(program), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Luồng này không có vòng lặp thông điệp nên phải chờ việc mở xong hẳn.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | extra,
        lpVerb: if as_admin {
            w!("runas")
        } else {
            PCWSTR::null()
        },
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: các chuỗi sống tới hết khối; COM được đóng đúng một lần nếu đã mở được.
    let result = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = ShellExecuteExW(&mut info);
        if com.is_ok() {
            CoUninitialize();
        }
        result
    };
    result.map(|()| info.hProcess).map_err(|error| {
        match error.code() == ERROR_CANCELLED.to_hresult() {
            true => Failure::Cancelled,
            false => Failure::Other(error.message()),
        }
    })
}

/// Thay `%TEMP%`, `%APPDATA%`... bằng giá trị thật. Không thay được thì giữ nguyên.
fn expand(line: &str) -> String {
    let source = HSTRING::from(line);
    let mut buffer = vec![0u16; 32768];
    // SAFETY: chuỗi nguồn và vùng nhớ còn sống trong lúc gọi.
    let length = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut buffer)) } as usize;
    match length
        .checked_sub(1)
        .and_then(|length| buffer.get(..length))
    {
        Some(text) => String::from_utf16_lossy(text),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chay_lenh_va_bao_loi() {
        let file = std::env::temp_dir().join(format!("qctm chay {}.txt", std::process::id()));
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        command(&format!("cmd /c echo a>\"%TEMP%\\{name}\""), false).unwrap();
        let started = std::time::Instant::now();
        while !file.exists() {
            assert!(started.elapsed().as_secs() < 20, "lệnh không chạy");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = std::fs::remove_file(&file);
        assert!(matches!(
            command("khong-co-chuong-trinh-nay-qctm", false),
            Err(Failure::Other(_))
        ));
        assert!(matches!(command("  ", false), Err(Failure::Other(_))));
    }
}
