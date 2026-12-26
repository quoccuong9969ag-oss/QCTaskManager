//! Hộp thoại: câu hỏi có nút đặt tên theo việc sẽ làm, và ô "Chạy tác vụ mới".

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Controls::{
    BST_CHECKED, CheckDlgButton, IsDlgButtonChecked, TASKDIALOG_BUTTON, TASKDIALOGCONFIG,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, s, w};

use super::TITLE;

const ACTION: i32 = 100;
const CANCEL: i32 = IDCANCEL.0;

type TaskDialog =
    unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

/// Hỏi trước khi làm. Trả về `true` khi người dùng bấm nút `action`. Nút mặc định là `cancel` nếu
/// `is_dangerous`, để bấm Enter theo thói quen không làm mất gì.
pub fn ask(
    window: HWND,
    heading: &str,
    text: &str,
    action: &str,
    cancel: &str,
    is_dangerous: bool,
) -> bool {
    let [heading, text, action, cancel] = [heading, text, action, cancel].map(HSTRING::from);
    let buttons = [(ACTION, &action), (CANCEL, &cancel)].map(|(id, text)| TASKDIALOG_BUTTON {
        nButtonID: id,
        pszButtonText: PCWSTR(text.as_ptr()),
    });
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: window,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        pszWindowTitle: TITLE,
        pszMainInstruction: PCWSTR(heading.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: if is_dangerous { CANCEL } else { ACTION },
        ..Default::default()
    };
    let mut pressed = CANCEL;
    // SAFETY: `config` và các chuỗi, nút mà nó trỏ tới sống tới hết khối. Kiểu hàm đúng như tài liệu
    // của TaskDialogIndirect.
    unsafe {
        // Hàm này chỉ có trong comctl32 bản 6; hỏi lúc chạy để bài thử, vốn không có manifest, vẫn mở
        // được.
        let dialog = GetModuleHandleW(w!("comctl32.dll"))
            .ok()
            .and_then(|library| GetProcAddress(library, s!("TaskDialogIndirect")));
        let Some(dialog) = dialog else {
            return false;
        };
        let dialog: TaskDialog = std::mem::transmute(dialog);
        let result = dialog(
            &config,
            &mut pressed,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        result.is_ok() && pressed == ACTION
    }
}

pub fn error(window: HWND, text: &str) {
    // SAFETY: chuỗi sống tới hết câu lệnh.
    unsafe {
        MessageBoxW(
            Some(window),
            &HSTRING::from(text),
            TITLE,
            MB_OK | MB_ICONWARNING,
        );
    }
}

const ID_COMMAND: i32 = 301;
const ID_ADMIN: i32 = 302;

/// DWLP_USER trong tài liệu: ngay sau kết quả (LRESULT) và hàm xử lý (DLGPROC) của hộp thoại.
const USER_DATA: WINDOW_LONG_PTR_INDEX =
    WINDOW_LONG_PTR_INDEX((size_of::<LRESULT>() + size_of::<DLGPROC>()) as i32);

struct Run {
    is_elevated: bool,
    command: String,
    as_admin: bool,
}

/// Ô "Chạy tác vụ mới". Trả về dòng lệnh và có cần quyền quản trị không.
pub fn run_command(window: HWND, is_elevated: bool) -> Option<(String, bool)> {
    let mut run = Run {
        is_elevated,
        command: String::new(),
        as_admin: false,
    };
    let template = run_template();
    // SAFETY: `template` là mẫu hộp thoại đúng định dạng, căn theo 4 byte; `run` sống tới khi hộp thoại
    // đóng vì hàm này chỉ trả về lúc đó.
    let result = unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(None).ok().map(Into::into),
            template.as_ptr().cast(),
            Some(window),
            Some(run_proc),
            LPARAM(&raw mut run as isize),
        )
    };
    (result == IDOK.0 as isize).then_some((run.command, run.as_admin))
}

