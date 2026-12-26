//! Ghi một giá trị registry, tạo khoá nếu chưa có. Không có hàm xoá.

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_BINARY,
    REG_DWORD, REG_OPTION_NON_VOLATILE, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW,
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

fn write(hive: Hive, path: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    let root = match hive {
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::CurrentUser => HKEY_CURRENT_USER,
    };
    let mut key = HKEY::default();
    // SAFETY: các chuỗi và `data` sống tới hết câu lệnh; khoá được đóng đúng một lần.
    unsafe {
        RegCreateKeyExW(
            root,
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
