//! Ngắt kết nối và đăng xuất một người dùng.

use windows::Win32::System::RemoteDesktop::{WTSDisconnectSession, WTSLogoffSession};

use crate::read::session::{self, Session};

/// Windows dùng lại số phiên, nên phải chắc phiên này vẫn của đúng người đã chọn.
fn check(target: &Session) -> Result<(), String> {
    match session::user(target.id) {
        Some(user) if user == target.user => Ok(()),
        _ => Err(format!("{} đã đăng xuất.", target.user)),
    }
}

/// App của người đó vẫn chạy.
pub fn disconnect(target: &Session) -> Result<(), String> {
    check(target)?;
    // SAFETY: lệnh chỉ nhận số phiên.
    unsafe { WTSDisconnectSession(None, target.id, false) }
        .map_err(|error| format!("Windows không ngắt kết nối được: {}", error.message()))
}

/// Mọi app của người đó bị đóng, file chưa lưu sẽ mất.
pub fn log_off(target: &Session) -> Result<(), String> {
    check(target)?;
    // SAFETY: lệnh chỉ nhận số phiên.
    unsafe { WTSLogoffSession(None, target.id, false) }
        .map_err(|error| format!("Windows không đăng xuất được: {}", error.message()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phien_khong_con_thi_khong_lam() {
        // Phiên có thật thì tên không khớp, phiên không có thì không đọc được tên.
        for id in [session::own().unwrap(), 65_000] {
            let target = Session {
                id,
                user: "khong co nguoi nay".to_owned(),
                is_active: true,
            };
            assert!(disconnect(&target).is_err() && log_off(&target).is_err());
        }
    }
}
