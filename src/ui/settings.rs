//! Những gì app nhớ giữa hai lần mở: tab, cỡ cửa sổ, cột bật thêm. Lưu trong registry của người dùng.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowPlacement, WINDOWPLACEMENT};

use crate::act::registry;
use crate::read::worker::{Extras, VIEWS, View};
use crate::win::registry::{self as reader, Hive, Key};

const PATH: &str = r"Software\QCTaskManager";

/// Rộng và cao ở 96 DPI.
pub type Size = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Tab ở chế độ đầy đủ.
    pub view: View,
    /// Tab người dùng chọn để mở đầu tiên. `None` là tab dùng lần cuối.
    pub start: Option<View>,
    pub extras: Extras,
    pub is_topmost: bool,
    pub size: Size,
    /// Cỡ ở chế độ Ít chi tiết hơn.
    pub compact_size: Size,
}

impl Settings {
    pub const fn new() -> Self {
        Self {
            view: View::Processes,
            start: None,
            extras: Extras {
                is_compact: false,
                network: false,
                gpu: false,
            },
            is_topmost: false,
            size: (800, 600),
            compact_size: (400, 420),
        }
    }

    /// Giá trị thiếu hoặc vô lý thì dùng mặc định, để app luôn mở được.
    pub fn read() -> Self {
        Self::read_from(PATH)
    }

    fn read_from(path: &str) -> Self {
        let mut settings = Self::new();
        let Some(key) = Key::open(Hive::CurrentUser, path, reader::View::Bits64) else {
            return settings;
        };
        let number = |name: &str| key.number(name);
        let is_on = |name: &str| number(name) == Some(1);
        let view = number("Tab").and_then(|at| VIEWS.get(at as usize));
        settings.view = view.copied().unwrap_or(settings.view);
        // 0 là tab dùng lần cuối, rồi tới các tab theo thứ tự.
        let start = number("TabKhiMo").and_then(|at| (at as usize).checked_sub(1));
        settings.start = start.and_then(|at| VIEWS.get(at)).copied();
        settings.extras = Extras {
            is_compact: is_on("ItChiTiet"),
            network: is_on("CotMang"),
            gpu: is_on("CotCardDoHoa"),
        };
        settings.is_topmost = is_on("LuonTrenCung");
        for (name, size) in [
            ("Co", &mut settings.size),
            ("CoItChiTiet", &mut settings.compact_size),
        ] {
            // Hai nửa của một số: rộng rồi cao.
            if let Some(value) = number(name) {
                let (width, height) = ((value >> 16) as i32, (value & 0xFFFF) as i32);
                if (200..=8000).contains(&width) && (200..=8000).contains(&height) {
                    *size = (width, height);
                }
            }
        }
        settings
    }

    /// Chỉ ghi giá trị đã đổi. Không ghi được thì lần sau mở như cũ, không cần báo.
    pub fn save(&self, before: &Self) {
        self.save_to(PATH, before);
    }

    fn save_to(&self, path: &str, before: &Self) {
        let pack = |(width, height): Size| (width as u32) << 16 | (height as u32 & 0xFFFF);
        let values = |settings: &Self| {
            [
                ("Tab", settings.view as u32),
                ("TabKhiMo", settings.start.map_or(0, |view| view as u32 + 1)),
                ("ItChiTiet", settings.extras.is_compact.into()),
                ("CotMang", settings.extras.network.into()),
                ("CotCardDoHoa", settings.extras.gpu.into()),
                ("LuonTrenCung", settings.is_topmost.into()),
                ("Co", pack(settings.size)),
                ("CoItChiTiet", pack(settings.compact_size)),
            ]
        };
        for ((name, new), (_, old)) in values(self).into_iter().zip(values(before)) {
            if new != old {
                let _ = registry::write_number(Hive::CurrentUser, path, name, new);
            }
        }
    }

    /// Cỡ của chế độ đang dùng.
    pub fn current_size(&mut self) -> &mut Size {
        match self.extras.is_compact {
            true => &mut self.compact_size,
            false => &mut self.size,
        }
    }
}

/// Cỡ khi không phóng to hay thu nhỏ, ở 96 DPI.
pub fn size_of_window(window: HWND) -> Option<Size> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: cửa sổ còn sống; `placement` đã khai báo đúng kích thước.
    let dpi = unsafe {
        GetWindowPlacement(window, &mut placement).ok()?;
        GetDpiForWindow(window) as i32
    };
    let area = placement.rcNormalPosition;
    // Làm tròn, để đổi qua đổi lại không nhỏ dần.
    let unscale = |value: i32| (value * super::BASE_DPI + dpi / 2) / dpi.max(1);
    Some((
        unscale(area.right - area.left),
        unscale(area.bottom - area.top),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luu_va_doc_lai() {
        // Khoá thử riêng, không đụng cài đặt thật.
        let path = format!(r"{PATH}\Test\{}", std::process::id());
        assert_eq!(Settings::read_from(&path), Settings::new());
        let changed = Settings {
            view: View::Services,
            start: Some(View::Boost),
            extras: Extras {
                is_compact: true,
                network: true,
                gpu: false,
            },
            is_topmost: true,
            size: (1000, 700),
            compact_size: (350, 300),
        };
        changed.save_to(&path, &Settings::new());
        assert_eq!(Settings::read_from(&path), changed);
        let last = Settings {
            start: None,
            ..changed
        };
        last.save_to(&path, &changed);
        assert_eq!(Settings::read_from(&path), last);
        let broken = Settings {
            size: (1, 60_000),
            ..changed
        };
        broken.save_to(&path, &changed);
        assert_eq!(Settings::read_from(&path).size, Settings::new().size);
    }
}
