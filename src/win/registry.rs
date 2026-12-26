//! Đọc registry. Không có hàm ghi hay xoá.

use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_DWORD, REG_ROUTINE_FLAGS, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegCloseKey, RegEnumValueW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::model::tweak::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Bits64,
    Bits32,
}

/// Đọc đúng nguyên một giá trị số hoặc chữ. `Ok(None)` là không có; kiểu khác thì báo lỗi.
pub fn lookup(hive: Hive, path: &str, name: &str) -> Result<Option<Value>, WIN32_ERROR> {
    let root = match hive {
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::CurrentUser => HKEY_CURRENT_USER,
    };
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let mut kind = REG_VALUE_TYPE::default();
    let mut buffer = vec![0u16; 1024];
    let mut size = size_of_val(&buffer[..]) as u32;
    // SAFETY: `size` là số byte của `buffer`; các chuỗi sống tới hết câu lệnh.
    let status = unsafe {
        RegGetValueW(
            root,
            &path,
            &name,
            RRF_RT_REG_DWORD | RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            Some(&mut kind),
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    match status {
        ERROR_SUCCESS if kind == REG_DWORD => Ok(Some(Value::Number(
            u32::from(buffer[0]) | u32::from(buffer[1]) << 16,
        ))),
        ERROR_SUCCESS => {
            let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(0);
            Ok(Some(Value::Text(String::from_utf16_lossy(&buffer[..end]))))
        }
        ERROR_FILE_NOT_FOUND => Ok(None),
        status => Err(status),
    }
}

/// Khoá đang mở, tự đóng khi hết dùng.
pub struct Key(HKEY);

impl Key {
    pub fn open(hive: Hive, path: &str, view: View) -> Option<Self> {
        let root = match hive {
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
            Hive::CurrentUser => HKEY_CURRENT_USER,
        };
        let view = match view {
            View::Bits64 => KEY_WOW64_64KEY,
            View::Bits32 => KEY_WOW64_32KEY,
        };
        let mut key = HKEY::default();
        // SAFETY: `root` là khoá có sẵn của Windows; `key` là biến cục bộ hợp lệ.
        let status =
            unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ | view, &mut key) };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    pub fn value_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        // Tên giá trị dài tối đa 16.383 ký tự, cộng ký tự kết thúc.
        let mut buffer = vec![0u16; 16384];
        for index in 0.. {
            let mut length = buffer.len() as u32;
            // SAFETY: `length` khai báo đúng số ký tự mà `buffer` chứa được.
            let status = unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buffer[..length as usize]));
        }
        names
    }

    pub fn number(&self, name: &str) -> Option<u32> {
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: vùng nhận là một u32 và `size` khai báo đúng 4 byte.
        let status = unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                &HSTRING::from(name),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut value).cast()),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS).then_some(value)
    }

    /// Chuỗi đã bỏ khoảng trắng hai đầu; tên rỗng là giá trị mặc định của khoá; chuỗi rỗng coi như không có.
    pub fn text(&self, name: &str) -> Option<String> {
        let name = HSTRING::from(name);
        // Đa số chuỗi ngắn, nên một lần gọi là đủ; dài hơn mới hỏi lại.
        let mut short = [0u16; 260];
        let mut size = size_of_val(&short) as u32;
        match self.read(&name, RRF_RT_REG_SZ, Some(&mut short), &mut size) {
            ERROR_SUCCESS => return clean(&short),
            ERROR_MORE_DATA => {}
            _ => return None,
        }
        // Dư một ký tự để không có vùng đệm rỗng.
        let mut buffer = vec![0u16; size as usize / 2 + 1];
        size = (buffer.len() * 2) as u32;
        if self.read(&name, RRF_RT_REG_SZ, Some(&mut buffer), &mut size) != ERROR_SUCCESS {
            return None;
        }
        clean(&buffer)
    }

    /// Byte đầu của một giá trị nhị phân.
    pub fn first_byte(&self, name: &str) -> Option<u8> {
        let mut buffer = vec![0u16; 64];
        let mut size = (buffer.len() * 2) as u32;
        let name = HSTRING::from(name);
        let status = self.read(&name, RRF_RT_REG_BINARY, Some(&mut buffer), &mut size);
        (status == ERROR_SUCCESS && size > 0).then(|| buffer[0].to_le_bytes()[0])
    }

    fn read(
        &self,
        name: &HSTRING,
        kind: REG_ROUTINE_FLAGS,
        buffer: Option<&mut [u16]>,
        size: &mut u32,
    ) -> WIN32_ERROR {
        // SAFETY: `size` là số byte của `buffer`; khi không có `buffer`, Windows chỉ ghi `size`.
        unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                name,
                kind,
                None,
                buffer.map(|buffer| buffer.as_mut_ptr().cast()),
                Some(size),
            )
        }
    }
}

/// Phần trước ký tự kết thúc, bỏ khoảng trắng hai đầu. `None` nếu không còn gì.
fn clean(buffer: &[u16]) -> Option<String> {
    let end = buffer.iter().position(|unit| *unit == 0)?;
    let text = String::from_utf16_lossy(&buffer[..end]);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: handle do chính `Key` mở và chỉ đóng một lần.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}
