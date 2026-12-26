//! App tự chạy khi đăng nhập, như tab Startup của Task Manager: khoá Run và thư mục Startup.
//! App cài từ Microsoft Store có thể tự khai báo riêng; Microsoft không có tài liệu về nơi lưu, nên
//! chưa hiện ở đây.

use std::path::Path;

use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};

use crate::model::rules;
use crate::win::com::Com;
use crate::win::registry::{Hive, Key, View};
use crate::win::{file_info, link};

const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
/// Nơi Windows ghi trạng thái bật, tắt.
pub const APPROVED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Run,
    /// Khoá Run của app 32-bit.
    Run32,
    Folder,
}

impl Source {
    /// Khoá con trong `APPROVED`.
    pub fn approved_key(self) -> &'static str {
        match self {
            Source::Run => "Run",
            Source::Run32 => "Run32",
            Source::Folder => "StartupFolder",
        }
    }
}

/// Danh tính của một mục. `name` là tên giá trị hoặc tên file, đúng như Windows ghi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Id {
    pub hive: Hive,
    pub source: Source,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: Id,
    pub title: String,
    pub company: Option<String>,
    pub command: String,
    /// File chương trình, nếu tìm được.
    pub path: Option<String>,
    pub is_on: bool,
}

/// `_com` cho biết COM đã bật trên luồng này. Bên gọi giữ nó lâu dài, vì mỗi lần bật rồi tắt COM Windows
/// bỏ sót một handle.
pub fn find(_com: &Com) -> Vec<Entry> {
    let mut found = Vec::new();
    for (hive, view, source) in [
        (Hive::CurrentUser, View::Bits64, Source::Run),
        (Hive::LocalMachine, View::Bits64, Source::Run),
        (Hive::LocalMachine, View::Bits32, Source::Run32),
    ] {
        let Some(key) = Key::open(hive, RUN, view) else {
            continue;
        };
        for name in key.value_names() {
            if let Some(command) = key.text(&name).filter(|_| !name.is_empty()) {
                let title = name.clone();
                found.push(entry(Id { hive, source, name }, title, command));
            }
        }
    }
    for (hive, folder) in [
        (Hive::CurrentUser, &FOLDERID_Startup),
        (Hive::LocalMachine, &FOLDERID_CommonStartup),
    ] {
        if let Some(folder) = link::known_folder(folder) {
            found.extend(in_folder(hive, Path::new(&folder)));
        }
    }
    found
}

fn entry(id: Id, title: String, command: String) -> Entry {
    let path = rules::split_command(&command, |path| Path::new(path).is_file())
        .map(|(program, _)| program)
        .filter(|program| Path::new(program).is_file());
    let (description, company) = path
        .as_deref()
        .map(file_info::description_and_company)
        .unwrap_or_default();
    Entry {
        is_on: is_on(&id),
        title: description.unwrap_or(title),
        company,
        command,
        path,
        id,
    }
}

fn in_folder(hive: Hive, folder: &Path) -> Vec<Entry> {
    let Ok(files) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    files
        .flatten()
        .filter(|file| file.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|file| {
            let path = file.path();
            let name = path.file_name()?.to_str()?.to_owned();
            if name.eq_ignore_ascii_case("desktop.ini") {
                return None;
            }
            let is_link = path
                .extension()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("lnk"));
            let own = path.to_str()?.to_owned();
            let target = is_link.then(|| link::target(&path)).flatten();
            let title = path.file_stem()?.to_str()?.to_owned();
            let source = Source::Folder;
            let command = target.unwrap_or(own);
            Some(entry(Id { hive, source, name }, title, command))
        })
        .collect()
}

/// Microsoft không có tài liệu về `StartupApproved`. Đã đối chiếu với Task Manager thật: byte đầu lẻ
/// là tắt, chẵn là bật, không có giá trị cũng là bật. `scripts/doi-chieu-khoi-dong.ps1` lặp lại phép
/// đối chiếu này ở mỗi lượt CI.
pub fn is_on(id: &Id) -> bool {
    let path = format!(r"{APPROVED}\{}", id.source.approved_key());
    Key::open(id.hive, &path, View::Bits64)
        .and_then(|key| key.first_byte(&id.name))
        .is_none_or(|first| first & 1 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::{service, session};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    fn handles() -> i64 {
        let mut count = 0;
        // SAFETY: `count` là biến cục bộ.
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
        count.into()
    }

    /// Các tab này được mở đi mở lại nhiều lần.
    #[test]
    fn doc_nhieu_lan_khong_sot_handle() {
        let com = Com::start();
        let growth = |read: &dyn Fn()| {
            read();
            let before = handles();
            (0..60).for_each(|_| read());
            handles() - before
        };
        let found = [
            growth(&|| drop(find(&com))),
            growth(&|| drop(session::all())),
            growth(&|| drop(service::all())),
            growth(&|| drop(Com::start())),
        ];
        println!("Handle tăng thêm: {found:?}");
        // Bài thử khác chạy cùng lúc cũng mở handle, nên chỉ bắt lỗi sót ở mỗi lần đọc.
        assert!(found[..3].iter().all(|growth| *growth < 40), "{found:?}");
    }
}
