//! Những chỗ mà tab Tăng tốc được đọc và ghi. Danh sách cố định, không nhận tên từ nơi khác.

use std::ffi::c_void;

use windows::Win32::Foundation::{ERROR_SUCCESS, HLOCAL, LPARAM, LocalFree, WPARAM};
use windows::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme};
use windows::Win32::UI::WindowsAndMessaging::{
    ANIMATIONINFO, HWND_BROADCAST, SMTO_ABORTIFHUNG, SPI_GETANIMATION, SPI_GETCLIENTAREAANIMATION,
    SPI_SETANIMATION, SPI_SETCLIENTAREAANIMATION, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageTimeoutW, SystemParametersInfoW,
    WM_SETTINGCHANGE,
};
use windows::core::{BOOL, GUID, w};

use crate::act::registry;
use crate::model::tweak::Value;
use crate::win::registry::{self as reader, Hive};

/// Không đọc hoặc không ghi được.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Gói nguồn đang dùng.
    Power,
    /// Hiệu ứng bên trong cửa sổ.
    ClientAnimation,
    /// Hiệu ứng khi thu nhỏ và mở lại cửa sổ.
    WindowAnimation,
    /// Độ trong suốt của thanh tác vụ và Start.
    Transparency,
    GameBar,
    PauseUpdate,
    MemoryIntegrity,
    #[cfg(test)]
    Test,
}

impl Place {
    /// Tên dùng khi ghi nhớ giá trị cũ.
    pub fn id(self) -> &'static str {
        match self {
            Self::Power => "NguonDien",
            Self::ClientAnimation => "HieuUngTrongCuaSo",
            Self::WindowAnimation => "HieuUngCuaSo",
            Self::Transparency => "TrongSuot",
            Self::GameBar => "GhiHinhGame",
            Self::PauseUpdate => "TamDungCapNhat",
            Self::MemoryIntegrity => "BaoVeNhan",
            #[cfg(test)]
            Self::Test => "Thu",
        }
    }

    pub fn registry(self) -> Option<(Hive, &'static str, &'static str)> {
        Some(match self {
            Self::Transparency => (
                Hive::CurrentUser,
                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "EnableTransparency",
            ),
            // <https://learn.microsoft.com/windows/client-management/mdm/policy-csp-applicationmanagement>
            Self::GameBar => (
                Hive::LocalMachine,
                r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
                "AllowGameDVR",
            ),
            // <https://learn.microsoft.com/windows/client-management/mdm/policy-csp-update>. Kiểu chữ,
            // dạng năm-tháng-ngày, theo `WindowsUpdate.admx` có sẵn trong Windows.
            Self::PauseUpdate => (
                Hive::LocalMachine,
                r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "PauseQualityUpdatesStartTime",
            ),
            // <https://learn.microsoft.com/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity>
            Self::MemoryIntegrity => (
                Hive::LocalMachine,
                r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
                "Enabled",
            ),
            #[cfg(test)]
            Self::Test => (
                Hive::CurrentUser,
                r"Software\QCTaskManager\Test\TangToc\Cha\Con",
                "Thu",
            ),
            _ => return None,
        })
    }

    /// Cần quyền quản trị để ghi.
    pub fn is_machine(self) -> bool {
        matches!(self.registry(), Some((Hive::LocalMachine, ..)))
    }

    /// `Ok(None)` là không có giá trị.
    pub fn read(self) -> Result<Option<Value>, Unreadable> {
        if let Some((hive, path, name)) = self.registry() {
            return reader::lookup(hive, path, name).map_err(|_| Unreadable);
        }
        match self {
            Self::Power => active_scheme().map(|id| Some(Value::Text(format!("{id:?}")))),
            Self::ClientAnimation => {
                let mut is_on = BOOL::default();
                // SAFETY: tham số này trả về một BOOL.
                unsafe { get(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut is_on).cast()) }?;
                Ok(Some(Value::Number(is_on.as_bool().into())))
            }
            _ => {
                let mut info = animation(0);
                // SAFETY: `info` đã khai báo đúng kích thước.
                unsafe { get(SPI_GETANIMATION, info.cbSize, (&raw mut info).cast()) }?;
                Ok(Some(Value::Number((info.iMinAnimate != 0).into())))
            }
        }
    }

    pub fn write(self, value: Option<&Value>) -> Result<(), Unreadable> {
        if let Some((hive, path, name)) = self.registry() {
            let written = match value {
                None => registry::remove_value(hive, path, name),
                Some(Value::Number(number)) => registry::write_number(hive, path, name, *number),
                Some(Value::Text(text)) => registry::write_text(hive, path, name, text),
            };
            if self == Self::Transparency {
                announce();
            }
            return written.map_err(|_| Unreadable);
        }
        match (self, value) {
            (Self::Power, Some(Value::Text(id))) => {
                let id = GUID::try_from(id.as_str()).map_err(|_| Unreadable)?;
                // SAFETY: `id` là biến cục bộ, sống tới hết câu lệnh.
                match unsafe { PowerSetActiveScheme(None, Some(&id)) } {
                    ERROR_SUCCESS => Ok(()),
                    _ => Err(Unreadable),
                }
            }
            (Self::ClientAnimation, Some(Value::Number(on))) => {
                // Theo tài liệu, giá trị mới nằm ngay ở chỗ con trỏ.
                let on = std::ptr::without_provenance_mut(*on as usize);
                // SAFETY: Windows không đọc giá trị này như con trỏ.
                unsafe { set(SPI_SETCLIENTAREAANIMATION, 0, on) }
            }
            (Self::WindowAnimation, Some(Value::Number(on))) => {
                let mut info = animation(*on as i32);
                // SAFETY: `info` đã khai báo đúng kích thước.
                unsafe { set(SPI_SETANIMATION, info.cbSize, (&raw mut info).cast()) }
            }
            _ => Err(Unreadable),
        }
    }
}

fn active_scheme() -> Result<GUID, Unreadable> {
    let mut found = std::ptr::null_mut();
    // SAFETY: Windows cấp vùng nhớ cho `found`; ta đọc rồi trả lại đúng một lần.
    unsafe {
        if PowerGetActiveScheme(None, &mut found) != ERROR_SUCCESS || found.is_null() {
            return Err(Unreadable);
        }
        let id = *found;
        LocalFree(Some(HLOCAL(found.cast())));
        Ok(id)
    }
}

fn animation(on: i32) -> ANIMATIONINFO {
    ANIMATIONINFO {
        cbSize: size_of::<ANIMATIONINFO>() as u32,
        iMinAnimate: on,
    }
}

type Action = windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_ACTION;

/// # Safety
/// `data` phải đúng loại mà `action` yêu cầu.
unsafe fn get(action: Action, size: u32, data: *mut c_void) -> Result<(), Unreadable> {
    let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: theo điều kiện của hàm này.
    unsafe { SystemParametersInfoW(action, size, Some(data), none) }.map_err(|_| Unreadable)
}

/// Lưu cho lần đăng nhập sau và báo cho các app đang chạy.
///
/// # Safety
/// `data` phải đúng loại mà `action` yêu cầu.
unsafe fn set(action: Action, size: u32, data: *mut c_void) -> Result<(), Unreadable> {
    let save = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    // SAFETY: theo điều kiện của hàm này.
    unsafe { SystemParametersInfoW(action, size, Some(data), save) }.map_err(|_| Unreadable)
}

/// Báo cho thanh tác vụ và các app biết độ trong suốt đã đổi.
fn announce() {
    // SAFETY: chuỗi tĩnh; app nào không trả lời thì bỏ qua sau 200 mili giây.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").0 as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        )
    };
}
