#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod act;
#[cfg(windows)]
mod export;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod model;
#[cfg(windows)]
mod read;
#[cfg(windows)]
mod replace;
#[cfg(windows)]
mod tweak;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;

use std::process::ExitCode;

/// Tự kiểm tra mà quá lâu thì coi như hỏng.
#[cfg(windows)]
const SELF_CHECK_TIME: std::time::Duration = std::time::Duration::from_secs(20);

#[cfg(windows)]
fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    // Mở như thường, ghi thời gian từng khâu ra file rồi tự đóng.
    let is_reopened = command.as_deref() == Some(ui::REOPEN.as_ref());
    let timing = match &command {
        Some(arg) if arg == "--do-mo" => args.next(),
        _ => None,
    };
    if timing.is_some() {
        win::startup::enable();
        win::startup::mark("Windows nạp xong app");
    }
    if command.as_deref() == Some("--xuat".as_ref()) {
        let result = match args.next() {
            Some(path) => export::run(path.as_ref()),
            None => Err("Thiếu đường dẫn file sau --xuat".to_owned()),
        };
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                ui::show_error(&format!("Không ghi được số liệu.\n\n{error}"));
                ExitCode::FAILURE
            }
        };
    }
    // Khi thay Task Manager, Windows đưa đường dẫn taskmgr.exe làm tham số đầu; app bỏ qua nó.
    if command.as_deref() == Some(replace::COMMAND.as_ref()) {
        let name = args.next();
        return ExitCode::from(replace::run_command(
            name.as_deref().and_then(|name| name.to_str()),
        ));
    }
    if command.as_deref() == Some(tweak::COMMAND.as_ref()) {
        let names: Vec<String> = args
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        return ExitCode::from(tweak::run_command(&names));
    }
    if command.as_deref() == Some(replace::UNINSTALL.as_ref()) {
        ui::uninstall();
        return ExitCode::SUCCESS;
    }
    let is_checking = command.as_deref() == Some(replace::SELF_CHECK.as_ref());
    if is_checking {
        win::startup::enable();
        std::thread::spawn(|| {
            std::thread::sleep(SELF_CHECK_TIME);
            std::process::exit(1);
        });
    }
    if !win::version::is_supported() {
        ui::show_error(
            "QCTaskManager cần Windows 10 bản 2004 (build 19041) trở lên.\n\
             Hãy cập nhật Windows rồi mở lại.",
        );
        return ExitCode::FAILURE;
    }
    match ui::run(timing, is_reopened || is_checking) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) if is_checking => ExitCode::FAILURE,
        Err(error) => {
            ui::show_error(&format!("Không mở được cửa sổ QCTaskManager.\n\n{error}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("QCTaskManager chỉ chạy trên Windows.");
    ExitCode::FAILURE
}
