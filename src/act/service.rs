//! Chạy, dừng và khởi động lại dịch vụ. Không bao giờ đổi kiểu khởi động, nên khởi động lại máy là về
//! như cũ.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_MORE_DATA, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DISABLED,
    ERROR_SERVICE_NOT_ACTIVE,
};
use windows::Win32::System::Services::{
    ControlService, ENUM_SERVICE_STATUSW, EnumDependentServicesW, OpenServiceW,
    QueryServiceStatusEx, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO, SERVICE_ACTIVE,
    SERVICE_CONTROL_STOP, SERVICE_ENUMERATE_DEPENDENTS, SERVICE_QUERY_STATUS, SERVICE_RUNNING,
    SERVICE_START, SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STATUS_PROCESS,
    SERVICE_STOP, SERVICE_STOPPED, StartServiceW,
};
use windows::core::{Error, HSTRING, Result};

use crate::read::service::{Handle, manager};

/// Dịch vụ của Windows thường đổi trạng thái trong vài giây.
const LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependent {
    pub name: String,
    pub title: String,
}

fn open(name: &str, access: u32) -> Result<Handle> {
    let manager = manager(SC_MANAGER_CONNECT)?;
    // SAFETY: handle quản lý còn mở và chuỗi sống tới hết câu lệnh.
    unsafe { OpenServiceW(manager.get(), &HSTRING::from(name), access) }.map(Handle::new)
}

/// Các dịch vụ đang chạy cần dịch vụ này, kể cả gián tiếp. Theo tài liệu, thứ tự trả về ngược với
/// thứ tự khởi động, nên dừng lần lượt từ đầu danh sách là đúng.
pub fn dependents(name: &str) -> Result<Vec<Dependent>> {
    let service = open(name, SERVICE_ENUMERATE_DEPENDENTS)?;
    let mut size = 0usize;
    loop {
        // Mảng u64 để cấu trúc bên trong được căn lề.
        let mut buffer = vec![0u64; size.div_ceil(8)];
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: vùng nhớ còn sống và được truyền kèm đúng kích thước. Windows ghi `count` cấu trúc
        // ở đầu; các chuỗi của chúng nằm trong cùng vùng nhớ.
        unsafe {
            let first = buffer.as_mut_ptr().cast::<ENUM_SERVICE_STATUSW>();
            let result = EnumDependentServicesW(
                service.get(),
                SERVICE_ACTIVE,
                (size > 0).then_some(first),
                (buffer.len() * 8) as u32,
                &mut needed,
                &mut count,
            );
            match result {
                Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() => {
                    size = needed as usize + 1024;
                    continue;
                }
                result => result?,
            }
            if count == 0 {
                return Ok(Vec::new());
            }
            return Ok(std::slice::from_raw_parts(first, count as usize)
                .iter()
                .map(|item| Dependent {
                    name: crate::win::text(item.lpServiceName),
                    title: crate::win::text(item.lpDisplayName),
                })
                .collect());
        }
    }
}

fn state(service: &Handle) -> Result<SERVICE_STATUS_CURRENT_STATE> {
    let mut status = SERVICE_STATUS_PROCESS::default();
    let mut needed = 0;
    // SAFETY: cấu trúc chỉ gồm số nên ghi byte vào là hợp lệ; lát cắt có đúng kích thước của nó.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(
            (&raw mut status).cast::<u8>(),
            size_of::<SERVICE_STATUS_PROCESS>(),
        );
        QueryServiceStatusEx(
            service.get(),
            SC_STATUS_PROCESS_INFO,
            Some(bytes),
            &mut needed,
        )?;
    }
    Ok(status.dwCurrentState)
}

