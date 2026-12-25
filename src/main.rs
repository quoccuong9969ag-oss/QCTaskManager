#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    if !win::version::is_supported() {
        ui::show_error(
            "QCTaskManager cần Windows 10 bản 2004 (build 19041) trở lên.\n\
             Hãy cập nhật Windows rồi mở lại.",
        );
        return ExitCode::FAILURE;
    }
    match ui::run() {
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
