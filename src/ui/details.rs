//! Luồng nền đọc tên app và icon, mỗi file một lần. Không làm gì khi không có yêu cầu.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use crate::win::file_info;
use crate::win::icon::Icon;

pub enum Request {
    Name(Arc<str>),
    /// Đường dẫn và cỡ icon. Không có đường dẫn là icon chung cho app không có icon riêng.
    Icon(Option<Arc<str>>, u32),
}

pub enum Detail {
    Name(Arc<str>, Option<String>),
    /// Kèm cỡ đã yêu cầu, để bỏ icon cũ khi màn hình đổi tỉ lệ.
    Icon(Option<Arc<str>>, u32, Option<Icon>),
}

pub struct Details {
    requests: Sender<Request>,
    ready: Arc<Mutex<Vec<Detail>>>,
}

impl Details {
    /// `notify` được gọi trên luồng nền khi có kết quả chờ lấy.
    pub fn start(notify: impl Fn() + Send + 'static) -> Self {
        let (requests, inbox) = mpsc::channel();
        let ready: Arc<Mutex<Vec<Detail>>> = Arc::default();
        let results = ready.clone();
        // Luồng tự dừng khi `requests` bị huỷ cùng cửa sổ.
        thread::spawn(move || {
            for request in inbox {
                let detail = match request {
                    Request::Name(path) => {
                        let name = file_info::description(&path);
                        Detail::Name(path, name)
                    }
                    Request::Icon(path, size) => {
                        let icon = match &path {
                            Some(path) => Icon::of_file(path, size),
                            None => Icon::generic(),
                        };
                        Detail::Icon(path, size, icon)
                    }
                };
                let mut results = results.lock().unwrap_or_else(PoisonError::into_inner);
                results.push(detail);
                // Đã báo rồi mà chưa được lấy thì không báo thêm.
                let is_first = results.len() == 1;
                drop(results);
                if is_first {
                    notify();
                }
            }
        });
        Self { requests, ready }
    }

    pub fn ask(&self, request: Request) {
        let _ = self.requests.send(request);
    }

    pub fn take(&self) -> Vec<Detail> {
        std::mem::take(&mut *self.ready.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