fn wait(service: &Handle, wanted: SERVICE_STATUS_CURRENT_STATE) -> std::result::Result<(), String> {
    let started = Instant::now();
    loop {
        let now = state(service).map_err(explain)?;
        if now == wanted {
            return Ok(());
        }
        // Đang chờ chạy mà lại dừng hẳn là dịch vụ tự thoát.
        if now == SERVICE_STOPPED {
            return Err("Dịch vụ vừa chạy đã tự dừng.".to_owned());
        }
        if started.elapsed() > LIMIT {
            return Err("Dịch vụ chưa đổi trạng thái sau 30 giây.".to_owned());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn explain(error: Error) -> String {
    let code = error.code();
    if code == ERROR_ACCESS_DENIED.to_hresult() {
        return "Windows không cho đổi dịch vụ này.".to_owned();
    }
    if code == ERROR_SERVICE_DISABLED.to_hresult() {
        return "Dịch vụ này đang bị tắt trong Windows nên không chạy được.".to_owned();
    }
    format!("Windows báo lỗi: {}", error.message())
}

pub fn start(name: &str) -> std::result::Result<(), String> {
    let service = open(name, SERVICE_START | SERVICE_QUERY_STATUS).map_err(explain)?;
    // SAFETY: handle còn mở và có quyền chạy dịch vụ.
    match unsafe { StartServiceW(service.get(), None) } {
        Err(error) if error.code() != ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => {
            return Err(explain(error));
        }
        _ => {}
    }
    wait(&service, SERVICE_RUNNING)
}

fn stop_one(name: &str) -> std::result::Result<(), String> {
    let service = open(name, SERVICE_STOP | SERVICE_QUERY_STATUS).map_err(explain)?;
    let mut status = SERVICE_STATUS::default();
    // SAFETY: handle còn mở và có quyền dừng dịch vụ; `status` là biến cục bộ.
    match unsafe { ControlService(service.get(), SERVICE_CONTROL_STOP, &mut status) } {
        Err(error) if error.code() != ERROR_SERVICE_NOT_ACTIVE.to_hresult() => {
            return Err(explain(error));
        }
        _ => {}
    }
    wait(&service, SERVICE_STOPPED)
}

/// `agreed` là các dịch vụ phụ thuộc đã kể cho người dùng. Lúc dừng mà có thêm dịch vụ khác thì
/// không làm gì.
pub fn stop(name: &str, agreed: &[Dependent]) -> std::result::Result<(), String> {
    let now = dependents(name).map_err(explain)?;
    if let Some(new) = now.iter().find(|service| !agreed.contains(service)) {
        return Err(format!(
            "{} vừa chạy và cần dịch vụ này. Hãy thử lại.",
            new.title
        ));
    }
    for service in &now {
        stop_one(&service.name).map_err(|error| format!("{}: {error}", service.title))?;
    }
    stop_one(name)
}

/// Dừng rồi chạy lại, cùng các dịch vụ phụ thuộc đã bị dừng theo.
pub fn restart(name: &str, agreed: &[Dependent]) -> std::result::Result<(), String> {
    let stopped = stop(name, agreed);
    // Dừng dở dang cũng phải chạy lại những gì đã dừng.
    let started = start(name);
    let failed: Vec<&str> = agreed
        .iter()
        .rev()
        .filter(|service| start(&service.name).is_err())
        .map(|service| service.title.as_str())
        .collect();
    stopped?;
    started?;
    match failed.is_empty() {
        true => Ok(()),
        false => Err(format!("Chưa chạy lại được: {}.", failed.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::service;

    fn is_running(name: &str) -> bool {
        service::running()
            .unwrap()
            .iter()
            .any(|service| service.name == name)
    }

    #[test]
    fn ke_dich_vu_phu_thuoc() {
        // Hầu hết dịch vụ của Windows cần RpcSs.
        assert!(dependents("RpcSs").unwrap().len() > 3);
        assert!(dependents("Khong co dich vu nay").is_err());
    }

    /// Print Spooler có trên mọi máy và không ảnh hưởng gì tới máy ảo.
    #[test]
    #[ignore = "dừng dịch vụ thật, chỉ trên GitHub Actions"]
    fn dung_va_chay_that() {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_some());
        let name = "Spooler";
        start(name).unwrap();
        assert!(is_running(name));
        let agreed = dependents(name).unwrap();
        restart(name, &agreed).unwrap();
        assert!(is_running(name));
        stop(name, &agreed).unwrap();
        assert!(!is_running(name));
        // Dừng khi đã dừng, chạy khi đang chạy đều không phải lỗi.
        stop(name, &[]).unwrap();
        start(name).unwrap();
        start(name).unwrap();
        // Dịch vụ phụ thuộc chưa được kể ra thì không được dừng.
        assert!(stop("RpcSs", &[]).is_err());
        assert!(is_running("RpcSs") && is_running(name));
    }
}
