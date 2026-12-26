//! Ghi và xoá giá trị registry. Khoá chưa có thì được tạo.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY,
    REG_BINARY, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegSetValueExW,
};
use windows::core::{HSTRING, Result};

use crate::win::registry::Hive;

pub fn write_number(hive: Hive, path: &str, name: &str, value: u32) -> Result<()> {
    write(hive, path, name, REG_DWORD, &value.to_le_bytes())
}

pub fn write_binary(hive: Hive, path: &str, name: &str, data: &[u8]) -> Result<()> {
    write(hive, path, name, REG_BINARY, data)
}

pub fn write_text(hive: Hive, path: &str, name: &str, text: &str) -> Result<()> {
    let units = text.encode_utf16().chain([0]);
    let data: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
    write(hive, path, name, REG_SZ, &data)
}

/// Xoá một giá trị. Không có sẵn thì coi như xong.
pub fn remove_value(hive: Hive, path: &str, name: &str) -> Result<()> {
    let mut key = HKEY::default();
    // SAFETY: các chuỗi sống tới hết câu lệnh; khoá được đóng đúng một lần.
    let status = unsafe {
        let access = KEY_SET_VALUE | KEY_WOW64_64KEY;
        let opened = RegOpenKeyExW(root(hive), &HSTRING::from(path), None, access, &mut key);
        if opened.is_err() {
            opened
        } else {
            let status = RegDeleteValueW(key, &HSTRING::from(name));
            let _ = RegCloseKey(key);
            status
        }
    };
    found_or_done(status)
}

/// Xoá một khoá, chỉ khi trong đó không còn gì.
pub fn remove_empty_key(hive: Hive, path: &str) -> Result<()> {
    let name = HSTRING::from(path);
    let mut key = HKEY::default();
    let (mut keys, mut values) = (0, 0);
    // SAFETY: các biến nhận kết quả là biến cục bộ; khoá được đóng đúng một lần.
    let status = unsafe {
        let access = KEY_QUERY_VALUE | KEY_WOW64_64KEY;
        let mut status = RegOpenKeyExW(root(hive), &name, None, access, &mut key);
        if status.is_ok() {
            status = RegQueryInfoKeyW(
                key,
                None,
                None,
                None,
                Some(&mut keys),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            );
            let _ = RegCloseKey(key);
        }
        if status.is_ok() && keys == 0 && values == 0 {
            status = RegDeleteKeyExW(root(hive), &name, KEY_WOW64_64KEY.0, None);
        }
        status
    };
    found_or_done(status)
}

fn found_or_done(status: WIN32_ERROR) -> Result<()> {
    match status {
        ERROR_FILE_NOT_FOUND => Ok(()),
        status => status.ok(),
    }
}

fn root(hive: Hive) -> HKEY {
    match hive {
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::CurrentUser => HKEY_CURRENT_USER,
    }
}

fn write(hive: Hive, path: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    let mut key = HKEY::default();
    // SAFETY: các chuỗi và `data` sống tới hết câu lệnh; khoá được đóng đúng một lần.
    unsafe {
        RegCreateKeyExW(
            root(hive),
            &HSTRING::from(path),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let status = RegSetValueExW(key, &HSTRING::from(name), None, kind, Some(data));
        let _ = RegCloseKey(key);
        status.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::registry::{Key, View};

    #[test]
    fn ghi_doc_xoa() {
        // Khoá thử riêng, không đụng cài đặt thật.
        let path = format!(r"Software\QCTaskManager\Test\xoa-{}", std::process::id());
        let hive = Hive::CurrentUser;
        write_text(hive, &path, "Chữ", "\"C:\\a b.exe\"").unwrap();
        let open = || Key::open(hive, &path, View::Bits64);
        assert_eq!(open().unwrap().text("Chữ").unwrap(), "\"C:\\a b.exe\"");
        remove_empty_key(hive, &path).unwrap();
        assert!(open().is_some(), "còn giá trị thì phải giữ khoá");
        remove_value(hive, &path, "Chữ").unwrap();
        remove_value(hive, &path, "Chữ").unwrap();
        assert_eq!(open().unwrap().text("Chữ"), None);
        remove_empty_key(hive, &path).unwrap();
        assert!(open().is_none());
        remove_empty_key(hive, &path).unwrap();
        remove_value(hive, &path, "Chữ").unwrap();
    }
}
