//! Đóng app khác và ghi registry chỉ được nằm trong các thư mục đã định (luật 3, mục B1 của PLAN.md).

use std::fs;
use std::path::Path;

const RULES: &[(&[&str], &[&str])] = &[
    (
        &["TerminateProcess", "WM_CLOSE", "WM_SYSCOMMAND", "taskkill"],
        &["src/act/"],
    ),
    (
        &[
            "ControlService",
            "StartServiceW",
            "ChangeServiceConfig",
            "WTSLogoffSession",
            "WTSDisconnectSession",
        ],
        &["src/act/"],
    ),
    (
        &[
            "RegSet",
            "RegCreate",
            "RegDelete",
            "SystemParametersInfoW",
            "PowerSetActiveScheme",
        ],
        &["src/act/", "src/replace/", "src/tweak/"],
    ),
    (
        &["remove_file", "remove_dir", "MoveFile", "DeleteFile"],
        // Hai file sau chỉ xoá file tạm trong bài thử của chúng.
        &["src/replace/", "src/act/run.rs", "src/export.rs"],
    ),
];

fn check(path: &str, text: &str) -> Vec<String> {
    RULES
        .iter()
        .filter(|(_, allowed)| !allowed.iter().any(|folder| path.starts_with(folder)))
        .flat_map(|(words, _)| words.iter())
        .filter(|word| text.contains(**word))
        .map(|word| format!("{path}: {word}"))
        .collect()
}

fn visit(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.to_string_lossy().replace('\\', "/");
            found.extend(check(&name, &fs::read_to_string(&path).unwrap()));
        }
    }
}

#[test]
fn chi_dong_app_va_ghi_registry_o_noi_cho_phep() {
    let mut found = Vec::new();
    visit(Path::new("src"), &mut found);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn bai_thu_nay_co_bat_loi() {
    assert_eq!(check("src/ui/mod.rs", "TerminateProcess(x)").len(), 1);
    assert_eq!(check("src/act/mod.rs", "TerminateProcess(x)").len(), 0);
    assert_eq!(check("src/act/mod.rs", "RegSetValueExW").len(), 0);
    assert_eq!(check("src/read/mod.rs", "RegSetValueExW").len(), 1);
    assert_eq!(check("src/ui/mod.rs", "ControlService(x)").len(), 1);
    assert_eq!(check("src/ui/mod.rs", "fs::remove_file(x)").len(), 1);
}
