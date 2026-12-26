//! Đọc tên app ghi trong file exe.

use std::ffi::c_void;

use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::core::HSTRING;

/// Ai cũng ghi được tên này vào file của mình, nên chỉ dùng để hiển thị.
pub fn description(exe: &str) -> Option<String> {
    field(&read(exe)?, "FileDescription")
}

/// Tên app và tên hãng, cũng chỉ để hiển thị.
pub fn description_and_company(exe: &str) -> (Option<String>, Option<String>) {
    match read(exe) {
        Some(block) => (
            field(&block, "FileDescription"),
            field(&block, "CompanyName"),
        ),
        None => (None, None),
    }
}

/// Số phiên bản ghi trong file, như `0.8.0`.
pub fn version(exe: &str) -> Option<[u32; 3]> {
    let text = field(&read(exe)?, "FileVersion")?;
    let mut parts = text.split('.').map(|part| part.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// Một mục ở bảng ngôn ngữ đầu tiên.
fn field(block: &[u64], field: &str) -> Option<String> {
    let query = |name: &str| query(block, name);
    // SAFETY: các con trỏ trỏ vào `block` và chỉ được đọc trong độ dài Windows trả về.
    unsafe {
        let (table, length) = query(r"\VarFileInfo\Translation")?;
        if length < 4 {
            return None;
        }
        let table = table.cast::<u16>();
        let (language, page) = (table.read_unaligned(), table.add(1).read_unaligned());
        let name = format!(r"\StringFileInfo\{language:04x}{page:04x}\{field}");
        let (text, length) = query(&name)?;
        let text = std::slice::from_raw_parts(text.cast::<u16>(), length);
        let text = String::from_utf16_lossy(text);
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_owned())
    }
}

/// Khối thông tin phiên bản. Mảng u64 để bảo đảm căn lề.
fn read(exe: &str) -> Option<Vec<u64>> {
    let path = HSTRING::from(exe);
    // SAFETY: vùng nhớ đủ kích thước Windows báo.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u64; size as usize / 8 + 1];
        GetFileVersionInfoW(&path, None, size, block.as_mut_ptr().cast()).ok()?;
        Some(block)
    }
}

/// Con trỏ vào `block` và độ dài mà Windows báo.
fn query(block: &[u64], name: &str) -> Option<(*const c_void, usize)> {
    let (mut found, mut length) = (std::ptr::null_mut::<c_void>(), 0u32);
    let data = block.as_ptr().cast::<c_void>();
    // SAFETY: `block` do `GetFileVersionInfoW` ghi; các biến nhận kết quả là biến cục bộ.
    let is_found =
        unsafe { VerQueryValueW(data, &HSTRING::from(name), &mut found, &mut length) }.as_bool();
    (is_found && !found.is_null() && length > 0).then_some((found.cast_const(), length as usize))
}

#[cfg(test)]
mod tests {
    use super::description;

    #[test]
    fn doc_ten_app() {
        let folder = crate::win::windows_folder().unwrap();
        assert!(description(&format!(r"{folder}\explorer.exe")).is_some());
        assert_eq!(description(r"C:\Khong co.exe"), None);
        let (_, company) = super::description_and_company(&format!(r"{folder}\explorer.exe"));
        assert!(company.unwrap().contains("Microsoft"));
    }
}
