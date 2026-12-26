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
    let text = "Nhập tên chương trình, thư mục, file hoặc địa chỉ web để mở.";
    let edit = WS_BORDER | plain(ES_AUTOHSCROLL);
    let admin = "&Chạy với quyền quản trị";
    let mut parts = vec![
        label([8, 8, 224, 18], text),
        field(EDIT, edit, [8, 28, 224, 13], ID_COMMAND, ""),
        field(
            BUTTON,
            plain(BS_AUTOCHECKBOX),
            [8, 46, 224, 11],
            ID_ADMIN,
            admin,
        ),
    ];
    parts.extend(buttons(240, 88, "Chạy"));
    let template = template("Chạy tác vụ mới", 240, 88, &parts);
    show(window, &template, run_proc, &raw mut run as isize).then_some((run.command, run.as_admin))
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

/// Một control trong mẫu hộp thoại.
struct Part {
    style: WINDOW_STYLE,
    /// Trái, trên, rộng, cao.
    area: [i16; 4],
    id: i32,
    class: u16,
    text: String,
}

// Mã lớp của các control có sẵn, theo tài liệu DLGITEMTEMPLATE.
const BUTTON: u16 = 0x80;
const EDIT: u16 = 0x81;
const STATIC: u16 = 0x82;

const fn plain(style: i32) -> WINDOW_STYLE {
    WINDOW_STYLE(style as u32)
}

fn label(area: [i16; 4], text: &str) -> Part {
    Part {
        style: WS_CHILD | WS_VISIBLE,
        area,
        id: -1,
        class: STATIC,
        text: text.to_owned(),
    }
}

/// Control nhận được phím Tab.
fn field(class: u16, style: WINDOW_STYLE, area: [i16; 4], id: i32, text: &str) -> Part {
    Part {
        style: WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
        area,
        id,
        class,
        text: text.to_owned(),
    }
}

/// Nút làm và nút Hủy ở góc phải dưới của hộp thoại.
fn buttons(width: i16, height: i16, action: &str) -> [Part; 2] {
    let top = height - 22;
    let area = |right: i16| [width - right, top, 50, 14];
    [
        field(BUTTON, plain(BS_DEFPUSHBUTTON), area(114), IDOK.0, action),
        field(BUTTON, plain(BS_PUSHBUTTON), area(58), IDCANCEL.0, "Hủy"),
    ]
}

/// Mẫu hộp thoại (DLGTEMPLATE), kích thước tính theo đơn vị hộp thoại nên tự đúng ở mọi tỉ lệ.
fn template(title: &str, width: i16, height: i16, parts: &[Part]) -> Vec<u32> {
    let mut out: Vec<u16> = Vec::new();
    let long = |out: &mut Vec<u16>, value: u32| {
        out.extend([value as u16, (value >> 16) as u16]);
    };
    let text = |out: &mut Vec<u16>, value: &str| out.extend(value.encode_utf16().chain([0]));
    let frame = WS_POPUP | WS_CAPTION | WS_SYSMENU | plain(DS_MODALFRAME | DS_SETFONT | DS_CENTER);
    long(&mut out, frame.0);
    long(&mut out, 0);
    out.push(parts.len() as u16);
    out.extend([0, 0, width as u16, height as u16]);
    out.extend([0, 0]); // Không có thực đơn, dùng lớp hộp thoại mặc định.
    text(&mut out, title);
    out.push(9);
    text(&mut out, "Segoe UI");
    for part in parts {
        out.resize(out.len().next_multiple_of(2), 0); // Mỗi control bắt đầu ở bội số của 4 byte.
        long(&mut out, part.style.0);
        long(&mut out, 0);
        out.extend(part.area.map(|value| value as u16));
        out.push(part.id as u16);
        out.extend([0xFFFF, part.class]);
        text(&mut out, &part.text);
        out.push(0); // Không có dữ liệu kèm theo.
    }
    out.resize(out.len().next_multiple_of(2), 0);
    out.as_chunks()
        .0
        .iter()
        .map(|&[low, high]| u32::from(low) | u32::from(high) << 16)
        .collect()
}

