//! Đóng nhẹ như bấm nút X, và buộc đóng.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    PROCESS_ACCESS_RIGHTS, PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_CLOSE, WM_NULL,
};

use super::guard::{Checked, Refusal, Target, open_all};
use crate::read::window::{self, Window};

/// Thời gian cho app tự đóng.
const WAIT: Duration = Duration::from_secs(5);
const POLL_MS: u32 = 100;
const ANSWER_MS: u32 = 1000;
/// Thời gian chờ Windows dọn một tiến trình bị buộc đóng.
const END_MS: u32 = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Closed,
    /// App vẫn phản hồi mà chưa đóng, thường là đang hỏi lưu file. Kèm cửa sổ của nó.
    Waiting(isize),
    /// Không phản hồi.
    Hung,
    /// Không có cửa sổ nào để bấm X.
    NoWindow,
    /// Cửa sổ đã đóng nhưng app còn chạy nền.
    InBackground,
    /// Windows không cho đóng một tiến trình, dù đã đủ quyền mở nó.
    Failed,
}

/// Đề nghị app tự đóng rồi chờ. Hàm này chờ tới 5 giây nên không được gọi trên luồng giao diện.
pub fn ask(targets: &[Target]) -> Result<Outcome, Refusal> {
    let processes = open_all(targets, PROCESS_ACCESS_RIGHTS::default())?;
    let windows = windows_of(&processes);
    if windows.is_empty() {
        return Ok(Outcome::NoWindow);
    }
    for window in windows.iter().filter(|window| window.is_enabled) {
        // Cửa sổ bị khóa là đang có hộp thoại đè lên; bấm X lúc đó cũng không được.
        // SAFETY: lệnh gửi không kèm con trỏ. Cửa sổ vừa mất thì lệnh gửi báo lỗi.
        let sent = unsafe {
            PostMessageW(
                Some(HWND(window.handle as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if sent.is_err_and(|error| error.code() == ERROR_ACCESS_DENIED.to_hresult()) {
            return Err(Refusal::NeedsAdmin);
        }
    }
    let started = Instant::now();
    loop {
        if all_ended(&processes) {
            return Ok(Outcome::Closed);
        }
        let left = windows_of(&processes);
        let is_hung = !left.is_empty() && left.iter().all(|window| window.is_hung);
        if is_hung {
            return Ok(Outcome::Hung);
        }
        if started.elapsed() >= WAIT {
            // Windows cần vài giây mới coi một cửa sổ là treo, nên hỏi thẳng từng cửa sổ.
            return Ok(match left.iter().find(|window| responds(window)) {
                Some(window) => Outcome::Waiting(window.handle),
                None if left.is_empty() => Outcome::InBackground,
                None => Outcome::Hung,
            });
        }
    }
}

/// Đóng ngay, file chưa lưu sẽ mất. Phải hỏi người dùng trước. Không gọi trên luồng giao diện.
pub fn force(targets: &[Target]) -> Result<Outcome, Refusal> {
    // Mở và kiểm tra hết rồi mới đóng, để không đóng dở một nhóm có tiến trình bị khóa.
    let processes = open_all(targets, PROCESS_TERMINATE)?;
    let mut has_failed = false;
    for process in &processes {
        // SAFETY: handle còn mở, có quyền đóng, và đã qua mọi kiểm tra ở `guard`.
        let ended = unsafe { TerminateProcess(process.process.get(), 1) };
        // Tiến trình cùng nhóm có thể đã tự đóng theo.
        has_failed |= ended.is_err() && !process.has_ended(0);
    }
    let started = Instant::now();
    for process in &processes {
        let left = END_MS.saturating_sub(started.elapsed().as_millis() as u32);
        has_failed |= !process.has_ended(left);
    }
    Ok(match has_failed {
        true => Outcome::Failed,
        false => Outcome::Closed,
    })
}

fn responds(window: &Window) -> bool {
    // SAFETY: WM_NULL không làm gì ở cửa sổ nhận và không kèm con trỏ.
    let answer = unsafe {
        SendMessageTimeoutW(
            HWND(window.handle as *mut _),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER_MS,
            None,
        )
    };
    answer.0 != 0
}

/// Chờ một nhịp rồi xem các tiến trình đã thoát hết chưa.
fn all_ended(processes: &[Checked]) -> bool {
    match processes.iter().find(|process| !process.has_ended(0)) {
        None => true,
        Some(process) => {
            process.has_ended(POLL_MS) && processes.iter().all(|process| process.has_ended(0))
        }
    }
}

fn windows_of(processes: &[Checked]) -> Vec<Window> {
    let mut windows = window::open().unwrap_or_default();
    windows.retain(|window| {
        processes
            .iter()
            .any(|process| process.pid == window.pid && !process.has_ended(0))
    });
    windows
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command};

    use windows::Win32::Foundation::{LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{HSTRING, w};

    use super::*;
    use crate::act::check;
    use crate::act::guard::{created, path_of};
    use crate::model::Key;
    use crate::win::handle::Handle;

    /// Bài thử tự chạy lại chính nó làm app mẫu; biến này cho biết đóng vai nào.
    const ROLE: &str = "QCTM_VAI";

    struct Sample(Child);

    impl Sample {
        fn window(role: &str) -> Self {
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["act::close::tests::vai_app_mau", "--exact", "--nocapture"])
                .env(ROLE, role)
                .spawn()
                .unwrap();
            let sample = Self(child);
            let started = Instant::now();
            while !window::open()
                .unwrap()
                .iter()
                .any(|window| window.pid == sample.0.id())
            {
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "không thấy cửa sổ"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            sample
        }

        fn without_window() -> Self {
            let mut command = Command::new("ping");
            command.args(["-n", "60", "127.0.0.1"]);
            command.stdout(std::process::Stdio::null());
            Self(command.spawn().unwrap())
        }

        fn target(&self) -> Target {
            let process = Handle::of_process(self.0.id()).unwrap();
            Target {
                key: Key {
                    pid: self.0.id(),
                    created: created(&process).unwrap(),
                },
                name: "".into(),
                path: path_of(&process).map(Into::into),
            }
        }

        fn is_running(&mut self) -> bool {
            self.0.try_wait().unwrap().is_none()
        }
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    extern "system" fn sample_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Windows gọi với cửa sổ hợp lệ của bài thử.
        unsafe {
            match (message, GetWindowLongPtrW(window, GWLP_USERDATA)) {
                // Vai "hỏi lưu file": không đóng.
                (WM_CLOSE, 1) => LRESULT(0),
                (WM_DESTROY, _) => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(window, message, wparam, lparam),
            }
        }
    }

    #[test]
    fn vai_app_mau() {
        let Ok(role) = std::env::var(ROLE) else {
            return;
        };
        // SAFETY: lớp và cửa sổ của riêng bài thử; các chuỗi là chuỗi tĩnh hoặc còn sống khi gọi.
        unsafe {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(sample_proc),
                lpszClassName: w!("QCTMAppMau"),
                ..Default::default()
            });
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("QCTMAppMau"),
                &HSTRING::from(role.as_str()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                0,
                0,
                300,
                200,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            SetWindowLongPtrW(window, GWLP_USERDATA, isize::from(role == "hoi"));
            if role == "treo" {
                std::thread::sleep(Duration::from_secs(60));
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }

    #[test]
    fn app_chiu_dong() {
        let mut sample = Sample::window("nhe");
        assert_eq!(ask(&[sample.target()]), Ok(Outcome::Closed));
        assert!(!sample.is_running());
    }

    #[test]
    fn app_hoi_luu_file_khong_bi_coi_la_treo() {
        let mut sample = Sample::window("hoi");
        let outcome = ask(&[sample.target()]);
        assert!(matches!(outcome, Ok(Outcome::Waiting(_))), "{outcome:?}");
        assert!(sample.is_running());
        // Người dùng vẫn có thể tự chọn buộc đóng.
        assert_eq!(force(&[sample.target()]), Ok(Outcome::Closed));
        assert!(!sample.is_running());
    }

    #[test]
    fn app_treo_moi_duoc_bao_la_treo() {
        let mut sample = Sample::window("treo");
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(ask(&[sample.target()]), Ok(Outcome::Hung));
        assert!(sample.is_running());
        assert_eq!(force(&[sample.target()]), Ok(Outcome::Closed));
        assert!(!sample.is_running());
    }

    #[test]
    fn app_khong_co_cua_so() {
        let mut sample = Sample::without_window();
        assert_eq!(ask(&[sample.target()]), Ok(Outcome::NoWindow));
        assert!(sample.is_running());
    }

    #[test]
    fn doi_muc_uu_tien_va_nhan_cpu() {
        use crate::act::tune::{self, Failure, PRIORITIES};
        let sample = Sample::without_window();
        let target = sample.target();
        for (index, (class, name)) in PRIORITIES.into_iter().enumerate() {
            assert_eq!(tune::set_priority(&target, class), Ok(()), "{name}");
            assert_eq!(tune::priority(&target), Some(index), "{name}");
        }
        let (own, system) = tune::affinity(&target).unwrap();
        assert_eq!(own, system);
        assert_eq!(tune::set_affinity(&target, 1), Ok(()));
        assert_eq!(tune::affinity(&target), Ok((1, system)));
        // Phải chọn ít nhất một nhân.
        assert_eq!(tune::set_affinity(&target, 0), Err(Failure::Failed));
        let own = Target {
            key: Key {
                pid: std::process::id(),
                created: 0,
            },
            ..target
        };
        let refused = Err(Failure::Refused(Refusal::Own));
        assert_eq!(tune::set_priority(&own, PRIORITIES[0].0), refused);
        assert_eq!(tune::set_affinity(&own, 1), refused);
    }

    #[test]
    fn dong_ca_cay_tien_trinh() {
        let parent = Command::new("cmd")
            .args(["/c", "ping -n 60 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
        let mut parent = Sample(parent);
        // Máy đang bận thì cmd mở ping chậm.
        let started = Instant::now();
        let list = loop {
            std::thread::sleep(Duration::from_millis(500));
            let list = crate::read::process::Reader::new().read().unwrap();
            let tree = crate::model::tree::of(parent.target().key, &list.processes);
            if tree
                .iter()
                .any(|process| process.name.eq_ignore_ascii_case("ping.exe"))
            {
                break list;
            }
            assert!(started.elapsed().as_secs() < 20, "không thấy ping");
        };
        let tree = crate::model::tree::of(parent.target().key, &list.processes);
        let targets: Vec<Target> = tree
            .iter()
            .map(|process| Target {
                key: process.key,
                name: process.name.clone(),
                path: None,
            })
            .collect();
        assert_eq!(force(&targets), Ok(Outcome::Closed));
        assert!(!parent.is_running());
        assert_eq!(check(&targets), Err(Refusal::Gone));
    }

    #[test]
    fn pid_dung_lai_thi_khong_dong() {
        let mut sample = Sample::without_window();
        let mut wrong_time = sample.target();
        wrong_time.key.created += 1;
        let mut wrong_path = sample.target();
        wrong_path.path = Some(r"C:\khac\ping.exe".into());
        for target in [wrong_time, wrong_path] {
            assert_eq!(ask(std::slice::from_ref(&target)), Err(Refusal::Gone));
            assert_eq!(force(&[target]), Err(Refusal::Gone));
        }
        assert!(sample.is_running());
    }

    /// Gọi thẳng hàm đóng, như khi giao diện có lỗi.
    #[test]
    fn tien_trinh_bi_khoa_khong_dong_duoc() {
        let mut sample = Sample::without_window();
        let list = crate::read::process::Reader::new().read().unwrap();
        let target = |key| Target {
            key,
            name: "".into(),
            path: None,
        };
        let mut seen = 0;
        for process in &list.processes {
            let name = process.name.to_lowercase();
            let is_protected = process.key.pid == 4
                || process.key.pid == std::process::id()
                || crate::model::rules::is_locked(&name);
            if !is_protected {
                continue;
            }
            seen += 1;
            // Kèm một tiến trình đóng được: cả nhóm vẫn phải bị từ chối.
            let targets = [sample.target(), target(process.key)];
            for result in [ask(&targets), force(&targets)] {
                assert!(
                    matches!(
                        result,
                        Err(Refusal::Locked | Refusal::Own | Refusal::NeedsAdmin)
                    ),
                    "{name}: {result:?}"
                );
            }
        }
        assert!(seen > 5, "chỉ thấy {seen}");
        assert!(sample.is_running());
        // Tên trong danh sách bị khóa thì khóa luôn, kể cả khi không mở được tiến trình.
        let named = Target {
            path: Some(r"C:\Windows\System32\csrss.exe".into()),
            ..sample.target()
        };
        assert_eq!(check(&[named]), Err(Refusal::Locked));
    }
}
