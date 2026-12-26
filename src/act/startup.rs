//! Bật và tắt app khởi động theo đúng cách của Task Manager. Không xoá mục nào.

use std::time::{SystemTime, UNIX_EPOCH};

use super::registry;
use crate::read::startup::{APPROVED, Id, is_on};

/// Có hiệu lực từ lần đăng nhập sau; không đóng app đang chạy.
pub fn set(id: &Id, on: bool) -> Result<(), String> {
    let path = format!(r"{APPROVED}\{}", id.source.approved_key());
    registry::write_binary(id.hive, &path, &id.name, &mark(on))
        .map_err(|error| format!("Windows không cho đổi: {}", error.message()))?;
    // Đọc lại từ Windows, không tin là lệnh đã có tác dụng.
    match is_on(id) == on {
        true => Ok(()),
        false => Err("Windows không lưu thay đổi này.".to_owned()),
    }
}

/// Giống Task Manager: 12 byte, byte đầu 2 là bật, 3 là tắt; khi tắt, 8 byte cuối là giờ tắt.
fn mark(on: bool) -> [u8; 12] {
    /// Số giây từ 1601 tới 1970.
    const BEFORE_1970: u64 = 11_644_473_600;
    let mut data = [0u8; 12];
    data[0] = if on { 2 } else { 3 };
    if !on {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let ticks = (now.as_secs() + BEFORE_1970) * 10_000_000;
        data[4..].copy_from_slice(&ticks.to_le_bytes());
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::startup::find;
    use crate::win::com::Com;

    #[test]
    fn dau_bat_tat() {
        assert_eq!(mark(true), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let off = mark(false);
        assert_eq!(off[..4], [3, 0, 0, 0]);
        assert_ne!(off[4..], [0; 8]);
    }

    /// Chạy bởi `scripts/doi-chieu-khoi-dong.ps1`, trước và sau khi Task Manager thật đổi trạng thái.
    #[test]
    #[ignore = "chạy cùng Task Manager thật, chỉ trên GitHub Actions"]
    fn doi_chieu_task_manager() {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_some());
        let com = Com::start();
        let want = std::env::var("QC_BUOC").unwrap();
        for name in ["QcMauUser", "QcMauMachine", "QcMauWow", "QcMauLink.lnk"] {
            let entry = find(&com).into_iter().find(|entry| entry.id.name == name);
            let entry = entry.expect("có trong danh sách");
            match want.as_str() {
                "tat" => set(&entry.id, false).unwrap(),
                "bat" => set(&entry.id, true).unwrap(),
                "la-bat" => assert!(entry.is_on, "{name}"),
                "la-tat" => assert!(!entry.is_on, "{name}"),
                other => panic!("{other}"),
            }
        }
    }
}
