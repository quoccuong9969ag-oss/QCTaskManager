//! Tên tài khoản đang chạy một tiến trình.

use std::collections::HashMap;
use std::sync::Arc;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{
    GetLengthSid, GetTokenInformation, LookupAccountSidW, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Threading::OpenProcessToken;
use windows::core::{PCWSTR, PWSTR};

use crate::win::handle::Handle;

/// Nhớ tên theo mã tài khoản (SID), vì hỏi tên chậm hơn đọc mã nhiều lần.
#[derive(Default)]
pub struct Users(HashMap<Vec<u8>, Option<Arc<str>>>);

impl Users {
    /// `None` khi không đủ quyền hoặc tiến trình đã đóng.
    pub fn of(&mut self, pid: u32) -> Option<Arc<str>> {
        let process = Handle::of_process(pid).ok()?;
        let mut token = HANDLE::default();
        // SAFETY: handle tiến trình còn mở; `token` là biến cục bộ và được `Handle` đóng.
        let token = unsafe {
            OpenProcessToken(process.get(), TOKEN_QUERY, &mut token).ok()?;
            Handle::new(token)
        };
        // SID dài nhất là 68 byte, cộng phần đầu 16 byte. Mảng u64 để bảo đảm căn lề.
        let mut buffer = [0u64; 32];
        let mut length = 0;
        // SAFETY: vùng nhớ được truyền kèm đúng kích thước. Con trỏ SID mà Windows ghi vào trỏ tới
        // chính vùng nhớ này, còn sống tới hết khối.
        unsafe {
            GetTokenInformation(
                token.get(),
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                size_of_val(&buffer) as u32,
                &mut length,
            )
            .ok()?;
            let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let bytes = std::slice::from_raw_parts(sid.0.cast::<u8>(), GetLengthSid(sid) as usize);
            if let Some(known) = self.0.get(bytes) {
                return known.clone();
            }
            let (mut name, mut domain) = ([0u16; 257], [0u16; 257]);
            let (mut name_length, mut domain_length) = (name.len() as u32, domain.len() as u32);
            let found = LookupAccountSidW(
                PCWSTR::null(),
                sid,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_length,
                Some(PWSTR(domain.as_mut_ptr())),
                &mut domain_length,
                &mut SID_NAME_USE::default(),
            );
            let name = found
                .ok()
                .and_then(|()| name.get(..name_length as usize))
                .map(|name| String::from_utf16_lossy(name).into());
            self.0.insert(bytes.to_vec(), name.clone());
            name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Users;

    #[test]
    fn tai_khoan_cua_chinh_minh() {
        let name = Users::default().of(std::process::id()).unwrap();
        let expected = std::env::var("USERNAME").unwrap();
        assert!(name.eq_ignore_ascii_case(&expected));
        assert!(Users::default().of(0).is_none());
    }
}
