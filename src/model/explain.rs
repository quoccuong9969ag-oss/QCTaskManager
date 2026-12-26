//! Bảng giải thích tiến trình của Windows, đọc từ `data/tien-trinh.txt`.

const TABLE: &str = include_str!("../../data/tien-trinh.txt");
/// PID của tiến trình System; các phần của nhân Windows là con của nó và không có file exe.
const KERNEL: u32 = 4;

/// Thư mục của máy, viết thường, không có dấu `\` ở cuối.
#[derive(Clone, Debug, Default)]
pub struct Folders {
    pub windows: String,
    pub programs: String,
    pub programs_x86: String,
    pub data: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Explanation {
    pub what: &'static str,
    pub advice: &'static str,
    pub can_close: bool,
    /// File nằm đúng chỗ. Không biết đường dẫn thì là `false`.
    pub is_certain: bool,
}

impl Explanation {
    pub fn text(&self) -> String {
        let start = match self.is_certain {
            true => "Đây là",
            false => "Theo tên file, có thể là",
        };
        let end = if self.can_close {
            ""
        } else {
            " Không nên đóng."
        };
        format!("{start} {}. {}{end}", self.what, self.advice)
    }
}

struct Row {
    name: &'static str,
    place: &'static str,
    what: &'static str,
    advice: &'static str,
    can_close: bool,
}

fn rows() -> impl Iterator<Item = Row> {
    TABLE.lines().filter_map(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let mut parts = line.split('|').map(str::trim);
        Some(Row {
            name: parts.next()?,
            place: parts.next()?,
            what: parts.next()?,
            advice: parts.next()?,
            can_close: parts.next()? == "duoc",
        })
    })
}

impl Folders {
    /// `path` viết thường. Chỉ nhận đúng thư mục, vì trong thư mục Windows có chỗ ai cũng ghi được.
    fn is_right(&self, place: &str, path: &str) -> bool {
        let Some((folder, _)) = path.rsplit_once('\\') else {
            return false;
        };
        let is_one_of = |folders: &[&str]| {
            !self.windows.is_empty()
                && folder
                    .strip_prefix(self.windows.as_str())
                    .is_some_and(|rest| folders.contains(&rest))
        };
        let is_inside = |root: &str, folder_name: &str| {
            !root.is_empty()
                && path
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with(folder_name))
        };
        match place {
            "windows" => is_one_of(&["", r"\syswow64"]),
            "system32" => is_one_of(&[r"\system32", r"\syswow64"]),
            "wbem" => is_one_of(&[r"\system32\wbem", r"\syswow64\wbem"]),
            "servicing" => is_one_of(&[r"\servicing"]),
            "defender" => {
                is_inside(&self.data, r"\microsoft\windows defender\")
                    || is_inside(&self.programs, r"\windows defender\")
            }
            "webview" => {
                is_inside(&self.programs_x86, r"\microsoft\edgewebview\")
                    || is_inside(&self.windows, r"\system32\microsoft-edge-webview\")
            }
            _ => false,
        }
    }
}

/// `None` là chưa rõ, gồm cả file mang tên của Windows mà nằm sai chỗ.
pub fn explain(
    name: &str,
    path: Option<&str>,
    pid: u32,
    parent: u32,
    folders: &Folders,
) -> Option<Explanation> {
    let name = name.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    let row = rows().find(|row| row.name.eq_ignore_ascii_case(name))?;
    let is_certain = match (row.place, path) {
        ("nhan", None) => pid == KERNEL || parent == KERNEL,
        ("nhan", Some(_)) => return None,
        (_, None) => false,
        (place, Some(path)) => {
            if !folders.is_right(place, &path.to_lowercase()) {
                return None;
            }
            true
        }
    };
    Some(Explanation {
        what: row.what,
        advice: row.advice,
        can_close: row.can_close,
        is_certain,
    })
}

#[cfg(test)]
mod tests {
    use super::super::rules::is_locked;
    use super::*;

    fn folders() -> Folders {
        Folders {
            windows: r"c:\windows".to_owned(),
            programs: r"c:\program files".to_owned(),
            programs_x86: r"c:\program files (x86)".to_owned(),
            data: r"c:\programdata".to_owned(),
        }
    }

    fn find(name: &str, path: Option<&str>) -> Option<Explanation> {
        explain(name, path, 100, 50, &folders())
    }

    #[test]
    fn moi_dong_co_nguon_va_du_phan() {
        let mut has_source = false;
        let mut count = 0;
        for line in TABLE.lines() {
            if let Some(url) = line.strip_prefix("# Nguồn: ") {
                has_source = ["learn", "support", "blogs.windows"]
                    .iter()
                    .any(|site| url.starts_with(&format!("https://{site}")))
                    && url.contains(if url.contains("blogs") {
                        ".windows.com/"
                    } else {
                        ".microsoft.com/"
                    })
                    // Hỏi đáp của người dùng không phải tài liệu.
                    && !url.contains("/answers/");
            } else if line.is_empty() {
                has_source = false;
            } else if !line.starts_with('#') {
                assert!(has_source, "{line}");
                assert_eq!(line.split('|').count(), 5, "{line}");
                assert!(line.ends_with("| duoc") || line.ends_with("| khong"));
                count += 1;
            }
        }
        assert_eq!(rows().count(), count);
        assert!(count >= 25, "{count}");
    }

    #[test]
    fn thu_muc_nao_cung_duoc_hieu_va_ten_khong_trung() {
        let mut names: Vec<String> = Vec::new();
        for row in rows() {
            let places = [
                "windows",
                "system32",
                "wbem",
                "servicing",
                "defender",
                "webview",
                "nhan",
            ];
            assert!(places.contains(&row.place), "{}", row.name);
            assert!(!names.contains(&row.name.to_lowercase()), "{}", row.name);
            names.push(row.name.to_lowercase());
            // Tiến trình app không cho đóng thì bảng cũng không được khuyên đóng.
            assert!(!(row.can_close && is_locked(row.name)), "{}", row.name);
        }
    }

    #[test]
    fn dung_cho_moi_giai_thich() {
        let real = r"C:\ProgramData\Microsoft\Windows Defender\Platform\4.18\MsMpEng.exe";
        let found = find("MsMpEng.exe", Some(real)).unwrap();
        assert!(found.is_certain && !found.can_close);
        assert!(found.text().starts_with("Đây là phần diệt virus"));
        assert!(found.text().ends_with("Không nên đóng."));
        assert!(find("dwm.exe", Some(r"C:\Windows\System32\dwm.exe")).is_some());
        for (name, path) in [
            ("MsMpEng.exe", r"C:\Users\x\MsMpEng.exe"),
            ("dwm.exe", r"C:\Windows\Temp\dwm.exe"),
            ("dwm.exe", r"C:\WindowsX\System32\dwm.exe"),
            ("explorer.exe", r"D:\explorer.exe"),
            ("System", r"C:\Users\x\System.exe"),
        ] {
            assert_eq!(find(name, Some(path)), None, "{path}");
        }
        assert_eq!(find("la.exe", None), None);
    }

    #[test]
    fn khong_biet_duong_dan_thi_noi_co_the() {
        let found = find("SearchIndexer.exe", None).unwrap();
        assert!(found.text().starts_with("Theo tên file, có thể là"));
        let kernel = |parent| explain("Memory Compression", None, 90, parent, &folders());
        assert!(kernel(4).unwrap().is_certain);
        assert!(!kernel(7).unwrap().is_certain);
    }
}
