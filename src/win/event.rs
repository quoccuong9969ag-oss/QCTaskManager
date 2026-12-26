//! Sự kiện của Windows để đánh thức một luồng đang chờ.

use std::time::Duration;

use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::core::{PCWSTR, Result};

use super::handle::Handle;

pub struct Event(Handle);

// SAFETY: handle của sự kiện dùng được từ mọi luồng.
unsafe impl Send for Event {}
// SAFETY: như trên; SetEvent và WaitForSingleObject gọi đồng thời được.
unsafe impl Sync for Event {}

impl Event {
    /// Tự tắt sau khi một luồng được đánh thức.
    pub fn new() -> Result<Self> {
        // SAFETY: không truyền con trỏ nào còn được giữ lại.
        let handle = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }?;
        Ok(Self(Handle::new(handle)))
    }

    pub fn wake(&self) {
        // SAFETY: handle còn mở vì `self` còn sống.
        let _ = unsafe { SetEvent(self.0.get()) };
    }

    /// `None` là chờ tới khi được đánh thức. Trả về `true` khi được đánh thức, `false` khi hết giờ.
    pub fn wait(&self, time: Option<Duration>) -> bool {
        let time = time.map_or(INFINITE, |time| time.as_millis() as u32);
        // SAFETY: handle còn mở vì `self` còn sống.
        unsafe { WaitForSingleObject(self.0.get(), time) == WAIT_OBJECT_0 }
    }
}
