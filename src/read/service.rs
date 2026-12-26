//! Các dịch vụ và PID của chúng. Chỉ xem.

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA};
use windows::Win32::System::Services::{
    CloseServiceHandle, ENUM_SERVICE_STATE, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW,
    OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfigW, SC_ENUM_PROCESS_INFO,
    SC_HANDLE, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACCEPT_STOP,
    SERVICE_ACTIVE, SERVICE_QUERY_CONFIG, SERVICE_RUNNING, SERVICE_STATE_ALL, SERVICE_STOPPED,
    SERVICE_WIN32,
};
use windows::core::{HSTRING, PCWSTR, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Running,
    /// Đang chuyển giữa chạy và dừng, hoặc đang tạm dừng.
    Changing,
    Stopped,
}

#[derive(Clone, Debug)]
pub struct Service {
    /// 0 khi không chạy.
    pub pid: u32,
    /// Tên trong hệ thống, như `WinDefend`.
    pub name: String,
    /// Tên hiển thị theo ngôn ngữ của Windows.
    pub title: String,
    pub state: State,
    pub can_stop: bool,
}

/// Handle của dịch vụ hoặc của trình quản lý dịch vụ, tự đóng khi hết dùng.
pub struct Handle(SC_HANDLE);

impl Handle {
    pub fn new(handle: SC_HANDLE) -> Self {
        Self(handle)
    }

    pub fn get(&self) -> SC_HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: handle hợp lệ và chỉ đóng một lần.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

pub fn manager(access: u32) -> Result<Handle> {
    // SAFETY: hai chuỗi rỗng nghĩa là máy này và cơ sở dữ liệu mặc định.
    unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), access) }.map(Handle)
}

pub fn running() -> Result<Vec<Service>> {
    list(SERVICE_ACTIVE)
}

pub fn all() -> Result<Vec<Service>> {
    list(SERVICE_STATE_ALL)
}

fn list(state: ENUM_SERVICE_STATE) -> Result<Vec<Service>> {
    let manager = manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)?;
    let mut size = 64 * 1024usize;
    loop {
        // Mảng u64 để cấu trúc bên trong được căn lề.
        let mut buffer = vec![0u64; size.div_ceil(8)];
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: vùng nhớ còn sống và được truyền kèm đúng kích thước. Windows ghi `count` cấu
        // trúc ở đầu; các chuỗi của chúng nằm trong cùng vùng nhớ.
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast(), size);
            let result = EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                state,
                Some(bytes),
                &mut needed,
                &mut count,
                None,
                PCWSTR::null(),
            );
            match result {
                Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() => {
                    size += needed as usize + 4096;
                    continue;
                }
                result => result?,
            }
            let first = buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
            let list = std::slice::from_raw_parts(first, count as usize);
            return Ok(list
                .iter()
                .map(|item| Service {
                    pid: item.ServiceStatusProcess.dwProcessId,
                    name: crate::win::text(item.lpServiceName),
                    title: crate::win::text(item.lpDisplayName),
                    state: match item.ServiceStatusProcess.dwCurrentState {
                        SERVICE_RUNNING => State::Running,
                        SERVICE_STOPPED => State::Stopped,
                        _ => State::Changing,
                    },
                    can_stop: item.ServiceStatusProcess.dwControlsAccepted & SERVICE_ACCEPT_STOP
                        != 0,
                })
                .collect());
        }
    }
}

/// Dòng lệnh mà Windows dùng để chạy dịch vụ.
pub fn command(name: &str) -> Result<String> {
    let manager = manager(SC_MANAGER_CONNECT)?;
    // SAFETY: chuỗi còn sống trong lúc gọi. Lần hỏi đầu chỉ lấy kích thước; lần sau vùng nhớ đủ
    // kích thước đó, và chuỗi trong cấu trúc nằm trong cùng vùng nhớ.
    unsafe {
        let service = OpenServiceW(manager.0, &HSTRING::from(name), SERVICE_QUERY_CONFIG)?;
        let service = Handle(service);
        let mut size = 0u32;
        match QueryServiceConfigW(service.0, None, 0, &mut size) {
            Err(error) if error.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() => {
                return Err(error);
            }
            _ => {}
        }
        let slots = (size as usize)
            .max(size_of::<QUERY_SERVICE_CONFIGW>())
            .div_ceil(8);
        let mut buffer = vec![0u64; slots];
        let config = buffer.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        QueryServiceConfigW(service.0, Some(config), (slots * 8) as u32, &mut size)?;
        Ok(crate::win::text((*config).lpBinaryPathName))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn co_dich_vu_rpc() {
        let list = running().unwrap();
        let rpc = list.iter().find(|s| s.name == "RpcSs").unwrap();
        assert!(rpc.pid != 0 && !rpc.title.is_empty());
        // Windows không cho dừng dịch vụ này.
        assert!(rpc.state == State::Running && !rpc.can_stop);
        let all = all().unwrap();
        assert!(all.len() > list.len());
        assert!(all.iter().any(|service| service.state == State::Stopped));
        let command = command("RpcSs").unwrap().to_lowercase();
        assert!(command.contains("svchost.exe"), "{command}");
        assert!(super::command("Khong co dich vu nay").is_err());
    }
}
