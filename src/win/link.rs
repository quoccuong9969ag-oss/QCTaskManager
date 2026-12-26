//! Đích của lối tắt và vị trí các thư mục đặc biệt. Chỉ đọc.

use std::path::Path;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath, SLGP_RAWPATH, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};

/// `id` là một FOLDERID của Windows.
pub fn known_folder(id: &GUID) -> Option<String> {
    // SAFETY: `id` hợp lệ; chuỗi trả về được đọc xong mới giải phóng, đúng một lần.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        path
    }
}

/// Đích đúng như lối tắt ghi, không tìm lại file đã mất. Cần `Com::start` trước trên cùng luồng.
pub fn target(path: &Path) -> Option<String> {
    let mut buffer = [0u16; 1024];
    // SAFETY: COM đã bật trên luồng này; độ dài vùng nhớ được truyền kèm trong lát cắt.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(path), STGM_READ)
            .ok()?;
        link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
    }
    let end = buffer.iter().position(|unit| *unit == 0)?;
    (end > 0).then(|| String::from_utf16_lossy(&buffer[..end]))
}
