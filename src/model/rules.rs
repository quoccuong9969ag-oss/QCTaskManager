//! Luật thuần chữ của các hành động: tên bị khóa và cách tách một dòng lệnh.

/// Đóng những tiến trình này làm Windows dừng, mất mạng, mất âm thanh hoặc mất lớp bảo vệ.
const LOCKED: [&str; 12] = [
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "fontdrvhost",
    "msmpeng",
];

/// `name` là tên file, có hoặc không có `.exe`.
pub fn is_locked(name: &str) -> bool {
    let name = name.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    LOCKED.contains(&name)
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Tách dòng lệnh người dùng gõ thành chương trình và tham số. `exists` cho biết một đường dẫn có thật,
/// để nhận ra đường dẫn có dấu cách mà không đặt trong ngoặc kép.
pub fn split_command(line: &str, exists: impl Fn(&str) -> bool) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(rest) = line.strip_prefix('"') {
        let (program, arguments) = rest.split_once('"').unwrap_or((rest, ""));
        let program = program.trim();
        return (!program.is_empty()).then(|| (program.into(), arguments.trim().into()));
    }
    if exists(line) {
        return Some((line.into(), String::new()));
    }
    // Lấy phần đầu ngắn nhất là một file có thật; không có thì cắt ở dấu cách đầu tiên.
    let spaces = || line.match_indices(' ').map(|(at, _)| at);
    let at = spaces()
        .find(|&at| line[..at].contains('\\') && exists(&line[..at]))
        .or_else(|| spaces().next());
    Some(match at {
        Some(at) => (line[..at].into(), line[at..].trim().into()),
        None => (line.into(), String::new()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_bi_khoa() {
        for name in [
            "csrss.exe",
            "CSRSS.EXE",
            "svchost.exe",
            "MsMpEng.exe",
            "Registry",
        ] {
            assert!(is_locked(name), "{name}");
        }
        for name in ["notepad.exe", "csrss2.exe", "explorer.exe", ""] {
            assert!(!is_locked(name), "{name}");
        }
    }

    #[test]
    fn tach_dong_lenh() {
        let files = [r"C:\Program Files\A B\app.exe", r"C:\thu muc"];
        let split = |line: &str| {
            split_command(line, |path| files.contains(&path))
                .map(|(program, arguments)| format!("{program}|{arguments}"))
        };
        assert_eq!(split("  "), None);
        assert_eq!(split("\"\""), None);
        assert_eq!(split("notepad").unwrap(), "notepad|");
        assert_eq!(split("ping -t 127.0.0.1").unwrap(), "ping|-t 127.0.0.1");
        assert_eq!(split("\"C:\\a b.exe\" /x").unwrap(), r"C:\a b.exe|/x");
        assert_eq!(split(r"C:\thu muc").unwrap(), r"C:\thu muc|");
        assert_eq!(
            split(r"C:\Program Files\A B\app.exe /x y").unwrap(),
            r"C:\Program Files\A B\app.exe|/x y"
        );
    }
}
