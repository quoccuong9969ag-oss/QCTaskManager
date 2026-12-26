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
mod ui;
#[cfg(windows)]
mod win;

use std::process::ExitCode;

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
    if command.is_some_and(|arg| arg == "--xuat") {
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
    if !win::version::is_supported() {
        ui::show_error(
            "QCTaskManager cần Windows 10 bản 2004 (build 19041) trở lên.\n\
             Hãy cập nhật Windows rồi mở lại.",
        );
        return ExitCode::FAILURE;
    }
    match ui::run(timing, is_reopened) {
        Ok(()) => ExitCode::SUCCESS,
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