const ID_CPU: i32 = 400;

struct Affinity {
    allowed: usize,
    system: usize,
}

/// Hỏi tiến trình được chạy trên những luồng CPU nào. Trả về `None` khi hủy hoặc không đổi gì.
pub fn choose_cpus(window: HWND, name: &str, allowed: usize, system: usize) -> Option<usize> {
    const PER_ROW: usize = 4;
    let cpus: Vec<usize> = (0..usize::BITS as usize)
        .filter(|cpu| system >> cpu & 1 != 0)
        .collect();
    let height = 30 + 13 * cpus.len().div_ceil(PER_ROW) as i16 + 32;
    let text = format!("{name} được chạy trên các luồng CPU được đánh dấu:");
    let mut parts = vec![label([8, 8, 224, 18], &text)];
    parts.extend(cpus.iter().enumerate().map(|(index, cpu)| {
        let (column, row) = ((index % PER_ROW) as i16, (index / PER_ROW) as i16);
        let area = [8 + 56 * column, 30 + 13 * row, 54, 11];
        let style = plain(BS_AUTOCHECKBOX);
        field(
            BUTTON,
            style,
            area,
            ID_CPU + *cpu as i32,
            &format!("CPU {cpu}"),
        )
    }));
    parts.extend(buttons(240, height, "Đồng ý"));
    let template = template("Chọn nhân CPU", 240, height, &parts);
    let mut affinity = Affinity { allowed, system };
    let is_agreed = show(window, &template, affinity_proc, &raw mut affinity as isize);
    (is_agreed && affinity.allowed != allowed).then_some(affinity.allowed)
}

unsafe extern "system" fn affinity_proc(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    // SAFETY: `lparam` của WM_INITDIALOG là con trỏ tới `Affinity` ở `choose_cpus`, còn sống tới khi
    // hộp thoại đóng; con trỏ đó được cất trong USER_DATA.
    unsafe {
        let cpus =
            |system: usize| (0..usize::BITS as i32).filter(move |cpu| system >> cpu & 1 != 0);
        let read = |system: usize| {
            cpus(system)
                .filter(|cpu| IsDlgButtonChecked(dialog, ID_CPU + cpu) == BST_CHECKED.0)
                .fold(0usize, |mask, cpu| mask | 1 << cpu)
        };
        if message == WM_INITDIALOG {
            SetWindowLongPtrW(dialog, USER_DATA, lparam.0);
            let affinity = &*(lparam.0 as *const Affinity);
            for cpu in cpus(affinity.allowed & affinity.system) {
                let _ = CheckDlgButton(dialog, ID_CPU + cpu, BST_CHECKED);
            }
            return 1;
        }
        if message != WM_COMMAND {
            return 0;
        }
        let id = (wparam.0 & 0xFFFF) as i32;
        let Some(affinity) = (GetWindowLongPtrW(dialog, USER_DATA) as *mut Affinity).as_mut()
        else {
            return 0;
        };
        let mask = read(affinity.system);
        if id == IDOK.0 {
            affinity.allowed = mask;
        }
        if id == IDOK.0 || id == IDCANCEL.0 {
            let _ = EndDialog(dialog, id as isize);
        } else if let Ok(button) = GetDlgItem(Some(dialog), IDOK.0) {
            // Phải còn ít nhất một luồng.
            let _ = EnableWindow(button, mask != 0);
        }
        0
    }
}

/// Mở hộp thoại và chờ. Trả về `true` khi người dùng đồng ý.
fn show(window: HWND, template: &[u32], handler: DlgProc, data: isize) -> bool {
    // SAFETY: `template` là mẫu hộp thoại đúng định dạng, căn theo 4 byte. `data` là con trỏ của bên
    // gọi, còn sống tới khi hộp thoại đóng vì hàm này chỉ trả về lúc đó.
    let result = unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(None).ok().map(Into::into),
            template.as_ptr().cast(),
            Some(window),
            Some(handler),
            LPARAM(data),
        )
    };
    result == IDOK.0 as isize
}

type DlgProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> isize;