unsafe extern "system" fn run_proc(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    // SAFETY: `lparam` của WM_INITDIALOG là con trỏ tới `Run` ở `run_command`, còn sống tới khi hộp
    // thoại đóng; con trỏ đó được cất trong DWLP_USER.
    unsafe {
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dialog, USER_DATA, lparam.0);
                if (*(lparam.0 as *const Run)).is_elevated {
                    // App đang có quyền quản trị thì mọi thứ nó mở đều có quyền đó.
                    let _ = CheckDlgButton(dialog, ID_ADMIN, BST_CHECKED);
                    if let Ok(check) = GetDlgItem(Some(dialog), ID_ADMIN) {
                        let _ = EnableWindow(check, false);
                    }
                }
                1
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as i32;
                if id == IDOK.0 {
                    let run = GetWindowLongPtrW(dialog, USER_DATA) as *mut Run;
                    let mut buffer = vec![0u16; 4096];
                    let length = GetDlgItemTextW(dialog, ID_COMMAND, &mut buffer) as usize;
                    let text = buffer.get(..length).unwrap_or_default();
                    if let Some(run) = run.as_mut() {
                        run.command = String::from_utf16_lossy(text);
                        run.as_admin = IsDlgButtonChecked(dialog, ID_ADMIN) == BST_CHECKED.0
                            && !run.is_elevated;
                    }
                }
                if id == IDOK.0 || id == IDCANCEL.0 {
                    let _ = EndDialog(dialog, id as isize);
                }
                0
            }
            _ => 0,
        }
    }
}

/// Mẫu hộp thoại (DLGTEMPLATE), kích thước tính theo đơn vị hộp thoại nên tự đúng ở mọi tỉ lệ.
fn run_template() -> Vec<u32> {
    // Mã lớp của các control có sẵn, theo tài liệu DLGITEMTEMPLATE.
    const BUTTON: u16 = 0x80;
    const EDIT: u16 = 0x81;
    const STATIC: u16 = 0x82;
    let child = WS_CHILD | WS_VISIBLE;
    let stop = child | WS_TABSTOP;
    let plain = |style: i32| WINDOW_STYLE(style as u32);
    let items: [(WINDOW_STYLE, [i16; 4], i32, u16, &str); 5] = [
        (
            child,
            [8, 8, 224, 18],
            -1,
            STATIC,
            "Nhập tên chương trình, thư mục, file hoặc địa chỉ web để mở.",
        ),
        (
            stop | WS_BORDER | plain(ES_AUTOHSCROLL),
            [8, 28, 224, 13],
            ID_COMMAND,
            EDIT,
            "",
        ),
        (
            stop | plain(BS_AUTOCHECKBOX),
            [8, 46, 224, 11],
            ID_ADMIN,
            BUTTON,
            "&Chạy với quyền quản trị",
        ),
        (
            stop | plain(BS_DEFPUSHBUTTON),
            [126, 66, 50, 14],
            IDOK.0,
            BUTTON,
            "Chạy",
        ),
        (
            stop | plain(BS_PUSHBUTTON),
            [182, 66, 50, 14],
            IDCANCEL.0,
            BUTTON,
            "Hủy",
        ),
    ];
    let mut out: Vec<u16> = Vec::new();
    let long = |out: &mut Vec<u16>, value: u32| {
        out.extend([value as u16, (value >> 16) as u16]);
    };
    let text = |out: &mut Vec<u16>, value: &str| out.extend(value.encode_utf16().chain([0]));
    let frame = WS_POPUP | WS_CAPTION | WS_SYSMENU | plain(DS_MODALFRAME | DS_SETFONT | DS_CENTER);
    long(&mut out, frame.0);
    long(&mut out, 0);
    out.push(items.len() as u16);
    out.extend([0, 0, 240, 88]);
    out.extend([0, 0]); // Không có thực đơn, dùng lớp hộp thoại mặc định.
    text(&mut out, "Chạy tác vụ mới");
    out.push(9);
    text(&mut out, "Segoe UI");
    for (style, area, id, class, caption) in items {
        out.resize(out.len().next_multiple_of(2), 0); // Mỗi control bắt đầu ở bội số của 4 byte.
        long(&mut out, style.0);
        long(&mut out, 0);
        out.extend(area.map(|value| value as u16));
        out.push(id as u16);
        out.extend([0xFFFF, class]);
        text(&mut out, caption);
        out.push(0); // Không có dữ liệu kèm theo.
    }
    out.resize(out.len().next_multiple_of(2), 0);
    out.as_chunks()
        .0
        .iter()
        .map(|&[low, high]| u32::from(low) | u32::from(high) << 16)
        .collect()
}
